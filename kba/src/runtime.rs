// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    ActionProposal, ActionRisk, AdaptiveCognitiveNetwork, CognitiveRequest, DecisionJournal,
    ExecutionControl, ExecutionControlError, ExecutionIntent, ExecutionLeaseManager,
    ExecutionLedger, ExecutionLedgerError, ExecutionReceipt, ExecutorRegistry, Guardian,
    GuardianOutcome, GuardianReason, HumanApprovalAuthority, HumanApprovalReceipt,
    JournalEventInput, JournalEventKind, LeaseError, LeaseLifecycleJournal, PlannedComponent,
    ReceiptOutcome, ResourceBudget, ResourceSnapshot,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Completed,
    Failed,
    Cancelled,
    TimedOut,
    AdmissionRejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionEvent {
    pub component_id: crate::ComponentId,
    pub capabilities: Vec<crate::CapabilityId>,
    pub status: ExecutionStatus,
    pub duration_ms: u64,
    pub estimated_cost: crate::ResourceVector,
    /// Não contém prompt, texto de usuário ou conteúdo documental.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentOutput {
    pub component_id: crate::ComponentId,
    pub capabilities: Vec<crate::CapabilityId>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentFailure {
    pub component_id: crate::ComponentId,
    pub capabilities: Vec<crate::CapabilityId>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub request_id: String,
    pub plan: crate::ExecutionPlan,
    pub outputs: Vec<ComponentOutput>,
    pub failures: Vec<ComponentFailure>,
    pub events: Vec<ExecutionEvent>,
    pub complete: bool,
    /// Post-execution audit failures that did not erase the durable execution receipt.
    #[serde(default)]
    pub journal_warnings: Vec<String>,
}

/// Dependencies and policy for one governed runtime invocation.
///
/// Keeping authorities and execution controls together makes the trust boundary
/// explicit and prevents callers from accidentally omitting a required guard.
pub struct GovernedExecutionContext<'a> {
    pub guardian: &'a Guardian,
    pub control: &'a ExecutionControl,
    pub leases: &'a ExecutionLeaseManager,
    pub ledger: &'a mut ExecutionLedger,
    pub journal: &'a DecisionJournal,
    pub lease_ttl: Duration,
}

pub struct CognitiveRuntime {
    network: AdaptiveCognitiveNetwork,
    snapshot: ResourceSnapshot,
    budget: ResourceBudget,
    executors: ExecutorRegistry,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeError {
    InvalidRequest(String),
    InvalidResources(crate::ResourceError),
    BudgetExceedsAvailability,
    LeaseCapacityExceedsBudget,
    UnknownCapability(crate::CapabilityId),
    NoEligibleComponent(crate::CapabilityId),
    ExecutionAdmission(String),
    ExecutionLedger(String),
    GovernanceDenied(GuardianReason),
    HumanApprovalRequired(GuardianReason),
    GovernanceMismatch,
    GovernanceJournal(String),
    GovernanceJournalAfterExecution {
        report: Box<ExecutionReport>,
        journal_error: String,
    },
    GovernanceJournalFailure {
        primary: Box<RuntimeError>,
        journal_error: String,
    },
}

impl Display for RuntimeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for RuntimeError {}

impl CognitiveRuntime {
    pub fn new(
        network: AdaptiveCognitiveNetwork,
        snapshot: ResourceSnapshot,
        budget: ResourceBudget,
        executors: ExecutorRegistry,
    ) -> Result<Self, RuntimeError> {
        snapshot
            .validate()
            .map_err(RuntimeError::InvalidResources)?;
        if !budget.max.fits_within(&snapshot.available) {
            return Err(RuntimeError::BudgetExceedsAvailability);
        }
        Ok(Self {
            network,
            snapshot,
            budget,
            executors,
        })
    }

    /// Replace only the environmental snapshot and logical budget after validating both.
    ///
    /// Validation completes before either field changes. The cognitive network, learned
    /// feedback, connection weights and executor registry are preserved.
    pub fn replace_resource_state(
        &mut self,
        snapshot: ResourceSnapshot,
        budget: ResourceBudget,
    ) -> Result<(), RuntimeError> {
        snapshot
            .validate()
            .map_err(RuntimeError::InvalidResources)?;
        if !budget.max.fits_within(&snapshot.available) {
            return Err(RuntimeError::BudgetExceedsAvailability);
        }
        self.snapshot = snapshot;
        self.budget = budget;
        Ok(())
    }

    /// Read the exact resource state currently installed in this runtime.
    pub fn resource_state(&self) -> (&ResourceSnapshot, &ResourceBudget) {
        (&self.snapshot, &self.budget)
    }

    pub fn network(&self) -> &AdaptiveCognitiveNetwork {
        &self.network
    }

    pub fn network_mut(&mut self) -> &mut AdaptiveCognitiveNetwork {
        &mut self.network
    }

    pub fn plan(&self, request: &CognitiveRequest) -> Result<crate::ExecutionPlan, RuntimeError> {
        crate::planner::build_plan(
            &self.network,
            request,
            &self.snapshot,
            &self.budget,
            |component_id| self.executors.contains(component_id),
        )
    }

    /// Mantém a execução sequencial legada com um lease privado por tarefa.
    pub fn execute(&self, request: &CognitiveRequest) -> Result<ExecutionReport, RuntimeError> {
        let control = ExecutionControl::unbounded();
        let leases = ExecutionLeaseManager::new(self.budget.max, 1, 0)
            .map_err(|error| RuntimeError::ExecutionAdmission(error.to_string()))?;
        self.execute_with_control(request, &control, &leases)
    }

    /// Executa um plano respeitando cancelamento, deadline e admissão compartilhada.
    ///
    /// Para limitar tarefas concorrentes, execuções independentes devem compartilhar o
    /// mesmo ExecutionLeaseManager. Cada plano permanece sequencial; o paralelismo é entre
    /// tarefas e só ocorre dentro dos limites de leases fornecidos.
    pub fn execute_with_control(
        &self,
        request: &CognitiveRequest,
        control: &ExecutionControl,
        leases: &ExecutionLeaseManager,
    ) -> Result<ExecutionReport, RuntimeError> {
        let lease_state = leases
            .snapshot()
            .map_err(|error| RuntimeError::ExecutionAdmission(error.to_string()))?;
        if !lease_state.capacity.fits_within(&self.budget.max) {
            return Err(RuntimeError::LeaseCapacityExceedsBudget);
        }

        let plan = self.plan(request)?;
        self.execute_plan(request, plan, control, leases, None, None)
    }

    /// Durable execution path without a Guardian-specific policy layer.
    /// Retained for trusted internal callers that already own the authorization boundary.
    pub fn execute_with_ledger(
        &self,
        request: &CognitiveRequest,
        control: &ExecutionControl,
        leases: &ExecutionLeaseManager,
        ledger: &mut ExecutionLedger,
    ) -> Result<ExecutionReport, RuntimeError> {
        self.execute_with_ledger_ttl(request, control, leases, ledger, None, None)
    }

    /// Governed middleware path: bind the action proposal to the actual plan,
    /// evaluate Guardian, durably record the decision, then execute with finite
    /// lease reservations and the existing Execution Ledger.
    ///
    /// This path refuses mismatched action/request IDs, action kinds, resource
    /// envelopes and caller deadlines before any adapter is invoked.
    pub fn execute_governed_with_ledger(
        &self,
        request: &CognitiveRequest,
        proposal: &ActionProposal,
        context: GovernedExecutionContext<'_>,
    ) -> Result<ExecutionReport, RuntimeError> {
        self.execute_governed_with_approval(request, proposal, None, None, context)
    }

    /// Governed execution with an optional independently verified human approval.
    /// The legacy entry point deliberately supplies no approval and therefore keeps
    /// privileged actions blocked until a caller uses this explicit path.
    pub fn execute_governed_with_approval(
        &self,
        request: &CognitiveRequest,
        proposal: &ActionProposal,
        approval: Option<&HumanApprovalReceipt>,
        approval_authority: Option<&dyn HumanApprovalAuthority>,
        context: GovernedExecutionContext<'_>,
    ) -> Result<ExecutionReport, RuntimeError> {
        let GovernedExecutionContext {
            guardian,
            control,
            leases,
            ledger,
            journal,
            lease_ttl,
        } = context;

        if proposal.action_id != request.request_id
            || proposal.action_kind != "cognitive_execution"
            || proposal.target_id.as_deref() != Some("kba-runtime")
            || lease_ttl.is_zero()
        {
            return Err(RuntimeError::GovernanceMismatch);
        }

        let plan = self.plan(request)?;
        if !plan.reserved_resources.fits_within(&proposal.resources) {
            return Err(RuntimeError::GovernanceMismatch);
        }
        if control
            .remaining()
            .map(|remaining| u128::from(proposal.requested_duration_ms) > remaining.as_millis())
            .unwrap_or(false)
        {
            return Err(RuntimeError::GovernanceMismatch);
        }

        let mut proposal_details = BTreeMap::new();
        proposal_details.insert("action_kind".to_owned(), proposal.action_kind.clone());
        proposal_details.insert(
            "risk".to_owned(),
            format!("{:?}", proposal.risk).to_lowercase(),
        );
        proposal_details.insert("policy_id".to_owned(), guardian.policy().policy_id.clone());
        proposal_details.insert(
            "policy_version".to_owned(),
            guardian.policy().version.to_string(),
        );
        let component_risk_floor = plan
            .selections
            .iter()
            .map(|selection| {
                guardian
                    .policy()
                    .component_risk_floor(&selection.component_id.to_string())
            })
            .max()
            .unwrap_or(ActionRisk::Privileged);
        let decision = guardian.evaluate_with_approval_and_floor(
            proposal,
            component_risk_floor,
            approval,
            approval_authority,
        );

        proposal_details.insert(
            "trusted_component_risk_floor".to_owned(),
            format!("{:?}", component_risk_floor).to_lowercase(),
        );
        proposal_details.insert(
            "effective_risk".to_owned(),
            format!("{:?}", decision.effective_risk).to_lowercase(),
        );
        let (journal_kind, terminal_error) = match decision.outcome {
            GuardianOutcome::Permit => (JournalEventKind::ActionPermitted, None),
            GuardianOutcome::Deny => (
                JournalEventKind::ActionDenied,
                Some(RuntimeError::GovernanceDenied(decision.reason)),
            ),
            GuardianOutcome::RequireHuman => (
                JournalEventKind::HumanApprovalRequired,
                Some(RuntimeError::HumanApprovalRequired(decision.reason)),
            ),
        };
        let mut decision_details = BTreeMap::new();
        decision_details.insert("policy_id".to_owned(), decision.policy_id.clone());
        decision_details.insert(
            "policy_version".to_owned(),
            decision.policy_version.to_string(),
        );
        decision_details.insert(
            "outcome".to_owned(),
            format!("{:?}", decision.outcome).to_lowercase(),
        );
        decision_details.insert(
            "reason".to_owned(),
            format!("{:?}", decision.reason).to_lowercase(),
        );
        let mut journal_inputs = vec![
            JournalEventInput {
                subject_id: proposal.action_id.clone(),
                correlation_id: Some(request.request_id.clone()),
                kind: JournalEventKind::ActionProposed,
                details: proposal_details,
            },
            JournalEventInput {
                subject_id: proposal.action_id.clone(),
                correlation_id: Some(request.request_id.clone()),
                kind: journal_kind,
                details: decision_details,
            },
        ];
        if let Some(approval_id) = decision.approval_id.as_ref() {
            journal_inputs.push(JournalEventInput {
                subject_id: proposal.action_id.clone(),
                correlation_id: Some(request.request_id.clone()),
                kind: JournalEventKind::HumanApprovalVerified,
                details: BTreeMap::from([
                    ("approval_id".to_owned(), approval_id.clone()),
                    ("policy_id".to_owned(), decision.policy_id.clone()),
                    (
                        "policy_version".to_owned(),
                        decision.policy_version.to_string(),
                    ),
                ]),
            });
        } else if approval.is_some()
            && matches!(
                decision.reason,
                GuardianReason::HumanApprovalAuthorityUnavailable
                    | GuardianReason::HumanApprovalInvalid
                    | GuardianReason::HumanApprovalScopeMismatch
                    | GuardianReason::HumanApprovalNotYetValid
                    | GuardianReason::HumanApprovalExpired
                    | GuardianReason::HumanApprovalRevoked
            )
        {
            journal_inputs.push(JournalEventInput {
                subject_id: proposal.action_id.clone(),
                correlation_id: Some(request.request_id.clone()),
                kind: JournalEventKind::HumanApprovalRejected,
                details: BTreeMap::from([(
                    "reason".to_owned(),
                    format!("{:?}", decision.reason).to_lowercase(),
                )]),
            });
        }
        journal
            .append_batch(ledger, journal_inputs)
            .map_err(|error| RuntimeError::GovernanceJournal(error.to_string()))?;

        if let Some(error) = terminal_error {
            return Err(error);
        }

        let capped_lease_ttl = lease_ttl.min(Duration::from_millis(proposal.requested_duration_ms));
        let execution = self.execute_with_ledger_ttl(
            request,
            control,
            leases,
            ledger,
            Some(capped_lease_ttl),
            Some(journal),
        );

        match execution {
            Ok(report) => {
                let mut result_details = BTreeMap::new();
                result_details.insert("outcome".to_owned(), "execution_reported".to_owned());
                result_details.insert(
                    "journal_warning_count".to_owned(),
                    report.journal_warnings.len().to_string(),
                );
                match journal.append(
                    ledger,
                    JournalEventInput {
                        subject_id: proposal.action_id.clone(),
                        correlation_id: Some(request.request_id.clone()),
                        kind: JournalEventKind::ExecutionObserved,
                        details: result_details,
                    },
                ) {
                    Ok(_) if report.journal_warnings.is_empty() => Ok(report),
                    Ok(_) => Err(RuntimeError::GovernanceJournalAfterExecution {
                        journal_error: report.journal_warnings.join("; "),
                        report: Box::new(report),
                    }),
                    Err(error) => Err(RuntimeError::GovernanceJournalAfterExecution {
                        report: Box::new(report),
                        journal_error: error.to_string(),
                    }),
                }
            }
            Err(primary) => {
                let mut result_details = BTreeMap::new();
                result_details.insert("outcome".to_owned(), "execution_error".to_owned());
                match journal.append(
                    ledger,
                    JournalEventInput {
                        subject_id: proposal.action_id.clone(),
                        correlation_id: Some(request.request_id.clone()),
                        kind: JournalEventKind::ExecutionObserved,
                        details: result_details,
                    },
                ) {
                    Ok(_) => Err(primary),
                    Err(error) => Err(RuntimeError::GovernanceJournalFailure {
                        primary: Box::new(primary),
                        journal_error: error.to_string(),
                    }),
                }
            }
        }
    }

    fn execute_with_ledger_ttl(
        &self,
        request: &CognitiveRequest,
        control: &ExecutionControl,
        leases: &ExecutionLeaseManager,
        ledger: &mut ExecutionLedger,
        lease_ttl: Option<Duration>,
        journal: Option<&DecisionJournal>,
    ) -> Result<ExecutionReport, RuntimeError> {
        let lease_state = leases
            .snapshot()
            .map_err(|error| RuntimeError::ExecutionAdmission(error.to_string()))?;
        if !lease_state.capacity.fits_within(&self.budget.max) {
            return Err(RuntimeError::LeaseCapacityExceedsBudget);
        }

        let plan = self.plan(request)?;
        let mut metadata = BTreeMap::new();
        metadata.insert(
            "capability_count".to_owned(),
            request.required_capabilities.len().to_string(),
        );
        metadata.insert(
            "selected_component_count".to_owned(),
            plan.selections.len().to_string(),
        );
        metadata.insert(
            "contract_schema_version".to_owned(),
            request.schema_version.to_string(),
        );

        let intent = ExecutionIntent {
            operation_id: request.request_id.clone(),
            operation_kind: "cognitive_execution".to_owned(),
            target_id: Some("kba-runtime".to_owned()),
            metadata,
        };
        let prepared = ledger
            .prepare(&intent)
            .map_err(|error: ExecutionLedgerError| {
                RuntimeError::ExecutionLedger(error.to_string())
            })?;
        if prepared.status != crate::LedgerStatus::Prepared {
            return Err(RuntimeError::ExecutionLedger(format!(
                "A operação {} já existe no estado {:?}; execução repetida bloqueada.",
                request.request_id, prepared.status
            )));
        }
        ledger
            .start(&request.request_id)
            .map_err(|error| RuntimeError::ExecutionLedger(error.to_string()))?;

        // A crash a partir daqui deixa um marcador durável; recovery marca a
        // operação como incerta e nunca a repete automaticamente.
        let report = self.execute_plan(
            request,
            plan,
            control,
            leases,
            lease_ttl,
            journal.map(|journal| (journal, &mut *ledger)),
        )?;
        let selected_count = report.plan.selections.len() as u64;
        let succeeded_count = report.outputs.len() as u64;
        let failed_count = report.failures.len() as u64;
        let duration_ms = report
            .events
            .iter()
            .fold(0_u64, |total, item| total.saturating_add(item.duration_ms));
        let outcome = if report.complete {
            ReceiptOutcome::Succeeded
        } else if succeeded_count > 0 {
            ReceiptOutcome::Partial
        } else {
            ReceiptOutcome::Failed
        };
        let result_code = match &outcome {
            ReceiptOutcome::Succeeded => "execution_completed",
            ReceiptOutcome::Partial => "execution_partial",
            ReceiptOutcome::Failed => "execution_failed",
        };
        let mut receipt_metadata = BTreeMap::new();
        receipt_metadata.insert("event_count".to_owned(), report.events.len().to_string());
        let receipt = ExecutionReceipt {
            outcome,
            result_code: result_code.to_owned(),
            selected_count,
            succeeded_count,
            failed_count,
            duration_ms,
            metadata: receipt_metadata,
        };
        ledger.complete(&request.request_id, &receipt).map_err(|error| {
            RuntimeError::ExecutionLedger(format!(
                "A execução terminou, mas o recibo não pôde ser confirmado; reconciliação necessária: {error}"
            ))
        })?;
        Ok(report)
    }

    fn execute_plan(
        &self,
        request: &CognitiveRequest,
        plan: crate::ExecutionPlan,
        control: &ExecutionControl,
        leases: &ExecutionLeaseManager,
        lease_ttl: Option<Duration>,
        mut journal_context: Option<(&DecisionJournal, &mut ExecutionLedger)>,
    ) -> Result<ExecutionReport, RuntimeError> {
        let mut outputs = Vec::new();
        let mut failures = Vec::new();
        let mut events = Vec::new();
        let mut journal_warnings = Vec::new();

        for selection in &plan.selections {
            let component = self
                .network
                .components()
                .get(&selection.component_id)
                .expect("planner only selects registered components");
            let executor = self
                .executors
                .get(&selection.component_id)
                .expect("planner only selects components with an executor");
            let started = Instant::now();

            if let Err(error) = control.check() {
                record_control_failure(
                    selection,
                    error,
                    started.elapsed().as_millis() as u64,
                    &mut failures,
                    &mut events,
                );
                break;
            }

            let lease_result = match lease_ttl {
                Some(ttl) => leases.acquire_with_ttl(selection.estimated_cost, ttl, control),
                None => leases.acquire(selection.estimated_cost, control),
            };
            let lease = match lease_result {
                Ok(lease) => lease,
                Err(error) => {
                    let status = match error {
                        LeaseError::Cancelled => ExecutionStatus::Cancelled,
                        LeaseError::DeadlineExceeded => ExecutionStatus::TimedOut,
                        _ => ExecutionStatus::AdmissionRejected,
                    };
                    let reason = error.to_string();
                    failures.push(ComponentFailure {
                        component_id: selection.component_id.clone(),
                        capabilities: selection.capabilities.clone(),
                        reason: reason.clone(),
                    });
                    events.push(event(
                        selection,
                        status,
                        started.elapsed().as_millis() as u64,
                        Some(reason),
                    ));
                    break;
                }
            };

            // The durable lease receipt is mandatory on the governed path.
            // If persistence fails, returning here drops the process-local lease
            // and prevents the executor from starting.
            let durable_lease_key = if journal_context.is_some() {
                let lease_key = durable_lease_id(
                    &request.request_id,
                    &selection.component_id.to_string(),
                    lease.id(),
                );
                let ttl_ms = lease_ttl
                    .map(duration_to_ceil_millis)
                    .transpose()?;
                let (_, ledger) = journal_context
                    .as_mut()
                    .expect("journal context was checked above");
                LeaseLifecycleJournal
                    .record_granted(
                        ledger,
                        &lease_key,
                        Some(&request.request_id),
                        lease.cost(),
                        ttl_ms,
                    )
                    .map_err(|error| RuntimeError::GovernanceJournal(error.to_string()))?;
                Some(lease_key)
            } else {
                None
            };

            let execution_control = lease.control();
            let result = executor.execute_controlled(request, component, execution_control);
            let control_error = execution_control.check().err();
            drop(lease);

            if let (Some(lease_key), Some((_, ledger))) =
                (durable_lease_key.as_deref(), journal_context.as_mut())
            {
                if let Err(error) = LeaseLifecycleJournal.record_released(ledger, lease_key) {
                    journal_warnings.push(format!(
                        "durable lease release event not recorded: {error}"
                    ));
                }
            }

            if let Some(error) = control_error {
                record_control_failure(
                    selection,
                    error,
                    started.elapsed().as_millis() as u64,
                    &mut failures,
                    &mut events,
                );
                break;
            }

            match result {
                Ok(value) => {
                    let duration_ms = started.elapsed().as_millis() as u64;
                    outputs.push(ComponentOutput {
                        component_id: selection.component_id.clone(),
                        capabilities: selection.capabilities.clone(),
                        value,
                    });
                    events.push(event(
                        selection,
                        ExecutionStatus::Completed,
                        duration_ms,
                        None,
                    ));
                }
                Err(reason) => {
                    let duration_ms = started.elapsed().as_millis() as u64;
                    failures.push(ComponentFailure {
                        component_id: selection.component_id.clone(),
                        capabilities: selection.capabilities.clone(),
                        reason: reason.clone(),
                    });
                    events.push(event(
                        selection,
                        ExecutionStatus::Failed,
                        duration_ms,
                        Some(reason),
                    ));
                }
            }
        }

        Ok(ExecutionReport {
            request_id: request.request_id.clone(),
            complete: failures.is_empty() && events.len() == plan.selections.len(),
            plan,
            outputs,
            failures,
            events,
            journal_warnings,
        })
    }
}


fn duration_to_ceil_millis(duration: Duration) -> Result<u64, RuntimeError> {
    let mut millis = duration.as_millis();
    if duration.subsec_nanos() % 1_000_000 != 0 {
        millis = millis.saturating_add(1);
    }
    millis = millis.max(1);
    u64::try_from(millis)
        .map_err(|_| RuntimeError::ExecutionAdmission("lease TTL exceeds journal range".to_owned()))
}

fn durable_lease_id(request_id: &str, component_id: &str, process_lease_id: u64) -> String {
    let material = format!("{request_id}:{component_id}:{process_lease_id}");
    let digest = Sha256::digest(material.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("lease-{hex}")
}

fn record_control_failure(
    selection: &PlannedComponent,
    error: ExecutionControlError,
    duration_ms: u64,
    failures: &mut Vec<ComponentFailure>,
    events: &mut Vec<ExecutionEvent>,
) {
    let status = match error {
        ExecutionControlError::Cancelled => ExecutionStatus::Cancelled,
        ExecutionControlError::DeadlineExceeded => ExecutionStatus::TimedOut,
    };
    let reason = error.to_string();
    failures.push(ComponentFailure {
        component_id: selection.component_id.clone(),
        capabilities: selection.capabilities.clone(),
        reason: reason.clone(),
    });
    events.push(event(selection, status, duration_ms, Some(reason)));
}

fn event(
    selection: &PlannedComponent,
    status: ExecutionStatus,
    duration_ms: u64,
    detail: Option<String>,
) -> ExecutionEvent {
    ExecutionEvent {
        component_id: selection.component_id.clone(),
        capabilities: selection.capabilities.clone(),
        status,
        duration_ms,
        estimated_cost: selection.estimated_cost,
        detail,
    }
}
