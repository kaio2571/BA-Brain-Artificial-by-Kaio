// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    plan_with_executor_ids, AdaptiveCognitiveNetwork, CognitiveFeedback, CognitiveRequest,
    ComponentId, DurableLeaseRecoveryReport, ExecutionLedger, ExecutionLedgerError,
    LeaseLifecycleJournal, RecoveryQueueCursor, ResourceBudget,
    ResourceSnapshot, CONTRACT_SCHEMA_VERSION, MAX_LEDGER_PAGE_SIZE,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

pub const HOST_PROTOCOL_VERSION: u16 = 2;
pub const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostState {
    pub network: AdaptiveCognitiveNetwork,
    pub resources: ResourceSnapshot,
    pub budget: ResourceBudget,
    /// IDs para os quais a aplicação possui um executor/adaptador registrado.
    pub available_executors: BTreeSet<ComponentId>,
}

impl HostState {
    pub fn validate(&self) -> Result<(), HostError> {
        self.network
            .validate()
            .map_err(|error| HostError::new("invalid_network", error.to_string()))?;
        self.resources
            .validate()
            .map_err(|error| HostError::new("invalid_resources", error.to_string()))?;
        if !self.budget.max.fits_within(&self.resources.available) {
            return Err(HostError::new(
                "invalid_budget",
                "O orçamento excede os recursos declarados como disponíveis.",
            ));
        }
        for component_id in &self.available_executors {
            let component = self.network.components().get(component_id).ok_or_else(|| {
                HostError::new(
                    "unknown_executor_component",
                    format!("Executor referencia componente inexistente: {component_id}"),
                )
            })?;
            if !component.enabled {
                return Err(HostError::new(
                    "disabled_executor_component",
                    format!("Componente desativado não pode ter executor ativo: {component_id}"),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
pub struct HostRequest {
    pub protocol_version: u16,
    pub request_id: String,
    pub command: HostCommand,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum HostCommand {
    Health,
    ReplaceState {
        state: HostState,
    },
    RestoreLearning {
        network: AdaptiveCognitiveNetwork,
    },
    ExportNetwork,
    Plan {
        request: CognitiveRequest,
    },
    RecordFeedback {
        feedback: CognitiveFeedback,
        learning_rate: f32,
    },
    Inspect,
    LedgerGetOperation {
        operation_id: String,
    },
    LedgerRecoveryQueue {
        after: Option<RecoveryQueueCursor>,
        limit: Option<u16>,
    },
    LedgerStartupLeaseRecovery,
    LedgerListEvents {
        after_sequence: Option<i64>,
        limit: Option<u16>,
    },
    LedgerVerifyIntegrity,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostError {
    pub code: String,
    pub message: String,
}

impl HostError {
    fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    fn from_ledger(error: ExecutionLedgerError) -> Self {
        let code = match &error {
            ExecutionLedgerError::NotFound(_) => "ledger_operation_not_found",
            ExecutionLedgerError::Corrupt(_) => "ledger_integrity_failed",
            ExecutionLedgerError::InvalidField(_) => "ledger_invalid_query",
            ExecutionLedgerError::Sqlite(_) => "ledger_store_error",
            _ => "ledger_query_failed",
        };
        Self::new(code, error.to_string())
    }
}

#[derive(Debug, Serialize)]
pub struct HostResponse {
    pub protocol_version: u16,
    pub request_id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<HostError>,
}

impl HostResponse {
    fn success(request_id: String, result: Value) -> Self {
        Self {
            protocol_version: HOST_PROTOCOL_VERSION,
            request_id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    fn failure(request_id: String, error: HostError) -> Self {
        Self {
            protocol_version: HOST_PROTOCOL_VERSION,
            request_id,
            ok: false,
            result: None,
            error: Some(error),
        }
    }
}

fn valid_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.is_ascii()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
        })
}

#[derive(Default)]
pub struct RuntimeHost {
    state: Option<HostState>,
    restored_learning: Option<AdaptiveCognitiveNetwork>,
    execution_ledger: Option<ExecutionLedger>,
    recovered_interrupted_on_startup: usize,
    recovered_lease_report: DurableLeaseRecoveryReport,
}

impl RuntimeHost {
    /// Open an explicitly configured Ledger and recover interrupted executions
    /// conservatively while holding its exclusive process lock.
    pub fn with_execution_ledger(path: impl AsRef<Path>) -> Result<Self, HostError> {
        let path = path.as_ref();
        if !path.is_absolute() {
            return Err(HostError::new(
                "invalid_ledger_path",
                "KBA_EXECUTION_LEDGER_PATH precisa ser um caminho absoluto.",
            ));
        }
        let mut ledger = ExecutionLedger::open(path)
            .map_err(|error| HostError::new("ledger_open_failed", error.to_string()))?;
        let recovered_interrupted_on_startup = ledger
            .recover_interrupted()
            .map_err(|error| HostError::new("ledger_recovery_failed", error.to_string()))?;
        let recovered_lease_report = LeaseLifecycleJournal
            .reconcile_after_restart(&mut ledger)
            .map_err(|error| HostError::new("lease_recovery_failed", error.to_string()))?;

        Ok(Self {
            execution_ledger: Some(ledger),
            recovered_interrupted_on_startup,
            recovered_lease_report,
            ..Self::default()
        })
    }

    pub fn process_line(&mut self, line: &str) -> (HostResponse, bool) {
        if line.len() > MAX_REQUEST_BYTES {
            return (
                HostResponse::failure(
                    String::new(),
                    HostError::new("request_too_large", "A solicitação excede 4 MiB."),
                ),
                false,
            );
        }

        let request: HostRequest = match serde_json::from_str(line) {
            Ok(request) => request,
            Err(error) => {
                return (
                    HostResponse::failure(
                        String::new(),
                        HostError::new("invalid_json", format!("JSONL inválido: {error}")),
                    ),
                    false,
                );
            }
        };

        if request.request_id.trim().is_empty()
            || request.request_id.len() > 128
            || !request.request_id.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
            })
        {
            return (
                HostResponse::failure(
                    String::new(),
                    HostError::new("invalid_request_id", "request_id inválido."),
                ),
                false,
            );
        }
        if request.protocol_version != HOST_PROTOCOL_VERSION {
            return (
                HostResponse::failure(
                    request.request_id,
                    HostError::new(
                        "unsupported_protocol",
                        format!(
                            "Versão recebida {}, suportada {}.",
                            request.protocol_version, HOST_PROTOCOL_VERSION
                        ),
                    ),
                ),
                false,
            );
        }

        self.dispatch(request.request_id, request.command)
    }

    fn dispatch(&mut self, request_id: String, command: HostCommand) -> (HostResponse, bool) {
        match command {
            HostCommand::Health => (
                HostResponse::success(
                    request_id,
                    json!({
                        "service": "kba-cognitive-runtime",
                        "version": env!("CARGO_PKG_VERSION"),
                        "protocol_version": HOST_PROTOCOL_VERSION,
                        "contract_schema_version": CONTRACT_SCHEMA_VERSION,
                        "execution_ledger_configured": self.execution_ledger.is_some(),
                        "recovered_interrupted_on_startup": self.recovered_interrupted_on_startup,
                        "recovered_interrupted_leases_on_startup": self.recovered_lease_report.interrupted_count
                    }),
                ),
                false,
            ),
            HostCommand::ReplaceState { state } => {
                if let Err(error) = state.validate() {
                    return (HostResponse::failure(request_id, error), false);
                }
                let mut state = state;
                let previous_network = self
                    .state
                    .as_ref()
                    .map(|previous| &previous.network)
                    .or(self.restored_learning.as_ref());
                if let Some(previous) = previous_network {
                    if let Err(error) = state.network.carry_learning_from(previous) {
                        return (
                            HostResponse::failure(
                                request_id,
                                HostError::new("learning_state_rejected", error.to_string()),
                            ),
                            false,
                        );
                    }
                }
                self.restored_learning = None;
                let result = json!({
                    "network_version": state.network.version(),
                    "capability_count": state.network.capabilities().len(),
                    "component_count": state.network.components().len(),
                    "connection_count": state.network.connections().len(),
                    "feedback_count": state.network.feedback_history().len(),
                    "available_executor_count": state.available_executors.len()
                });
                self.state = Some(state);
                (HostResponse::success(request_id, result), false)
            }
            HostCommand::RestoreLearning { network } => {
                if self.state.is_some() || self.restored_learning.is_some() {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "learning_already_initialized",
                                "A rede já foi inicializada nesta sessão.",
                            ),
                        ),
                        false,
                    );
                }
                if let Err(error) = network.validate() {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new("invalid_learning_snapshot", error.to_string()),
                        ),
                        false,
                    );
                }
                let result = json!({
                    "network_version": network.version(),
                    "connection_count": network.connections().len(),
                    "feedback_count": network.feedback_history().len()
                });
                self.restored_learning = Some(network);
                (HostResponse::success(request_id, result), false)
            }
            HostCommand::ExportNetwork => {
                let Some(state) = self.state.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "state_not_configured",
                                "Envie replace_state antes de export_network.",
                            ),
                        ),
                        false,
                    );
                };
                match serde_json::to_value(&state.network) {
                    Ok(network) => (
                        HostResponse::success(request_id, json!({"network": network})),
                        false,
                    ),
                    Err(error) => (
                        HostResponse::failure(
                            request_id,
                            HostError::new("network_export_failed", error.to_string()),
                        ),
                        false,
                    ),
                }
            }
            HostCommand::Plan { request } => {
                let Some(state) = self.state.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "state_not_configured",
                                "Envie replace_state antes de plan.",
                            ),
                        ),
                        false,
                    );
                };
                match plan_with_executor_ids(
                    &state.network,
                    &request,
                    &state.resources,
                    &state.budget,
                    &state.available_executors,
                ) {
                    Ok(plan) => {
                        let result = serde_json::to_value(plan).unwrap_or(Value::Null);
                        (HostResponse::success(request_id, result), false)
                    }
                    Err(error) => (
                        HostResponse::failure(
                            request_id,
                            HostError::new("planning_failed", error.to_string()),
                        ),
                        false,
                    ),
                }
            }
            HostCommand::RecordFeedback {
                feedback,
                learning_rate,
            } => {
                let Some(state) = self.state.as_mut() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "state_not_configured",
                                "Envie replace_state antes de registrar feedback.",
                            ),
                        ),
                        false,
                    );
                };
                match state
                    .network
                    .record_evaluated_feedback(feedback, learning_rate)
                {
                    Ok(update) => (
                        HostResponse::success(
                            request_id,
                            json!({
                                "previous_weight": update.previous_weight,
                                "updated_weight": update.updated_weight,
                                "observations": update.observations,
                                "already_applied": update.already_applied,
                                "network_version": state.network.version()
                            }),
                        ),
                        false,
                    ),
                    Err(error) => (
                        HostResponse::failure(
                            request_id,
                            HostError::new("feedback_rejected", error.to_string()),
                        ),
                        false,
                    ),
                }
            }
            HostCommand::Inspect => {
                let Some(state) = self.state.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new("state_not_configured", "Nenhuma rede foi configurada."),
                        ),
                        false,
                    );
                };
                let result = json!({
                    "network_version": state.network.version(),
                    "capability_ids": state.network.capabilities().keys().collect::<Vec<_>>(),
                    "component_ids": state.network.components().keys().collect::<Vec<_>>(),
                    "connection_count": state.network.connections().len(),
                    "feedback_count": state.network.feedback_history().len(),
                    "available_executor_ids": state.available_executors,
                    "resource_budget": state.budget.max,
                    "available_resources": state.resources.available,
                    "available_targets": state.resources.available_targets
                });
                (HostResponse::success(request_id, result), false)
            }
            HostCommand::LedgerGetOperation { operation_id } => {
                if !valid_operation_id(&operation_id) {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new("ledger_invalid_query", "operation_id inválido."),
                        ),
                        false,
                    );
                }
                let Some(ledger) = self.execution_ledger.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_not_configured",
                                "Configure KBA_EXECUTION_LEDGER_PATH para consultar o Ledger.",
                            ),
                        ),
                        false,
                    );
                };
                match ledger.get_operation(&operation_id) {
                    Ok(Some(operation)) => match serde_json::to_value(operation) {
                        Ok(operation) => (
                            HostResponse::success(request_id, json!({"operation": operation})),
                            false,
                        ),
                        Err(error) => (
                            HostResponse::failure(
                                request_id,
                                HostError::new("ledger_serialization_failed", error.to_string()),
                            ),
                            false,
                        ),
                    },
                    Ok(None) => (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_operation_not_found",
                                "Operação não encontrada no Ledger.",
                            ),
                        ),
                        false,
                    ),
                    Err(error) => (
                        HostResponse::failure(request_id, HostError::from_ledger(error)),
                        false,
                    ),
                }
            }
            HostCommand::LedgerRecoveryQueue { after, limit } => {
                let Some(ledger) = self.execution_ledger.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_not_configured",
                                "Configure KBA_EXECUTION_LEDGER_PATH para consultar o Ledger.",
                            ),
                        ),
                        false,
                    );
                };
                let limit = limit.unwrap_or(50) as usize;
                if limit == 0 || limit > MAX_LEDGER_PAGE_SIZE {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_invalid_query",
                                format!("limit precisa estar entre 1 e {MAX_LEDGER_PAGE_SIZE}."),
                            ),
                        ),
                        false,
                    );
                }
                match ledger.list_recovery_queue_page(after.as_ref(), limit) {
                    Ok(page) => match serde_json::to_value(page) {
                        Ok(page) => (HostResponse::success(request_id, page), false),
                        Err(error) => (
                            HostResponse::failure(
                                request_id,
                                HostError::new("ledger_serialization_failed", error.to_string()),
                            ),
                            false,
                        ),
                    },
                    Err(error) => (
                        HostResponse::failure(request_id, HostError::from_ledger(error)),
                        false,
                    ),
                }
            }
            HostCommand::LedgerListEvents {
                after_sequence,
                limit,
            } => {
                let Some(ledger) = self.execution_ledger.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_not_configured",
                                "Configure KBA_EXECUTION_LEDGER_PATH para consultar o Ledger.",
                            ),
                        ),
                        false,
                    );
                };
                let limit = limit.unwrap_or(50) as usize;
                if limit == 0 || limit > MAX_LEDGER_PAGE_SIZE {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_invalid_query",
                                format!("limit precisa estar entre 1 e {MAX_LEDGER_PAGE_SIZE}."),
                            ),
                        ),
                        false,
                    );
                }
                match ledger.list_events_page(after_sequence.unwrap_or(0), limit) {
                    Ok(page) => match serde_json::to_value(page) {
                        Ok(page) => (HostResponse::success(request_id, page), false),
                        Err(error) => (
                            HostResponse::failure(
                                request_id,
                                HostError::new("ledger_serialization_failed", error.to_string()),
                            ),
                            false,
                        ),
                    },
                    Err(error) => (
                        HostResponse::failure(request_id, HostError::from_ledger(error)),
                        false,
                    ),
                }
            }
            HostCommand::LedgerStartupLeaseRecovery => {
                if self.execution_ledger.is_none() {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_not_configured",
                                "Configure KBA_EXECUTION_LEDGER_PATH para consultar a reconciliação de leases.",
                            ),
                        ),
                        false,
                    );
                }
                match serde_json::to_value(&self.recovered_lease_report) {
                    Ok(report) => (
                        HostResponse::success(request_id, report),
                        false,
                    ),
                    Err(error) => (
                        HostResponse::failure(
                            request_id,
                            HostError::new("ledger_serialization_failed", error.to_string()),
                        ),
                        false,
                    ),
                }
            }
            HostCommand::LedgerVerifyIntegrity => {
                let Some(ledger) = self.execution_ledger.as_ref() else {
                    return (
                        HostResponse::failure(
                            request_id,
                            HostError::new(
                                "ledger_not_configured",
                                "Configure KBA_EXECUTION_LEDGER_PATH para consultar o Ledger.",
                            ),
                        ),
                        false,
                    );
                };
                match ledger.verify_integrity() {
                    Ok(()) => (
                        HostResponse::success(request_id, json!({"integrity": "verified"})),
                        false,
                    ),
                    Err(error) => (
                        HostResponse::failure(request_id, HostError::from_ledger(error)),
                        false,
                    ),
                }
            }
            HostCommand::Shutdown => (
                HostResponse::success(request_id, json!({"shutdown": true})),
                true,
            ),
        }
    }
}
