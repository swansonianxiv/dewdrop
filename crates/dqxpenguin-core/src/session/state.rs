use serde::Serialize;

use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum SessionState {
    #[default]
    Idle,
    Preparing,
    InstallingOrUpdating,
    Ready,
    Launching,
    Running,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SessionEvent {
    StartPrepare,
    BeginInstallOrUpdate,
    MarkReady,
    BeginLaunch,
    MarkRunning,
    BeginStop,
    FinishStop,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LaunchMode {
    JapaneseBase,
    EnglishClarity { autorun: bool },
    ConfigUtility,
    UpdateOnly,
}

const HISTORY_LIMIT: usize = 64;

#[derive(Debug, Default)]
pub struct SessionMachine {
    state: SessionState,
    history: Vec<(SessionState, SessionEvent, SessionState)>,
}

impl SessionMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn history(&self) -> &[(SessionState, SessionEvent, SessionState)] {
        &self.history
    }

    pub fn apply(&mut self, event: SessionEvent) -> Result<SessionState> {
        use SessionEvent::*;
        use SessionState::*;

        let from = self.state;
        let next = match (from, event) {
            (Idle, StartPrepare) => Preparing,
            (Preparing | Ready | Running, BeginInstallOrUpdate) => InstallingOrUpdating,
            (Preparing | InstallingOrUpdating, MarkReady) | (Stopping, FinishStop) => Ready,
            (Ready | InstallingOrUpdating, BeginLaunch) => Launching,
            (Launching, MarkRunning) => Running,
            (Launching | Running, BeginStop) => Stopping,
            (_, Fail) if from != Idle => Idle,
            _ => return Err(CoreError::InvalidSessionTransition { from, event }),
        };
        if self.history.len() == HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.history.push((from, event, next));
        self.state = next;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionEvent::*, SessionState::*, *};

    #[test]
    fn validates_transitions_and_keeps_only_recent_history() {
        let mut machine = SessionMachine::new();
        for _ in 0..10 {
            for (event, expected) in [
                (StartPrepare, Preparing),
                (BeginInstallOrUpdate, InstallingOrUpdating),
                (MarkReady, Ready),
                (BeginLaunch, Launching),
                (MarkRunning, Running),
                (BeginInstallOrUpdate, InstallingOrUpdating),
                (BeginLaunch, Launching),
                (BeginStop, Stopping),
                (FinishStop, Ready),
                (Fail, Idle),
            ] {
                assert_eq!(machine.apply(event).unwrap(), expected);
            }
        }
        assert_eq!(machine.history().len(), HISTORY_LIMIT);
        assert_eq!(machine.history().last(), Some(&(Ready, Fail, Idle)));
    }

    #[test]
    fn rejection_is_atomic_and_failure_resets_every_active_state() {
        for from in [
            Idle,
            Preparing,
            InstallingOrUpdating,
            Ready,
            Launching,
            Running,
            Stopping,
        ] {
            let mut machine = SessionMachine {
                state: from,
                ..Default::default()
            };
            let event = if from == Idle { Fail } else { StartPrepare };
            assert!(matches!(
                machine.apply(event),
                Err(CoreError::InvalidSessionTransition { from: state, event: e })
                    if state == from && e == event
            ));
            assert_eq!(machine.state(), from);
            assert!(machine.history().is_empty());
            if from != Idle {
                assert_eq!(machine.apply(Fail).unwrap(), Idle);
            }
        }
    }
}
