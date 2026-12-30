//! An asynchronous paste takes one place in the same bounded FIFO as keys
//! and resizes. Cancel by dropping the reservation. A viewer keeps consuming
//! and acknowledging output while the producer waits for a user decision.
use super::{Control, Driver, Edit, Grid, Phase, SessionView, Shared, Slot};
use std::sync::{Arc, Weak};
use tokio::sync::oneshot;

pub struct Reservation {
    shared: Weak<Shared>,
    sender: oneshot::Sender<Control>,
}
impl Reservation {
    pub fn commit(self, data: Vec<u8>) -> Result<(), &'static str> {
        let shared = self.shared.upgrade().ok_or("原终端已关闭")?;
        if !shared.active() || shared.state.lock().unwrap().phase != Phase::Ready {
            return Err("原终端未连接");
        }
        if !data.is_empty() {
            self.sender
                .send(shared.input(data)?)
                .map_err(|_| "粘贴已取消")?;
            let _ = shared.grid.try_send(Grid::Edit(Edit::Bottom));
        }
        Ok(())
    }
    pub fn is_closed(&self) -> bool {
        self.sender.is_closed() || self.shared.upgrade().is_none_or(|s| !s.active())
    }
}
impl SessionView {
    pub fn reserve_input(&self) -> Result<Reservation, &'static str> {
        let state = self.shared.state.lock().unwrap();
        if state.phase != Phase::Ready {
            return Err("终端尚未就绪");
        }
        let (sender, rx) = oneshot::channel();
        self.shared
            .controls
            .try_send(Slot::Deferred(rx))
            .map_err(|_| "输入队列已满或会话已关闭")?;
        Ok(Reservation {
            shared: Arc::downgrade(&self.shared),
            sender,
        })
    }
}
impl Driver {
    pub(crate) async fn next(
        &self,
        waiting: &mut Option<oneshot::Receiver<Control>>,
    ) -> Result<Control, async_channel::RecvError> {
        loop {
            // Keep the pending receiver outside this future: another branch
            // of select! may win (for example an unrelated PTY packet).
            if let Some(receiver) = waiting {
                let result = receiver.await;
                *waiting = None;
                if let Ok(value) = result {
                    return Ok(value);
                }
            }
            match self.controls.recv().await? {
                Slot::Immediate(control) => return Ok(control),
                Slot::Deferred(receiver) => *waiting = Some(receiver),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    use qterm_terminal::{Role, Size};
    use std::time::Duration;
    #[tokio::test]
    async fn pending_paste_survives_select_cancellation_and_precedes_later_input() {
        let (s, d) = Session::create(Role::Viewer, Size::new(80, 24)).unwrap();
        d.shared.phase(Phase::Ready);
        let paste = s.reserve_input().unwrap();
        s.write("key").unwrap();
        let mut waiting = None;
        assert!(
            tokio::time::timeout(Duration::from_millis(15), d.next(&mut waiting))
                .await
                .is_err()
        );
        paste.commit(b"paste".to_vec()).unwrap();
        for bytes in ["paste", "key"] {
            let Control::Input(data, _) = d.next(&mut waiting).await.unwrap() else {
                panic!()
            };
            assert_eq!(data, bytes.as_bytes())
        }
        let skipped = s.reserve_input().unwrap();
        s.write("after").unwrap();
        drop(skipped);
        let Control::Input(data, _) = d.next(&mut waiting).await.unwrap() else {
            panic!()
        };
        assert_eq!(data, b"after");
        let late = s.reserve_input().unwrap();
        s.close();
        assert!(late.commit(vec![1]).is_err());
    }
}
