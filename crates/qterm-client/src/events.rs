//! One reader per access generation. Subscriptions are local leases, so a
//! reconnect can rebuild the entire desired set without duplicating consumers.
use crate::{Client, Error, Result, Scope, socket::Socket};
use qterm_protocol::{
    events::{CatalogChanges, Command, ENDPOINT, Event},
    git::GitSnapshotDto,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::sync::{Notify, OnceCell, watch};

pub(crate) struct Notice {
    pub event: Event,
    pub snapshot: OnceCell<Result<GitSnapshotDto>>,
}
struct Entry {
    refs: usize,
    id: String,
    command: Command,
    feed: watch::Sender<Option<Arc<Notice>>>,
}
pub(crate) struct Hub {
    scope: Scope,
    entries: Mutex<HashMap<String, Entry>>,
    changed: Notify,
    catalog: watch::Sender<CatalogChanges>,
}

pub(crate) struct Subscription {
    hub: Arc<Hub>,
    key: String,
    updates: watch::Receiver<Option<Arc<Notice>>>,
}
impl Subscription {
    pub async fn next(&mut self) -> Result<Arc<Notice>> {
        tokio::select! {
            biased;
            _=self.hub.scope.cancelled()=>Err(Error::Cancelled),
            result=self.updates.changed()=>{
                result.map_err(|_|Error::Disconnected)?;
                self.updates.borrow_and_update().clone().ok_or(Error::Protocol)
            }
        }
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        let mut entries = self.hub.entries.lock().unwrap();
        if let Some(entry) = entries.get_mut(&self.key) {
            entry.refs -= 1;
            if entry.refs == 0 {
                entries.remove(&self.key);
                self.hub.changed.notify_one();
            }
        }
    }
}

impl Client {
    pub(crate) fn event_hub(self: &Arc<Self>) -> Result<Arc<Hub>> {
        let scope = self.scope()?;
        let mut state = self.state.lock().unwrap();
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(state
            .events
            .get_or_insert_with(|| {
                let hub = Arc::new(Hub::new(scope));
                tokio::spawn(hub.clone().run(Arc::downgrade(self)));
                hub
            })
            .clone())
    }
    /// Invalidation counters are process-local hints. /bootstrap is authoritative.
    pub fn catalog_changes(self: &Arc<Self>) -> Result<watch::Receiver<CatalogChanges>> {
        Ok(self.event_hub()?.catalog.subscribe())
    }
}
impl Hub {
    fn new(scope: Scope) -> Self {
        Self {
            scope,
            entries: Default::default(),
            changed: Notify::new(),
            catalog: watch::channel(Default::default()).0,
        }
    }
    pub fn git(self: &Arc<Self>, target: Value) -> Result<Subscription> {
        let key = target.to_string();
        let id = uuid::Uuid::new_v4().to_string();
        self.subscribe(key, id.clone(), Command::Subscribe { id, target })
    }
    pub fn transfer(self: &Arc<Self>, id: &str) -> Result<Subscription> {
        self.subscribe(
            id.into(),
            id.into(),
            Command::WatchTransfer { id: id.into() },
        )
    }
    fn subscribe(
        self: &Arc<Self>,
        key: String,
        id: String,
        command: Command,
    ) -> Result<Subscription> {
        let mut entries = self.entries.lock().unwrap();
        if !entries.contains_key(&key)
            && entries
                .values()
                .filter(|e| std::mem::discriminant(&e.command) == std::mem::discriminant(&command))
                .count()
                >= 32
        {
            return Err(Error::Server {
                status: 429,
                code: "subscriptionLimit".into(),
                message: "订阅数量已达上限".into(),
            });
        }
        let entry = entries.entry(key.clone()).or_insert_with(|| Entry {
            refs: 0,
            id,
            command,
            feed: watch::channel(None).0,
        });
        entry.refs += 1;
        let mut updates = entry.feed.subscribe();
        if updates.borrow().is_some() {
            updates.mark_changed();
        }
        if entry.refs == 1 {
            self.changed.notify_one();
        }
        Ok(Subscription {
            key,
            hub: self.clone(),
            updates,
        })
    }
    fn dispatch(&self, event: Event) {
        let id = match &event {
            Event::CatalogChanged { changes } => {
                self.catalog.send_replace(*changes);
                return;
            }
            Event::RepositoryChanged { id, .. }
            | Event::TransferProgress { id, .. }
            | Event::SubscriptionError { id, .. } => id,
        };
        let entries = self.entries.lock().unwrap();
        if let Some(entry) = entries.values().find(|e| e.id == *id) {
            entry.feed.send_replace(Some(Arc::new(Notice {
                event,
                snapshot: OnceCell::new(),
            })));
        }
    }
    async fn run(self: Arc<Self>, client: Weak<Client>) {
        let mut delay = Duration::from_millis(300);
        loop {
            let Some(owner) = client.upgrade() else {
                return;
            };
            let result = owner
                .socket(
                    ENDPOINT,
                    json!({"version":qterm_protocol::remote::VERSION}),
                    self.scope.clone(),
                )
                .await;
            drop(owner);
            if let Ok(mut socket) = result {
                let started = tokio::time::Instant::now();
                let _ = self.listen(&mut socket).await;
                if started.elapsed() > Duration::from_secs(5) {
                    delay = Duration::from_millis(300);
                }
            }
            tokio::select! {
                _=self.scope.cancelled()=>return,
                _=tokio::time::sleep(crate::recovery::jitter(delay))=>{}
            }
            delay = (delay * 2).min(Duration::from_secs(10));
        }
    }
    async fn listen(&self, socket: &mut Socket) -> Result<()> {
        let mut sent = std::collections::HashSet::<String>::new();
        loop {
            let desired: HashMap<_, _> = self
                .entries
                .lock()
                .unwrap()
                .values()
                .map(|e| (e.id.clone(), e.command.clone()))
                .collect();
            for id in sent.iter().filter(|id| !desired.contains_key(*id)) {
                socket
                    .json(json!(Command::<Value>::Unsubscribe { id: id.clone() }))
                    .await?;
            }
            for (id, command) in &desired {
                if !sent.contains(id) {
                    socket.json(json!(command)).await?;
                }
            }
            sent = desired.into_keys().collect();
            loop {
                tokio::select! {
                    biased;
                    _=self.scope.cancelled()=>return Err(Error::Cancelled),
                    _=self.changed.notified()=>break,
                    message=socket.value()=>self.dispatch(serde_json::from_value(message?).map_err(|_|Error::Protocol)?),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        WebSocketStream,
        tungstenite::{Message, protocol::Role},
    };

    #[tokio::test]
    async fn one_subscription_per_target_with_shared_latest_snapshot_and_generation_cancellation() {
        let scope = Scope::new();
        let hub = Arc::new(Hub::new(scope.clone()));
        let target = json!({"kind":"local","path":"/repo"});
        let mut a = hub.git(target.clone()).unwrap();
        let mut b = hub.git(target.clone()).unwrap();
        let id = hub
            .entries
            .lock()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .id
            .clone();
        assert_eq!(hub.entries.lock().unwrap().len(), 1);
        for revision in 1..=3 {
            hub.dispatch(Event::RepositoryChanged {
                id: id.clone(),
                revision,
            });
        }
        let latest = a.next().await.unwrap();
        assert!(matches!(
            latest.event,
            Event::RepositoryChanged { revision: 3, .. }
        ));
        assert!(Arc::ptr_eq(&latest, &b.next().await.unwrap()));
        let mut c = hub.git(target).unwrap();
        assert!(Arc::ptr_eq(&latest, &c.next().await.unwrap()));
        drop((a, b));
        assert_eq!(hub.entries.lock().unwrap().len(), 1);
        scope.cancel();
        assert!(matches!(c.next().await, Err(Error::Cancelled)));
        drop(c);
        assert!(hub.entries.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn reconnect_resubscribes_git_and_transfers_then_last_drop_unsubscribes() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let hub = Arc::new(Hub::new(Scope::new()));
            let git = hub.git(json!({"kind":"local","path":"/repo"})).unwrap();
            let mut transfer = hub.transfer("task").unwrap();
            let mut git = Some(git);
            for round in 1..=2 {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let mut client = Socket::raw(
                    TcpStream::connect(listener.local_addr().unwrap())
                        .await
                        .unwrap(),
                )
                .await;
                let (server, _) = listener.accept().await.unwrap();
                let mut ws = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
                let run = hub.clone();
                let task = tokio::spawn(async move { run.listen(&mut client).await });
                let mut ids = Vec::new();
                for _ in 0..2 {
                    let msg = ws.next().await.unwrap().unwrap();
                    let v: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
                    ids.push(v["type"].as_str().unwrap().to_owned());
                }
                ids.sort();
                assert_eq!(ids, ["subscribe", "watchTransfer"]);
                let progress = Event::TransferProgress {
                    id: "task".into(),
                    transferred_bytes: round,
                    received_bytes: 0,
                    total_bytes: 10,
                };
                ws.send(Message::Text(json!(progress).to_string().into()))
                    .await
                    .unwrap();
                assert_eq!(transfer.next().await.unwrap().event, progress);
                if round == 2 {
                    drop(git.take());
                    let msg = ws.next().await.unwrap().unwrap();
                    let un: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
                    assert_eq!(un["type"], "unsubscribe");
                }
                ws.close(None).await.unwrap();
                assert!(task.await.unwrap().is_err());
            }
        })
        .await
        .unwrap();
    }
}
