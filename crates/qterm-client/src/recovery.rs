//! A recovery batch belongs to one ready period of a single server.
use crate::{Client, Error, Result, Scope};
use std::{collections::HashSet, sync::Arc, time::Duration};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub(crate) struct Recovery {
    slots: Arc<Semaphore>,
    background: Arc<Semaphore>,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(4)),
            background: Arc::new(Semaphore::new(2)),
        }
    }
}

pub(crate) struct Permit {
    _slot: OwnedSemaphorePermit,
    _background: Option<OwnedSemaphorePermit>,
}

pub(crate) fn jitter(delay: Duration) -> Duration {
    let pct = (uuid::Uuid::new_v4().as_u128() % 21) as u32;
    delay + delay * pct / 100
}

impl Client {
    pub fn visible_blocks(&self, keys: impl IntoIterator<Item = String>) {
        let keys: HashSet<_> = keys.into_iter().collect();
        self.state.lock().unwrap().visible = keys;
    }

    pub fn retry_delay(&self, key: &str, attempt: u32) -> Duration {
        let extra = if self.state.lock().unwrap().visible.contains(key) {
            0
        } else {
            120
        };
        jitter(Duration::from_millis(300 * u64::from(attempt) + extra))
    }

    pub(crate) async fn reserve_attach(&self, key: &str, scope: &Scope) -> Result<Permit> {
        let (batch, visible) = {
            let state = self.state.lock().unwrap();
            (state.recovery.clone(), state.visible.contains(key))
        };
        tokio::select! {
            biased;
            _ = scope.cancelled() => Err(Error::Cancelled),
            permit = async {
                let background = if visible { None } else {
                    Some(batch.background.clone().acquire_owned().await.map_err(|_| Error::Cancelled)?)
                };
                let slot = batch.slots.clone().acquire_owned().await.map_err(|_| Error::Cancelled)?;
                Ok(Permit { _slot: slot, _background: background })
            } => permit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Access;
    use tokio::time::timeout;

    #[tokio::test]
    async fn background_attachments_leave_two_slots_and_locks_cancel_waiters() {
        let client = Client::new("http://127.0.0.1:1", false).unwrap();
        client.transition(Access::Ready);
        client.visible_blocks(["focus".to_owned()]);
        let scope = client.scope().unwrap();
        let mut permits = Vec::new();
        for key in ["a", "b", "focus", "focus"] {
            permits.push(
                timeout(Duration::from_secs(1), client.reserve_attach(key, &scope))
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        let waiting = client.reserve_attach("background", &scope);
        tokio::pin!(waiting);
        assert!(futures_util::poll!(&mut waiting).is_pending());
        permits.pop();
        assert!(futures_util::poll!(&mut waiting).is_pending());
        client.transition(Access::Locked);
        assert!(matches!(waiting.await, Err(Error::Cancelled)));
        client.transition(Access::Ready);
        let fresh = client.scope().unwrap();
        assert!(
            timeout(Duration::from_secs(1), client.reserve_attach("a", &fresh))
                .await
                .unwrap()
                .is_ok()
        );
        assert!(scope.is_cancelled());
        assert!(client.retry_delay("focus", 1) < client.retry_delay("background", 1));
    }
}
