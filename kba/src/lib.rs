// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! K.BA Cognitive Runtime — núcleo operacional inicial da Artificial Brain.
//!
//! Esta crate oferece contratos serializáveis, rede de capacidades, seleção seletiva,
//! orçamento lógico de recursos e feedback avaliado. Motores externos são conectados
//! por implementações de ComponentExecutor.

mod execution_control;
mod execution_ledger;
mod executor;
mod guardian;
mod host;
mod ids;
mod journal;
mod network;
mod persistent_lease;
mod planner;
mod resources;
mod runtime;
mod snapshot_reconciliation;
mod types;

pub use execution_control::{
    ExecutionControl, ExecutionControlError, ExecutionLease, ExecutionLeaseManager,
    ExecutionLeaseSnapshot, LeaseError,
};
pub use execution_ledger::{
    DomainSnapshot, DomainSnapshotInput, DomainSnapshotReceipt, DomainSnapshotsPage,
    ExecutionIntent, ExecutionLedger, ExecutionLedgerError, ExecutionLedgerEvent,
    ExecutionLedgerEventPayload, ExecutionReceipt, LedgerEventsPage, LedgerOperation, LedgerStatus,
    ReceiptOutcome, RecoveryQueueCursor, RecoveryQueuePage, MAX_DOMAIN_SNAPSHOT_BYTES,
    MAX_DOMAIN_SNAPSHOT_PAGE_SIZE, MAX_LEDGER_PAGE_SIZE,
};
pub use executor::{ComponentExecutor, ExecutorRegistry};
pub use guardian::{
    ActionEvidence, ActionProposal, ActionRisk, EvidenceAuthority, EvidenceFreshness,
    EvidenceVerificationError, Guardian, GuardianConfigurationError, GuardianDecision,
    GuardianOutcome, GuardianPolicy, GuardianReason, HumanApprovalAuthority, HumanApprovalReceipt,
    HumanApprovalVerificationError, VerifiedEvidence, VerifiedHumanApproval,
};
pub use host::{
    HostCommand, HostError, HostRequest, HostResponse, HostState, RuntimeHost,
    HOST_PROTOCOL_VERSION, MAX_REQUEST_BYTES,
};
pub use ids::{CapabilityId, ComponentId};
pub use journal::{
    DecisionJournal, JournalEvent, JournalEventInput, JournalEventKind, JournalEventPayload,
    JournalEventsPage,
};
pub use network::{AdaptiveCognitiveNetwork, NetworkError, PlasticityUpdate};
pub use persistent_lease::{
    DurableLeaseJournalError, DurableLeaseRecord, DurableLeaseRecoveryReport, DurableLeaseState,
    LeaseLifecycleJournal,
};
pub use planner::{plan_with_executor_ids, ExecutionPlan, PlannedComponent};
pub use resources::{
    ExecutionTarget, ProcessingProfile, ResourceBudget, ResourceError, ResourceSnapshot,
    ResourceVector,
};
pub use runtime::{
    CognitiveRuntime, ComponentFailure, ComponentOutput, ExecutionEvent, ExecutionReport,
    ExecutionStatus, GovernedExecutionContext, RuntimeError,
};
pub use snapshot_reconciliation::{
    reconcile_domain_snapshots, SnapshotReconciliationFinding, SnapshotReconciliationKind,
    SnapshotReconciliationReport,
};
pub use types::{
    CognitiveCapability, CognitiveConnection, CognitiveFeedback, CognitiveRequest, ConnectionKind,
    FeedbackOutcome, NetworkNode, NeuralComponent, NeuralComponentKind, CONTRACT_SCHEMA_VERSION,
};
