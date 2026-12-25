//! Track a local process from before spawn through wait(), even if the
//! display or the async task owning its session has already gone away.
use super::{LocalSession, LocalSessionError};
use std::{
    collections::HashMap,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

#[derive(Default)]
struct State {
    stopping: bool,
    live: usize,
    entries: HashMap<String, Arc<LocalSession>>,
}

#[derive(Default)]
pub(super) struct Registry {
    state: Mutex<State>,
    stopped: Condvar,
}

pub(super) struct Process(Arc<Registry>);

impl Drop for Process {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        state.live -= 1;
        if state.live == 0 {
            self.0.stopped.notify_all();
        }
    }
}

impl Registry {
    pub fn begin(self: &Arc<Self>) -> Result<Process, LocalSessionError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?;
        if state.stopping {
            return Err(LocalSessionError::ControlUnavailable);
        }
        state.live += 1;
        Ok(Process(self.clone()))
    }

    pub fn register(
        &self,
        id: String,
        session: Arc<LocalSession>,
    ) -> Result<(), LocalSessionError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?;
        if state.stopping {
            return Err(LocalSessionError::ControlUnavailable);
        }
        state.entries.insert(id, session);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Arc<LocalSession>, LocalSessionError> {
        self.state
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?
            .entries
            .get(id)
            .cloned()
            .ok_or(LocalSessionError::SessionNotFound)
    }

    pub fn remove(&self, id: &str) -> Result<Arc<LocalSession>, LocalSessionError> {
        self.state
            .lock()
            .map_err(|_| LocalSessionError::ControlUnavailable)?
            .entries
            .remove(id)
            .ok_or(LocalSessionError::SessionNotFound)
    }

    pub fn shutdown(&self, timeout: Duration) -> bool {
        // Never hold the registry lock while signaling a child or dropping
        // its master. ConPTY shutdown may wait for a pipe to drain.
        let entries = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.stopping = true;
            std::mem::take(&mut state.entries)
        };
        for session in entries.values() {
            let _ = session.stop();
        }
        drop(entries);
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (state, _) = self
            .stopped
            .wait_timeout_while(state, timeout, |s| s.live != 0)
            .unwrap_or_else(|e| e.into_inner());
        state.live == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shutdown_monitors_pending_spawns_and_stops_accepting_new_ones() {
        let registry = Arc::new(Registry::default());
        let pending = registry.begin().unwrap();
        assert!(!registry.shutdown(Duration::ZERO));
        assert!(registry.begin().is_err());
        drop(pending);
        assert!(registry.shutdown(Duration::ZERO));
    }
}
