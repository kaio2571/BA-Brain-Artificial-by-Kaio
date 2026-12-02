// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

use crate::ResourceVector;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionControlError {
    Cancelled,
    DeadlineExceeded,
}

impl Display for ExecutionControlError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(formatter, "Tarefa cancelada."),
            Self::DeadlineExceeded => write!(formatter, "Prazo da tarefa excedido."),
        }
    }
}

impl std::error::Error for ExecutionControlError {}

#[derive(Clone)]
pub struct ExecutionControl {
    inner: Arc<ExecutionControlState>,
}

struct ExecutionControlState {
    cancelled: AtomicBool,
    deadline: Option<Arc<Mutex<Instant>>>,
    parent: Option<ExecutionControl>,
}

impl ExecutionControl {
    /// Cria controle limitado por um prazo contado a partir deste instante.
    pub fn with_timeout(timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            inner: Arc::new(ExecutionControlState {
                cancelled: AtomicBool::new(false),
                deadline: Some(Arc::new(Mutex::new(
                    now.checked_add(timeout).unwrap_or(now),
                ))),
                parent: None,
            }),
        }
    }

    /// Cria controle sem deadline; ainda pode ser cancelado explicitamente.
    pub fn unbounded() -> Self {
        Self {
            inner: Arc::new(ExecutionControlState {
                cancelled: AtomicBool::new(false),
                deadline: None,
                parent: None,
            }),
        }
    }

    fn with_deadline_from(parent: &ExecutionControl, deadline: Instant) -> Self {
        Self {
            inner: Arc::new(ExecutionControlState {
                cancelled: AtomicBool::new(false),
                deadline: Some(Arc::new(Mutex::new(deadline))),
                parent: Some(parent.clone()),
            }),
        }
    }

    fn update_deadline(&self, deadline: Instant) -> Result<(), LeaseError> {
        let shared_deadline = self
            .inner
            .deadline
            .as_ref()
            .ok_or(LeaseError::LeaseNotRenewable)?;
        *shared_deadline.lock().map_err(|_| LeaseError::Poisoned)? = deadline;
        Ok(())
    }

    fn local_is_timed_out(&self) -> bool {
        self.inner
            .deadline
            .as_ref()
            .map(|deadline| {
                deadline
                    .lock()
                    .map(|value| Instant::now() >= *value)
                    .unwrap_or(true)
            })
            .unwrap_or(false)
    }

    pub fn cancel(&self) {
        self.inner.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::Acquire)
            || self
                .inner
                .parent
                .as_ref()
                .map(|parent| parent.is_cancelled())
                .unwrap_or(false)
    }

    pub fn is_timed_out(&self) -> bool {
        self.local_is_timed_out()
            || self
                .inner
                .parent
                .as_ref()
                .map(|parent| parent.is_timed_out())
                .unwrap_or(false)
    }

    pub fn remaining(&self) -> Option<Duration> {
        let now = Instant::now();
        let local = self.inner.deadline.as_ref().map(|deadline| {
            deadline
                .lock()
                .map(|value| value.saturating_duration_since(now))
                .unwrap_or(Duration::ZERO)
        });
        let parent = self
            .inner
            .parent
            .as_ref()
            .and_then(|value| value.remaining());
        match (local, parent) {
            (Some(local), Some(parent)) => Some(local.min(parent)),
            (Some(local), None) => Some(local),
            (None, Some(parent)) => Some(parent),
            (None, None) => None,
        }
    }

    pub fn check(&self) -> Result<(), ExecutionControlError> {
        if self.inner.cancelled.load(Ordering::Acquire) {
            return Err(ExecutionControlError::Cancelled);
        }
        if let Some(parent) = &self.inner.parent {
            parent.check()?;
        }
        if self.local_is_timed_out() {
            return Err(ExecutionControlError::DeadlineExceeded);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseError {
    InvalidConfiguration,
    RequestExceedsCapacity,
    QueueFull,
    Cancelled,
    DeadlineExceeded,
    ResourceOverflow,
    InvalidTtl,
    LeaseNotFound,
    LeaseExpired,
    LeaseNotRenewable,
    Poisoned,
}

impl Display for LeaseError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LeaseError {}

impl From<ExecutionControlError> for LeaseError {
    fn from(error: ExecutionControlError) -> Self {
        match error {
            ExecutionControlError::Cancelled => Self::Cancelled,
            ExecutionControlError::DeadlineExceeded => Self::DeadlineExceeded,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionLeaseSnapshot {
    pub capacity: ResourceVector,
    pub reserved: ResourceVector,
    pub active: usize,
    pub waiting: usize,
    pub max_active: usize,
    pub max_waiters: usize,
    /// Reservations whose TTL elapsed and whose owner was cancellation-signaled.
    pub expired: usize,
    /// Reservations cancellation-signaled but not yet released by their owner.
    pub cancelled: usize,
}

#[derive(Default)]
struct LeaseState {
    reserved: ResourceVector,
    active: usize,
    waiting: usize,
    leases: BTreeMap<u64, LeaseRecord>,
}

struct LeaseRecord {
    cost: ResourceVector,
    expires_at: Option<Instant>,
    control: ExecutionControl,
    expired: bool,
    cancelled: bool,
}

struct LeaseManagerInner {
    capacity: ResourceVector,
    max_active: usize,
    max_waiters: usize,
    next_lease_id: AtomicU64,
    state: Mutex<LeaseState>,
    changed: Condvar,
}

#[derive(Clone)]
pub struct ExecutionLeaseManager {
    inner: Arc<LeaseManagerInner>,
}

impl ExecutionLeaseManager {
    pub fn new(
        capacity: ResourceVector,
        max_active: usize,
        max_waiters: usize,
    ) -> Result<Self, LeaseError> {
        if max_active == 0 {
            return Err(LeaseError::InvalidConfiguration);
        }
        Ok(Self {
            inner: Arc::new(LeaseManagerInner {
                capacity,
                max_active,
                max_waiters,
                next_lease_id: AtomicU64::new(1),
                state: Mutex::new(LeaseState::default()),
                changed: Condvar::new(),
            }),
        })
    }

    /// Acquire a process-local lease without an expiry deadline.
    pub fn acquire(
        &self,
        cost: ResourceVector,
        control: &ExecutionControl,
    ) -> Result<ExecutionLease, LeaseError> {
        self.acquire_internal(cost, control, None)
    }

    /// Acquire a process-local lease with a finite TTL.
    ///
    /// Expiration is lazy and deterministic: the next manager access marks an
    /// expired lease and signals its ExecutionControl. The reservation remains
    /// occupied until the owner drops the handle, so a non-cooperative adapter
    /// cannot cause over-admission. No background thread is created. A process
    /// restart discards all in-memory leases; no execution is resumed or replayed.
    pub fn acquire_with_ttl(
        &self,
        cost: ResourceVector,
        ttl: Duration,
        control: &ExecutionControl,
    ) -> Result<ExecutionLease, LeaseError> {
        if ttl.is_zero() || Instant::now().checked_add(ttl).is_none() {
            return Err(LeaseError::InvalidTtl);
        }
        self.acquire_internal(cost, control, Some(ttl))
    }

    fn acquire_internal(
        &self,
        cost: ResourceVector,
        control: &ExecutionControl,
        ttl: Option<Duration>,
    ) -> Result<ExecutionLease, LeaseError> {
        control.check()?;
        if !cost.fits_within(&self.inner.capacity) {
            return Err(LeaseError::RequestExceedsCapacity);
        }

        let mut state = self.inner.state.lock().map_err(|_| LeaseError::Poisoned)?;
        purge_expired(&mut state, Instant::now());
        if state.waiting == 0 && self.can_grant(&state, cost) {
            return self.grant(&mut state, cost, ttl, control.clone());
        }
        if state.waiting >= self.inner.max_waiters {
            return Err(LeaseError::QueueFull);
        }

        state.waiting += 1;
        loop {
            purge_expired(&mut state, Instant::now());
            if let Err(error) = control.check() {
                state.waiting -= 1;
                self.inner.changed.notify_all();
                return Err(error.into());
            }

            if self.can_grant(&state, cost) {
                state.waiting -= 1;
                let lease = self.grant(&mut state, cost, ttl, control.clone())?;
                self.inner.changed.notify_all();
                return Ok(lease);
            }

            let wait_for = control
                .remaining()
                .unwrap_or(WAIT_POLL_INTERVAL)
                .min(WAIT_POLL_INTERVAL);
            let (next_state, _) = self
                .inner
                .changed
                .wait_timeout(state, wait_for)
                .map_err(|_| LeaseError::Poisoned)?;
            state = next_state;
        }
    }

    pub fn snapshot(&self) -> Result<ExecutionLeaseSnapshot, LeaseError> {
        let mut state = self.inner.state.lock().map_err(|_| LeaseError::Poisoned)?;
        purge_expired(&mut state, Instant::now());
        Ok(ExecutionLeaseSnapshot {
            capacity: self.inner.capacity,
            reserved: state.reserved,
            active: state.active,
            waiting: state.waiting,
            max_active: self.inner.max_active,
            max_waiters: self.inner.max_waiters,
            expired: state.leases.values().filter(|lease| lease.expired).count(),
            cancelled: state
                .leases
                .values()
                .filter(|lease| lease.cancelled)
                .count(),
        })
    }

    fn can_grant(&self, state: &LeaseState, cost: ResourceVector) -> bool {
        state.active < self.inner.max_active
            && state
                .reserved
                .checked_add(&cost)
                .is_some_and(|next| next.fits_within(&self.inner.capacity))
    }

    fn grant(
        &self,
        state: &mut LeaseState,
        cost: ResourceVector,
        ttl: Option<Duration>,
        control_for_lease: ExecutionControl,
    ) -> Result<ExecutionLease, LeaseError> {
        let lease_id = loop {
            let current = self.inner.next_lease_id.load(Ordering::Relaxed);
            let next = current.checked_add(1).ok_or(LeaseError::ResourceOverflow)?;
            match self.inner.next_lease_id.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break current,
                Err(_) => continue,
            }
        };
        let expires_at = match ttl {
            Some(value) => Some(
                Instant::now()
                    .checked_add(value)
                    .ok_or(LeaseError::InvalidTtl)?,
            ),
            None => None,
        };
        let lease_control = match expires_at {
            Some(deadline) => ExecutionControl::with_deadline_from(&control_for_lease, deadline),
            None => control_for_lease,
        };
        reserve(state, cost)?;
        state.leases.insert(
            lease_id,
            LeaseRecord {
                cost,
                expires_at,
                control: lease_control.clone(),
                expired: false,
                cancelled: false,
            },
        );
        Ok(ExecutionLease {
            manager: self.clone(),
            cost,
            lease_id,
            control: lease_control,
            released: false,
        })
    }

    /// Signal cooperative cancellation for a lease. Its reservation is retained
    /// until the owner drops the handle, preventing over-admission while a
    /// non-cooperative adapter may still be running.
    pub fn cancel(&self, lease_id: u64) -> Result<bool, LeaseError> {
        let mut state = self.inner.state.lock().map_err(|_| LeaseError::Poisoned)?;
        purge_expired(&mut state, Instant::now());
        let Some(record) = state.leases.get_mut(&lease_id) else {
            return Ok(false);
        };
        record.cancelled = true;
        record.control.cancel();
        self.inner.changed.notify_all();
        Ok(true)
    }

    /// Extend a finite reservation. Unbounded legacy leases cannot be renewed.
    pub fn renew(&self, lease_id: u64, ttl: Duration) -> Result<(), LeaseError> {
        if ttl.is_zero() {
            return Err(LeaseError::InvalidTtl);
        }
        let expires_at = Instant::now()
            .checked_add(ttl)
            .ok_or(LeaseError::InvalidTtl)?;
        let mut state = self.inner.state.lock().map_err(|_| LeaseError::Poisoned)?;
        purge_expired(&mut state, Instant::now());
        let record = state
            .leases
            .get_mut(&lease_id)
            .ok_or(LeaseError::LeaseNotFound)?;
        if record.expired || record.cancelled {
            return Err(LeaseError::LeaseExpired);
        }
        if record.expires_at.is_none() {
            return Err(LeaseError::LeaseNotRenewable);
        }
        record.control.update_deadline(expires_at)?;
        record.expires_at = Some(expires_at);
        self.inner.changed.notify_all();
        Ok(())
    }

    pub fn is_active(&self, lease_id: u64) -> Result<bool, LeaseError> {
        let mut state = self.inner.state.lock().map_err(|_| LeaseError::Poisoned)?;
        purge_expired(&mut state, Instant::now());
        Ok(state
            .leases
            .get(&lease_id)
            .map(|lease| !lease.expired && !lease.cancelled)
            .unwrap_or(false))
    }

    fn release(&self, lease_id: u64) {
        if let Ok(mut state) = self.inner.state.lock() {
            purge_expired(&mut state, Instant::now());
            if release_lease(&mut state, lease_id) {
                self.inner.changed.notify_all();
            }
        }
    }
}

fn release_lease(state: &mut LeaseState, lease_id: u64) -> bool {
    let Some(record) = state.leases.remove(&lease_id) else {
        return false;
    };
    state.reserved = ResourceVector {
        cpu_millis: state
            .reserved
            .cpu_millis
            .saturating_sub(record.cost.cpu_millis),
        ram_bytes: state
            .reserved
            .ram_bytes
            .saturating_sub(record.cost.ram_bytes),
        gpu_millis: state
            .reserved
            .gpu_millis
            .saturating_sub(record.cost.gpu_millis),
        vram_bytes: state
            .reserved
            .vram_bytes
            .saturating_sub(record.cost.vram_bytes),
        npu_units: state
            .reserved
            .npu_units
            .saturating_sub(record.cost.npu_units),
    };
    state.active = state.active.saturating_sub(1);
    true
}

fn purge_expired(state: &mut LeaseState, now: Instant) {
    for record in state.leases.values_mut() {
        if !record.expired
            && !record.cancelled
            && record
                .expires_at
                .map(|expires_at| expires_at <= now)
                .unwrap_or(false)
        {
            record.expired = true;
            record.control.cancel();
        }
    }
}

fn reserve(state: &mut LeaseState, cost: ResourceVector) -> Result<(), LeaseError> {
    state.reserved = state
        .reserved
        .checked_add(&cost)
        .ok_or(LeaseError::ResourceOverflow)?;
    state.active = state
        .active
        .checked_add(1)
        .ok_or(LeaseError::ResourceOverflow)?;
    Ok(())
}

pub struct ExecutionLease {
    manager: ExecutionLeaseManager,
    cost: ResourceVector,
    lease_id: u64,
    control: ExecutionControl,
    released: bool,
}

impl ExecutionLease {
    pub fn id(&self) -> u64 {
        self.lease_id
    }

    pub fn cost(&self) -> ResourceVector {
        self.cost
    }

    /// Deadline- and cancellation-aware control passed to the cooperative adapter.
    pub fn control(&self) -> &ExecutionControl {
        &self.control
    }

    pub fn is_active(&self) -> Result<bool, LeaseError> {
        self.manager.is_active(self.lease_id)
    }

    pub fn renew(&self, ttl: Duration) -> Result<(), LeaseError> {
        self.manager.renew(self.lease_id, ttl)
    }

    /// Signal cooperative cancellation. The reservation remains held until Drop.
    pub fn cancel(&mut self) -> Result<(), LeaseError> {
        if self.released {
            return Ok(());
        }
        if !self.manager.cancel(self.lease_id)? {
            return Err(LeaseError::LeaseNotFound);
        }
        Ok(())
    }
}

impl Drop for ExecutionLease {
    fn drop(&mut self) {
        if !self.released {
            self.manager.release(self.lease_id);
            self.released = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost() -> ResourceVector {
        ResourceVector {
            cpu_millis: 500,
            ram_bytes: 1024,
            gpu_millis: 0,
            vram_bytes: 0,
            npu_units: 0,
        }
    }

    fn manager() -> ExecutionLeaseManager {
        ExecutionLeaseManager::new(cost(), 2, 2).unwrap()
    }

    #[test]
    fn ttl_expiry_signals_cancellation_but_keeps_reservation_until_drop() {
        let manager = manager();
        let control = ExecutionControl::unbounded();
        let lease = manager
            .acquire_with_ttl(cost(), Duration::from_millis(1), &control)
            .unwrap();
        assert!(lease.is_active().unwrap());
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(
            lease.control().check(),
            Err(ExecutionControlError::DeadlineExceeded)
        );
        assert!(control.check().is_ok());

        let snapshot = manager.snapshot().unwrap();
        assert_eq!(snapshot.active, 1);
        assert_eq!(snapshot.expired, 1);
        assert_eq!(snapshot.reserved, cost());
        assert!(!lease.is_active().unwrap());
        drop(lease);
        assert_eq!(manager.snapshot().unwrap().active, 0);
    }

    #[test]
    fn finite_lease_can_be_renewed_and_cancellation_is_cooperative() {
        let manager = manager();
        let control = ExecutionControl::unbounded();
        let mut lease = manager
            .acquire_with_ttl(cost(), Duration::from_millis(50), &control)
            .unwrap();
        lease.renew(Duration::from_secs(1)).unwrap();
        std::thread::sleep(Duration::from_millis(75));
        assert!(lease.is_active().unwrap());
        assert!(lease.control().check().is_ok());
        lease.cancel().unwrap();
        assert!(!lease.is_active().unwrap());
        assert_eq!(
            lease.control().check(),
            Err(ExecutionControlError::Cancelled)
        );
        assert!(control.check().is_ok());
        assert_eq!(manager.snapshot().unwrap().active, 1);
        drop(lease);
        assert_eq!(manager.snapshot().unwrap().active, 0);
    }

    #[test]
    fn expired_lease_cannot_be_renewed_and_releases_capacity_only_after_drop() {
        let manager = manager();
        let control = ExecutionControl::unbounded();
        let expired = manager
            .acquire_with_ttl(cost(), Duration::from_millis(1), &control)
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(
            expired.renew(Duration::from_secs(1)),
            Err(LeaseError::LeaseExpired)
        );
        assert_eq!(manager.snapshot().unwrap().active, 1);
        assert!(control.check().is_ok());
        drop(expired);
        let next = manager.acquire(cost(), &control).unwrap();
        assert_eq!(manager.snapshot().unwrap().active, 1);
        drop(next);
    }
}
