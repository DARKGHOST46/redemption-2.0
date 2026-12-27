//! Versioned, typed message bus enforcing strict module isolation between shell subsystems.
//!
//! Each subsystem owns its state, data models, UI, and lifecycle and communicates exclusively
//! through explicit `BusEnvelope` messages routed by `ModuleId`. Queues are bounded so a stalled
//! or failing subsystem can never cascade into another module.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use thiserror::Error;

/// Current wire contract version for inter-module envelopes.
pub const BUS_SCHEMA_VERSION: u16 = 1;

/// Identifies an isolated shell subsystem with independent state and lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleId {
    Host,
    Taskbar,
    Launcher,
    TaskManager,
    Assistant,
    Explorer,
    Weather,
    Platform,
    Glass,
}

/// Lifecycle state tracked per subsystem so failures remain isolated and restartable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubsystemState {
    Stopped,
    Running,
    Faulted,
    Restarting,
}

/// Versioned, explicitly routed message envelope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusEnvelope<P> {
    pub schema_version: u16,
    pub seq: u64,
    pub from: ModuleId,
    pub to: ModuleId,
    pub payload: P,
}

impl<P> BusEnvelope<P> {
    pub fn new(seq: u64, from: ModuleId, to: ModuleId, payload: P) -> Self {
        Self {
            schema_version: BUS_SCHEMA_VERSION,
            seq,
            from,
            to,
            payload,
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BusError {
    #[error("incompatible message schema version {got}; expected {expected}")]
    VersionMismatch { expected: u16, got: u16 },
    #[error("mailbox for module {0:?} is full (limit {1})")]
    QueueFull(ModuleId, usize),
    #[error("module {0:?} is currently faulted and isolated")]
    TargetFaulted(ModuleId),
}

/// Owned, isolated state container for a single subsystem with restartable fault containment.
#[derive(Debug)]
pub struct IsolatedState<S> {
    module: ModuleId,
    status: SubsystemState,
    inner: S,
}

impl<S> IsolatedState<S> {
    pub fn new(module: ModuleId, inner: S) -> Self {
        Self {
            module,
            status: SubsystemState::Running,
            inner,
        }
    }

    pub fn module(&self) -> ModuleId {
        self.module
    }

    pub fn status(&self) -> SubsystemState {
        self.status
    }

    pub fn get(&self) -> Option<&S> {
        (self.status == SubsystemState::Running).then_some(&self.inner)
    }

    pub fn get_mut(&mut self) -> Option<&mut S> {
        (self.status == SubsystemState::Running).then_some(&mut self.inner)
    }

    pub fn mark_faulted(&mut self) {
        self.status = SubsystemState::Faulted;
    }

    pub fn restart(&mut self, fresh: S) {
        self.status = SubsystemState::Restarting;
        self.inner = fresh;
        self.status = SubsystemState::Running;
    }
}

/// Bounded per-module mailbox router with schema validation and fault isolation.
#[derive(Debug)]
pub struct MessageBus<P> {
    max_per_mailbox: usize,
    next_seq: u64,
    states: HashMap<ModuleId, SubsystemState>,
    mailboxes: HashMap<ModuleId, VecDeque<BusEnvelope<P>>>,
}

impl<P> MessageBus<P> {
    pub fn new(max_per_mailbox: usize) -> Self {
        Self {
            max_per_mailbox: max_per_mailbox.max(1),
            next_seq: 1,
            states: HashMap::new(),
            mailboxes: HashMap::new(),
        }
    }

    pub fn set_state(&mut self, module: ModuleId, state: SubsystemState) {
        self.states.insert(module, state);
        if state == SubsystemState::Stopped {
            self.mailboxes.remove(&module);
        }
    }

    pub fn state(&self, module: ModuleId) -> SubsystemState {
        self.states
            .get(&module)
            .copied()
            .unwrap_or(SubsystemState::Running)
    }

    /// Sends a typed payload from `from` to `to` under the current schema version.
    pub fn send(&mut self, from: ModuleId, to: ModuleId, payload: P) -> Result<u64, BusError> {
        let seq = self.next_seq;
        self.next_seq += 1;
        let envelope = BusEnvelope::new(seq, from, to, payload);
        self.deliver(envelope)?;
        Ok(seq)
    }

    /// Routes an existing envelope after validating schema version and target health.
    pub fn deliver(&mut self, envelope: BusEnvelope<P>) -> Result<(), BusError> {
        if envelope.schema_version != BUS_SCHEMA_VERSION {
            return Err(BusError::VersionMismatch {
                expected: BUS_SCHEMA_VERSION,
                got: envelope.schema_version,
            });
        }
        if self.state(envelope.to) == SubsystemState::Faulted {
            return Err(BusError::TargetFaulted(envelope.to));
        }
        let q = self.mailboxes.entry(envelope.to).or_default();
        if q.len() >= self.max_per_mailbox {
            return Err(BusError::QueueFull(envelope.to, self.max_per_mailbox));
        }
        q.push_back(envelope);
        Ok(())
    }

    /// Drains all pending messages destined exclusively for `module`.
    pub fn drain(&mut self, module: ModuleId) -> Vec<BusEnvelope<P>> {
        self.mailboxes
            .get_mut(&module)
            .map(|q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_envelopes_and_isolates_faulted_subsystems() {
        let mut bus = MessageBus::new(2);
        assert!(bus.send(ModuleId::Taskbar, ModuleId::Launcher, "open").is_ok());
        assert!(bus.send(ModuleId::Taskbar, ModuleId::Launcher, "focus").is_ok());
        assert_eq!(
            bus.send(ModuleId::Taskbar, ModuleId::Launcher, "overflow"),
            Err(BusError::QueueFull(ModuleId::Launcher, 2))
        );

        bus.set_state(ModuleId::TaskManager, SubsystemState::Faulted);
        assert_eq!(
            bus.send(ModuleId::Taskbar, ModuleId::TaskManager, "refresh"),
            Err(BusError::TargetFaulted(ModuleId::TaskManager))
        );

        let bad = BusEnvelope {
            schema_version: 99,
            seq: 10,
            from: ModuleId::Host,
            to: ModuleId::Explorer,
            payload: "stale",
        };
        assert_eq!(
            bus.deliver(bad),
            Err(BusError::VersionMismatch {
                expected: BUS_SCHEMA_VERSION,
                got: 99,
            })
        );

        let msgs = bus.drain(ModuleId::Launcher);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].payload, "open");
        assert_eq!(msgs[1].payload, "focus");
        assert!(bus.drain(ModuleId::Launcher).is_empty());

        // Restarting clears fault state cleanly without touching other modules.
        bus.set_state(ModuleId::TaskManager, SubsystemState::Restarting);
        bus.set_state(ModuleId::TaskManager, SubsystemState::Running);
        assert!(
            bus.send(ModuleId::Host, ModuleId::TaskManager, "restart-ok")
                .is_ok()
        );
    }

    #[test]
    fn isolated_state_contains_faults_and_restarts_cleanly() {
        let mut cell = IsolatedState::new(ModuleId::Taskbar, 1u32);
        assert_eq!(cell.module(), ModuleId::Taskbar);
        assert_eq!(cell.get().copied(), Some(1));
        cell.mark_faulted();
        assert_eq!(cell.status(), SubsystemState::Faulted);
        assert!(cell.get().is_none());
        cell.restart(42);
        assert_eq!(cell.status(), SubsystemState::Running);
        assert_eq!(cell.get().copied(), Some(42));
    }
}
