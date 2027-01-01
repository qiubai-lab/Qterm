//! Window-independent terminal state. One owner advances the parser and
//! publishes visible cells. The server owns replies for remote sessions.
mod activity;
mod conpty;
mod links;
mod palette;
mod protocol;
mod snapshot;
mod stream;
mod viewport;

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    grid::{Dimensions, Scroll},
    term::{Config, Osc52, TermMode},
    vte::ansi::Processor,
};
use std::sync::{Arc, Mutex, OnceLock};
use stream::Stream;

pub use activity::ActivityProtocol;
pub use links::{Link, LinkSource};
pub use palette::{Colors, Palette};
pub use protocol::http_link;
pub use viewport::{Cell, Color, Cursor, Frame, Modes, MouseMode, Position, SelectionKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A local PTY or a direct SSH channel. Terminal queries go to this session.
    Desktop,
    /// The authoritative screen, including while a viewer is disconnected.
    Server,
    /// A presentation replica. Never issue terminal protocol replies.
    Viewer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Reply(String),
    Cwd(String),
    Clipboard(String),
    Attention(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: usize,
    pub rows: usize,
}

impl Size {
    pub fn new(columns: usize, rows: usize) -> Self {
        Self {
            columns: columns.clamp(2, 1000),
            rows: rows.clamp(1, 500),
        }
    }
}
impl Dimensions for Size {
    fn columns(&self) -> usize {
        self.columns
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn total_lines(&self) -> usize {
        self.rows
    }
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Event>>>);
impl EventListener for Events {
    fn send_event(&self, event: Event) {
        if matches!(
            event,
            Event::PtyWrite(_)
                | Event::ColorRequest(..)
                | Event::TextAreaSizeRequest(_)
                | Event::Bell
        ) {
            self.0.lock().unwrap().push(event);
        }
    }
}

pub struct Screen {
    term: Term<Events>,
    parser: Processor,
    stream: Stream,
    events: Events,
    role: Role,
    palette: Palette,
    colors: OnceLock<Arc<Colors>>,
    scheme_updates: bool,
    size: Size,
    region: Option<(usize, usize)>,
    mouse_pixels: bool,
    cwd: Option<String>,
    activity: activity::Activity,
    activity_disabled: [bool; ActivityProtocol::ALL.len()],
    ignore_activity_prefix: [bool; ActivityProtocol::ALL.len()],
    replay_prefix: bool,
    muted_prefix: bool,
    selection_anchor: Option<(
        alacritty_terminal::index::Point,
        alacritty_terminal::selection::SelectionType,
    )>,
}

impl Screen {
    pub fn new(role: Role, size: Size) -> Self {
        Self::with_palette(role, size, Palette::default())
    }

    pub fn with_palette(role: Role, size: Size, palette: Palette) -> Self {
        let size = Size::new(size.columns, size.rows);
        let events = Events::default();
        let config = Config {
            scrolling_history: history_limit(role, size),
            // Limit, validate and allow writes only through our OSC policy.
            osc52: Osc52::Disabled,
            ..Config::default()
        };
        Self {
            term: Term::new(config, &size, events.clone()),
            events,
            size,
            role,
            palette,
            colors: OnceLock::new(),
            scheme_updates: false,
            parser: Processor::default(),
            stream: Stream::default(),
            region: None,
            mouse_pixels: false,
            cwd: None,
            activity: Default::default(),
            activity_disabled: Default::default(),
            ignore_activity_prefix: Default::default(),
            replay_prefix: false,
            muted_prefix: false,
            selection_anchor: None,
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }
    pub fn task_running(&self) -> bool {
        self.activity.running()
    }
    /// Discard old tasks, including a report split across a preference change.
    pub fn reset_activity(&mut self, protocol: ActivityProtocol, enabled: bool) {
        self.activity.clear(protocol);
        self.activity_disabled[protocol as usize] = !enabled;
        self.ignore_activity_prefix[protocol as usize] = !self.stream.pending().is_empty();
    }
    pub fn pending(&self) -> &[u8] {
        self.stream.pending()
    }

    pub fn resize(&mut self, size: Size) {
        let size = Size::new(size.columns, size.rows);
        if self.size == size {
            return;
        }
        self.term.resize(size);
        if self.role != Role::Desktop && !self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.term
                .grid_mut()
                .update_history(history_limit(self.role, size));
        }
        self.size = size;
        self.region = None;
    }

    pub fn reset(&mut self) {
        let disabled = self.activity_disabled;
        *self = Self::with_palette(self.role, self.size, self.palette);
        self.activity_disabled = disabled;
    }

    pub fn clear(&mut self) {
        self.term.grid_mut().clear_history();
        self.term.selection = None;
        self.selection_anchor = None;
    }

    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }
    /// Return whether a scrolled viewport had to move. A key sent at the
    /// live edge doesn't itself change the picture before the PTY echoes it.
    pub fn live(&mut self) -> bool {
        if self.term.grid().display_offset() == 0 {
            return false;
        }
        self.term.scroll_display(Scroll::Bottom);
        true
    }

    pub fn write(&mut self, bytes: &[u8]) -> Vec<Effect> {
        self.advance(bytes, false)
    }

    /// Snapshot bytes restore state without reissuing queries or OS actions.
    pub fn replay(&mut self, bytes: &[u8]) {
        self.advance(bytes, true);
    }

    pub fn restore(&mut self, snapshot: &[u8], pending: &[u8], cwd: Option<String>) {
        self.reset();
        self.replay(snapshot);
        self.replay(pending);
        self.cwd = cwd;
    }

    /// Ignore a notification split across a change of preferences without
    /// discarding unrelated OSC 7, clipboard or query fragments.
    pub fn discard_pending_attention(&mut self) {
        self.muted_prefix = !self.stream.pending().is_empty();
    }

    fn advance(&mut self, bytes: &[u8], replay: bool) -> Vec<Effect> {
        let mut effects = Vec::new();
        let mut stream = std::mem::take(&mut self.stream);
        stream.feed(bytes, |chunk| {
            let suppress = replay || (self.replay_prefix && self.role != Role::Server);
            self.replay_prefix = false;
            self.sequence(chunk, &mut effects, suppress);
            self.ignore_activity_prefix.fill(false);
            // Only the first complete sequence can have begun before the change.
            if std::mem::take(&mut self.muted_prefix) {
                effects.retain(|effect| !matches!(effect, Effect::Attention(_)));
            }
        });
        if replay && !stream.pending().is_empty() {
            self.replay_prefix = true;
        }
        self.stream = stream;
        effects
    }

    fn sequence(&mut self, bytes: &[u8], effects: &mut Vec<Effect>, replay: bool) {
        if let Some(data) = bytes.strip_prefix(b"\x1b]") {
            let Some((body, end)) = protocol::osc_body(data) else {
                return;
            };
            if let Some((protocol, report)) = ActivityProtocol::parse(body) {
                if self.activity_disabled[protocol as usize]
                    || self.ignore_activity_prefix[protocol as usize]
                {
                    return;
                }
                if protocol == ActivityProtocol::Osc7501 && report == "?" {
                    if !replay && self.role != Role::Viewer {
                        effects.push(Effect::Reply("\x1b]7501;?\x1b\\".into()));
                    }
                } else if bytes.len() <= 4096 {
                    self.activity.report(protocol, report);
                }
                return;
            }
            if let Some(effect) = protocol::osc_effect(body) {
                if let Effect::Cwd(path) = &effect {
                    self.cwd = Some(path.clone());
                }
                if !replay && self.role != Role::Server {
                    effects.push(effect);
                }
                return;
            }
            // Ignore titles, invalid/unsupported clipboard requests and other
            // control strings. Only palette and hyperlink state is sent to VTE.
            if bytes.len() > 16384 {
                return;
            }
            if !body.starts_with("8;") {
                self.color_sequence(body, end, effects, replay);
                return;
            }
        }
        if matches!(bytes, [27, b'P' | b'^' | b'_' | b'X', ..]) {
            return;
        }
        let mut data = bytes;
        match bytes {
            b"\x1b[?2031h" | b"\x1b[?2031l" => {
                self.scheme_updates = bytes.ends_with(b"h");
                return;
            }
            b"\x1b[?996n" | b"\x1b[?2031$p" => {
                if !replay && self.role != Role::Viewer {
                    effects.push(if bytes.ends_with(b"n") {
                        self.scheme_report()
                    } else {
                        let state = if self.scheme_updates { 1 } else { 2 };
                        Effect::Reply(format!("\x1b[?2031;{state}$y"))
                    });
                }
                return;
            }
            b"\x1bc" => {
                self.activity = Default::default();
                self.reset_colors();
                self.mouse_pixels = false;
                self.region = None;
            }
            b"\x1b[?1016h" => self.mouse_pixels = true,
            b"\x1b[?1016l" => self.mouse_pixels = false,
            b"\x1b[?47h" | b"\x1b[?1047h" => data = b"\x1b[?1049h",
            b"\x1b[?47l" | b"\x1b[?1047l" => data = b"\x1b[?1049l",
            // GPUI coalesces damage when presenting. Never leave bytes buffered
            // across a checkpoint waiting for a synchronized-update terminator.
            b"\x1b[?2026h" | b"\x1b[?2026l" => return,
            [27, b'[', params @ .., b'r'] => {
                if let Ok(raw) = std::str::from_utf8(params) {
                    let (first, last) = raw.split_once(';').unwrap_or((raw, ""));
                    let top = first.parse::<usize>().unwrap_or(1).max(1);
                    let bottom = last.parse().unwrap_or(self.size.rows);
                    if top < bottom && bottom <= self.size.rows {
                        self.region =
                            (top != 1 || bottom != self.size.rows).then_some((top, bottom));
                    }
                }
            }
            _ => {}
        }
        // Interactive programs can wait for input for the life of a shell
        // command. Only the program itself can report work between turns.
        if matches!(data, b"\x1b[?1049h" | b"\x1b[?2004h") {
            self.activity.clear(ActivityProtocol::Osc133);
        }
        self.advance_vte(data, effects, replay);
    }

    fn advance_vte(&mut self, data: &[u8], effects: &mut Vec<Effect>, replay: bool) {
        self.parser.advance(&mut self.term, data);
        if data == b"\x1b[?1049l" && self.role != Role::Desktop {
            self.term
                .grid_mut()
                .update_history(history_limit(self.role, self.size));
        }
        let mut events = self.events.0.lock().unwrap();
        for event in events.drain(..) {
            if replay {
                continue;
            }
            if matches!(event, Event::Bell) && self.role != Role::Server {
                effects.push(Effect::Attention(String::new()));
            }
            if self.role == Role::Viewer {
                continue;
            }
            let reply = match event {
                Event::PtyWrite(s) => s,
                Event::ColorRequest(index, format) => format(self.query_color(index)),
                Event::TextAreaSizeRequest(format) => format(WindowSize {
                    num_cols: self.size.columns as u16,
                    num_lines: self.size.rows as u16,
                    cell_width: 8,
                    cell_height: 16,
                }),
                _ => continue,
            };
            effects.push(Effect::Reply(reply));
        }
    }
}

fn history_limit(role: Role, size: Size) -> usize {
    if role == Role::Desktop {
        8000
    } else {
        2000.min(65536 / size.columns)
    }
}
