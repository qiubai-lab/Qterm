//! One handle per connection attempt. Dropping it invalidates the entire generation,
//! including late handshakes. Producers never call into GPUI.
use async_channel::{Receiver, Sender};
use qterm_terminal::{
    ActivityProtocol, Effect, Frame, Palette, Position, Role, Screen, SelectionKind, Size,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

const INPUT_BUDGET: usize = 4 * 1024 * 1024;
const QUEUE_DEPTH: usize = 96;
const ALERT_DEPTH: usize = 8;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Challenge {
    pub nonce: Uuid,
    pub host: String,
    pub algorithm: String,
    pub fingerprint: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Phase {
    Connecting(String),
    Verify(Challenge),
    Ready,
    Closed,
    Failed(String),
}

impl Phase {
    pub fn ended(&self) -> bool {
        matches!(self, Self::Closed | Self::Failed(_))
    }
}

#[derive(Clone, Debug)]
pub struct Status {
    pub phase: Phase,
    pub session_id: Option<String>,
    pub cwd: Option<String>,
    pub search: (usize, usize),
    pub warning: Option<String>,
    pub(crate) task_running: bool,
    // Size used to open this transport, or the latest resize it accepted.
    // A new remote attachment resets this even if the Session survives.
    pub(crate) requested_size: Size,
}

#[derive(Debug)]
pub enum Alert {
    Clipboard(String),
    Attention(String),
}

pub enum Edit {
    Scroll(i32),
    /// Absolute distance from the live bottom, in scrollback lines.
    ScrollTo(usize),
    Bottom,
    Select(Position, SelectionKind),
    Extend(Position),
    SelectAll,
    Deselect,
    Clear,
    Search(String, isize),
}

pub(crate) enum Grid {
    Preferences,
    Data(Vec<u8>),
    Remote(qterm_client::Packet, tokio::sync::oneshot::Sender<()>),
    Resize {
        size: Size,
        conpty: bool,
        done: tokio::sync::oneshot::Sender<()>,
    },
    Edit(Edit),
}

mod input;
pub use input::Reservation;
pub(crate) enum Slot {
    Immediate(Control),
    Deferred(tokio::sync::oneshot::Receiver<Control>),
}
pub(crate) enum Control {
    Input(Vec<u8>, OwnedSemaphorePermit),
    Resize(Size),
    Decide(Uuid, bool),
}

pub(crate) struct Shared {
    pub state: Mutex<Status>,
    pub screen: Mutex<Screen>,
    pub palette: tokio::sync::watch::Sender<Palette>,
    pub active: AtomicBool,
    pub dirty: Sender<()>,
    alerts: Sender<(u64, Alert)>,
    // Odd values mean off. Even a quick off/on must retire previous reports.
    notifications: AtomicU64,
    activity: [AtomicU64; ActivityProtocol::ALL.len()],
    pub controls: Sender<Slot>,
    pub grid: Sender<Grid>,
    pub cancel: Sender<()>,
    budget: Arc<Semaphore>,
}

pub(crate) struct Driver {
    pub shared: Arc<Shared>,
    pub controls: Receiver<Slot>,
    pub cancel: Receiver<()>,
}

pub(crate) type StopResult = tokio::sync::oneshot::Sender<qterm_client::Result<()>>;

/// An interactive view of one generation. Only the owning Session consumes
/// update/alert queues and controls the lifetime of the transport.
#[derive(Clone)]
pub struct SessionView {
    pub generation: Uuid,
    shared: Arc<Shared>,
}

pub struct Session {
    view: SessionView,
    dirty: Receiver<()>,
    alerts: Receiver<(u64, Alert)>,
    pub(crate) remote_close: Option<tokio::sync::oneshot::Sender<StopResult>>,
}
impl std::ops::Deref for Session {
    type Target = SessionView;

    fn deref(&self) -> &Self::Target {
        &self.view
    }
}

fn set_enabled(epoch: &AtomicU64, enabled: bool) -> bool {
    epoch
        .try_update(Ordering::AcqRel, Ordering::Acquire, |value| {
            ((value & 1 == 0) != enabled).then_some(value.wrapping_add(1))
        })
        .is_ok()
}

impl Session {
    #[cfg(test)]
    pub(crate) fn create(role: Role, size: Size) -> std::io::Result<(Self, Driver)> {
        Self::create_with_palette(role, size, Palette::default())
    }

    pub(crate) fn create_with_palette(
        role: Role,
        size: Size,
        initial: Palette,
    ) -> std::io::Result<(Self, Driver)> {
        let (dirty_tx, dirty) = async_channel::bounded(1);
        let (alert_tx, alerts) = async_channel::bounded(ALERT_DEPTH);
        let (control_tx, controls) = async_channel::bounded(256);
        let (grid_tx, grid) = async_channel::bounded(QUEUE_DEPTH);
        let (cancel_tx, cancel) = async_channel::bounded(1);
        let (palette, colors) = tokio::sync::watch::channel(initial);
        let shared = Arc::new(Shared {
            palette,
            state: Mutex::new(Status {
                phase: Phase::Connecting("正在连接".into()),
                session_id: None,
                cwd: None,
                search: (0, 0),
                warning: None,
                task_running: false,
                requested_size: size,
            }),
            screen: Mutex::new(Screen::with_palette(role, size, initial)),
            active: AtomicBool::new(true),
            dirty: dirty_tx,
            alerts: alert_tx,
            notifications: AtomicU64::new(0),
            activity: Default::default(),
            controls: control_tx,
            grid: grid_tx,
            cancel: cancel_tx,
            budget: Arc::new(Semaphore::new(INPUT_BUDGET)),
        });
        let parser = shared.clone();
        std::thread::Builder::new()
            .name("qterm-grid".into())
            .spawn(move || parser.parse(grid, colors))?;
        let handle = Self {
            view: SessionView {
                generation: Uuid::new_v4(),
                shared: shared.clone(),
            },
            dirty,
            alerts,
            remote_close: None,
        };
        Ok((
            handle,
            Driver {
                shared,
                controls,
                cancel,
            },
        ))
    }

    pub fn updates(&self) -> Receiver<()> {
        self.dirty.clone()
    }
    pub fn take_warning(&self) -> Option<String> {
        self.shared.state.lock().unwrap().warning.take()
    }
    pub fn set_palette(&self, palette: Palette) {
        if self.shared.palette.send_if_modified(|current| {
            let changed = *current != palette;
            *current = palette;
            changed
        }) {
            // A full queue already guarantees the parser will check the latest
            // value. Never block GPUI on a large search or terminal reflow.
            let _ = self.shared.grid.try_send(Grid::Preferences);
        }
    }
    pub fn set_activity_enabled(&self, protocol: ActivityProtocol, enabled: bool) {
        if set_enabled(&self.shared.activity[protocol as usize], enabled) {
            let _ = self.shared.grid.try_send(Grid::Preferences);
        }
    }
    pub fn set_notifications(&self, enabled: bool) {
        set_enabled(&self.shared.notifications, enabled);
    }
    pub fn alerts(&self) -> impl Iterator<Item = Alert> + '_ {
        std::iter::from_fn(|| self.alerts.try_recv().ok())
            .take(ALERT_DEPTH)
            .filter_map(|(epoch, alert)| {
                if matches!(alert, Alert::Attention(_))
                    && epoch != self.shared.notifications.load(Ordering::Acquire)
                {
                    None
                } else {
                    Some(alert)
                }
            })
    }

    /// Explicit panel close stops a retained server PTY. Dropping a viewer
    /// because of network loss, locking or application exit only detaches.
    pub fn terminate(mut self) -> Option<tokio::sync::oneshot::Receiver<qterm_client::Result<()>>> {
        self.close();
        self.remote_close.take().map(|sender| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let _ = sender.send(tx);
            rx
        })
    }
    pub fn close(&self) {
        self.shared.stop()
    }
}

impl SessionView {
    /// Background tabs need the activity flag without cloning a frame or
    /// waiting for the grid thread. Ignore output from a closing transport.
    pub fn task_running(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.phase == Phase::Ready && state.task_running
    }

    pub fn status(&self) -> Status {
        self.shared.state.lock().unwrap().clone()
    }
    /// Visible panels only. Never wait on a parser doing a search or reflow.
    pub fn try_frame(&self) -> Option<Frame> {
        if let Ok(screen) = self.shared.screen.try_lock() {
            Some(screen.frame())
        } else {
            self.shared.notify();
            None
        }
    }

    pub fn write(&self, data: impl Into<Vec<u8>>) -> Result<(), &'static str> {
        let state = self.shared.state.lock().unwrap();
        if state.phase != Phase::Ready {
            return Err("终端尚未就绪");
        }
        let data = data.into();
        if data.is_empty() {
            return Ok(());
        }
        self.shared.submit(data)?;
        drop(state);
        let _ = self.shared.grid.try_send(Grid::Edit(Edit::Bottom));
        Ok(())
    }
    pub fn needs_resize(&self, size: Size) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.phase == Phase::Ready && state.requested_size != size
    }
    pub fn resize(&self, size: Size) -> bool {
        let mut state = self.shared.state.lock().unwrap();
        if state.phase != Phase::Ready {
            return false;
        }
        if state.requested_size == size {
            return true;
        }
        if self
            .shared
            .controls
            .try_send(Slot::Immediate(Control::Resize(size)))
            .is_err()
        {
            return false;
        }
        state.requested_size = size;
        true
    }
    pub fn decide(&self, nonce: Uuid, accept: bool) -> bool {
        let state = self.shared.state.lock().unwrap();
        matches!(&state.phase, Phase::Verify(c) if c.nonce==nonce)
            && self
                .shared
                .controls
                .try_send(Slot::Immediate(Control::Decide(nonce, accept)))
                .is_ok()
    }
    pub fn edit(&self, edit: Edit) -> bool {
        if self.shared.grid.try_send(Grid::Edit(edit)).is_err() {
            self.shared.warning("输出繁忙，请稍后重试");
            false
        } else {
            true
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

impl Shared {
    pub(crate) fn activity_epoch(&self, protocol: ActivityProtocol) -> u64 {
        self.activity[protocol as usize].load(Ordering::Acquire)
    }
    pub fn notify(&self) {
        let _ = self.dirty.try_send(());
    }
    pub fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }
    pub fn change(&self, f: impl FnOnce(&mut Status)) {
        let mut state = self.state.lock().unwrap();
        if !self.active() {
            return;
        }
        f(&mut state);
        drop(state);
        self.notify();
    }
    pub fn phase(&self, phase: Phase) {
        self.change(|s| {
            if !s.phase.ended() {
                s.phase = phase
            }
        })
    }
    pub fn warning(&self, msg: impl Into<String>) {
        self.change(|s| s.warning = Some(msg.into()))
    }
    pub fn fail(&self, msg: impl Into<String>) {
        self.phase(Phase::Failed(msg.into()));
        self.cancel.close();
    }
    pub fn stop(&self) {
        if self.active.swap(false, Ordering::AcqRel) {
            self.cancel.close();
            self.controls.close();
            self.grid.close();
            self.alerts.close();
            self.dirty.close();
            let mut state = self.state.lock().unwrap();
            state.phase = Phase::Closed;
            state.session_id = None;
        }
    }

    fn submit(&self, data: Vec<u8>) -> Result<(), &'static str> {
        self.controls
            .try_send(Slot::Immediate(self.input(data)?))
            .map_err(|_| "输入队列已满或会话已关闭")
    }
    fn input(&self, data: Vec<u8>) -> Result<Control, &'static str> {
        if data.len() > INPUT_BUDGET {
            return Err("一次最多输入 4 MiB");
        }
        let permit = self
            .budget
            .clone()
            .try_acquire_many_owned(data.len() as u32)
            .map_err(|_| "输入积压，请稍后重试")?;
        Ok(Control::Input(data, permit))
    }

    fn parse(&self, receiver: Receiver<Grid>, mut colors: tokio::sync::watch::Receiver<Palette>) {
        let mut previous = 0;
        let mut activity = [0; ActivityProtocol::ALL.len()];
        while let Ok(packet) = receiver.recv_blocking() {
            if !self.active() {
                break;
            }
            let epoch = self.notifications.load(Ordering::Acquire);
            if previous != epoch {
                self.screen.lock().unwrap().discard_pending_attention();
                previous = epoch;
            }
            for protocol in ActivityProtocol::ALL {
                let next = self.activity_epoch(protocol);
                let previous = &mut activity[protocol as usize];
                if *previous != next {
                    let mut screen = self.screen.lock().unwrap();
                    screen.reset_activity(protocol, next & 1 == 0);
                    let running = screen.task_running();
                    drop(screen);
                    self.change(|s| s.task_running = running);
                    *previous = next;
                }
            }
            let palette_changed = colors.has_changed().unwrap_or(false);
            if palette_changed {
                let palette = *colors.borrow_and_update();
                let effect = self.screen.lock().unwrap().set_palette(palette);
                if let Some(effect) = effect {
                    self.effect(effect, epoch);
                }
            }
            match packet {
                Grid::Preferences => {}
                Grid::Remote(packet, done) => {
                    self.remote_packet(packet, epoch);
                    let _ = done.send(());
                }
                Grid::Data(bytes) => self.live_bytes(&bytes, epoch),
                Grid::Resize { size, conpty, done } => {
                    let mut screen = self.screen.lock().unwrap();
                    if conpty {
                        screen.resize_conpty(size);
                    } else {
                        screen.resize(size);
                    }
                    drop(screen);
                    let _ = done.send(());
                }
                Grid::Edit(edit) => {
                    if !self.edit(edit) && !palette_changed {
                        continue;
                    }
                }
            }
            self.notify();
        }
    }

    pub(crate) fn live_bytes(&self, bytes: &[u8], epoch: u64) {
        let mut screen = self.screen.lock().unwrap();
        let previous = screen.task_running();
        let effects = screen.write(bytes);
        let activity = screen.task_running();
        drop(screen);
        if activity != previous {
            self.change(|s| s.task_running = activity);
        }
        let mut replies = String::new();
        for effect in effects {
            match effect {
                Effect::Reply(reply) => replies.push_str(&reply),
                other => self.effect(other, epoch),
            }
        }
        if !replies.is_empty() {
            self.effect(Effect::Reply(replies), epoch);
        }
    }

    fn effect(&self, effect: Effect, epoch: u64) {
        let alert = match effect {
            Effect::Cwd(path) => {
                self.change(|s| s.cwd = Some(path));
                return;
            }
            Effect::Reply(value) => {
                if self.submit(value.into_bytes()).is_err() {
                    self.fail("无法传递终端协议应答，连接已停止")
                }
                return;
            }
            Effect::Attention(_) if epoch & 1 != 0 => return,
            Effect::Attention(text) => Alert::Attention(text),
            Effect::Clipboard(text) => Alert::Clipboard(text),
        };
        if self.alerts.try_send((epoch, alert)).is_err() {
            self.warning("过多终端通知或剪贴板请求，已忽略后续请求")
        }
    }

    fn edit(&self, edit: Edit) -> bool {
        let mut screen = self.screen.lock().unwrap();
        match edit {
            Edit::Scroll(lines) => screen.scroll(lines),
            Edit::ScrollTo(offset) => {
                // Apply the whole seek under the same lock. Consecutive pointer
                // events can arrive before the UI has seen the previous frame.
                let moved = screen.live();
                if offset == 0 {
                    return moved;
                }
                screen.scroll(i32::try_from(offset).unwrap_or(i32::MAX));
            }
            Edit::Bottom => return screen.live(),
            Edit::Select(pos, kind) => screen.select(pos, kind),
            Edit::Extend(pos) => screen.extend(pos),
            Edit::Deselect => screen.deselect(),
            Edit::SelectAll => screen.select_all(),
            Edit::Clear => screen.clear(),
            Edit::Search(query, index) => {
                let result = screen.search(&query, index);
                self.change(|state| state.search = result);
            }
        }
        true
    }
}

#[test]
fn activity_is_independent_of_notifications_and_ends_with_the_session() {
    let (session, driver) = Session::create(Role::Desktop, Size::new(80, 24)).unwrap();
    driver.shared.phase(Phase::Ready);
    session.set_notifications(false);
    driver.shared.live_bytes(b"\x1b]7501;state=working\x07", 1);
    assert!(session.task_running());
    driver.shared.live_bytes(b"\x1b]7501;state=blocked\x07", 1);
    assert!(!session.task_running());
    driver.shared.live_bytes(b"\x1b]7501;state=working\x07", 1);
    assert!(session.task_running());
    assert!(session.alerts().next().is_none());
    driver.shared.phase(Phase::Closed);
    assert!(!session.task_running());
}

#[test]
fn scrollbar_seeks_are_absolute_and_clamped_to_history() {
    let (session, _driver) = Session::create(Role::Desktop, Size::new(80, 24)).unwrap();
    let shared = &session.shared;
    shared.live_bytes(&b"line\r\n".repeat(100), 0);
    let history = session.try_frame().unwrap().history;
    assert!(history > 30);
    for (target, expected) in [(30, 30), (10, 10), (10, 10), (usize::MAX, history), (0, 0)] {
        shared.edit(Edit::ScrollTo(target));
        assert_eq!(session.try_frame().unwrap().offset, expected);
    }
    assert!(!shared.edit(Edit::ScrollTo(0)));
}

#[cfg(test)]
mod notification_tests;
#[cfg(test)]
mod throughput;

#[test]
fn floating_view_does_not_own_the_transport() {
    let (session, driver) = Session::create(Role::Desktop, Size::new(80, 24)).unwrap();
    driver.shared.phase(Phase::Ready);
    let view = session.view.clone();
    assert_eq!(session.generation, view.generation);
    assert!(view.resize(Size::new(45, 18)));
    assert!(!session.needs_resize(Size::new(45, 18)));
    drop(view);
    assert!(session.write("still running").is_ok());
    let stale = session.view.clone();
    drop(session);
    assert_eq!(stale.status().phase, Phase::Closed);
    assert!(stale.write("stale").is_err());
    assert!(!stale.resize(Size::new(80, 24)));
}
