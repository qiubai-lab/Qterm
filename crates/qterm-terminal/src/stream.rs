//! Frame control strings before feeding VTE. Incomplete UTF-8/escape sequences
//! travel with the grid on reconnect. Oversize strings drain to their terminator.
const MAX_STRING: usize = 4 * (1024usize * 1024).div_ceil(3) + 16;
const MAX_CSI: usize = 4096;

#[derive(Default, Clone, Copy, PartialEq)]
enum State {
    #[default]
    Text,
    Utf8(u8),
    Escape,
    Intermediate,
    Csi,
    String(u8),
}

#[derive(Default)]
pub(crate) struct Stream {
    state: State,
    pending: Vec<u8>,
    previous: u8,
    discarded: bool,
}

impl Stream {
    pub fn pending(&self) -> &[u8] {
        if self.discarded {
            // Continue draining an oversized string on the next consumer. A DCS
            // sentinel contains no payload and cannot invoke an OSC operation.
            return match self.state {
                State::String(b']') if self.previous == 27 => b"\x1b]0;\x1b",
                State::String(b']') => b"\x1b]0;",
                State::String(_) if self.previous == 27 => b"\x1bP\x1b",
                State::String(_) => b"\x1bP",
                _ => b"\x1b[",
            };
        }
        &self.pending
    }

    pub fn feed(&mut self, mut data: &[u8], mut emit: impl FnMut(&[u8])) {
        while !data.is_empty() {
            if self.state == State::Text {
                // Most PTY output is printable ASCII mixed with CR and LF.
                let len = data
                    .iter()
                    .position(|b| *b == 27 || *b >= 128)
                    .unwrap_or(data.len());
                if len > 0 {
                    emit(&data[..len]);
                    data = &data[len..];
                    continue;
                }
            }
            let b = data[0];
            if matches!(self.state, State::Utf8(_)) && (b & 0xc0) != 0x80 {
                emit("�".as_bytes());
                self.reset();
                continue;
            }
            data = &data[1..];
            if b == 27 && !matches!(self.state, State::String(_)) {
                self.reset();
            }
            if !self.discarded {
                let limit = if matches!(self.state, State::String(_)) {
                    MAX_STRING
                } else {
                    MAX_CSI
                };
                if self.pending.len() >= limit {
                    self.discarded = true;
                    self.pending.clear();
                } else {
                    self.pending.push(b);
                }
            }
            self.state = match self.state {
                State::Text => match b {
                    27 => State::Escape,
                    0xc2..=0xdf => State::Utf8(1),
                    0xe0..=0xef => State::Utf8(2),
                    0xf0..=0xf4 => State::Utf8(3),
                    _ => State::Text,
                },
                State::Utf8(1) => match &self.pending[..] {
                    [0xc2, 0x9b] => {
                        self.pending = b"\x1b[".to_vec();
                        State::Csi
                    }
                    [0xc2, x @ (0x90 | 0x98 | 0x9d..=0x9f)] => {
                        let kind = x - 0x40;
                        self.pending = vec![27, kind];
                        State::String(kind)
                    }
                    _ => State::Text,
                },
                State::Utf8(left) => State::Utf8(left - 1),
                State::Escape => match b {
                    b'[' => State::Csi,
                    b']' | b'P' | b'_' | b'^' | b'X' => State::String(b),
                    0x20..=0x2f => State::Intermediate,
                    _ => State::Text,
                },
                State::Intermediate if (0x20..=0x2f).contains(&b) => State::Intermediate,
                State::Intermediate => State::Text,
                State::Csi if !(0x40..=0x7e).contains(&b) && !matches!(b, 24 | 26) => State::Csi,
                State::Csi => State::Text,
                State::String(kind) => {
                    if (b == 7 && kind == b']')
                        || matches!(b, 24 | 26)
                        || (self.previous == 27 && b == b'\\')
                        || (self.previous == 0xc2 && b == 0x9c)
                    {
                        State::Text
                    } else {
                        State::String(kind)
                    }
                }
            };
            self.previous = b;
            if self.state == State::Text {
                if !self.discarded && !matches!(b, 24 | 26) {
                    emit(&self.pending);
                }
                self.reset();
            }
        }
    }

    fn reset(&mut self) {
        self.pending.clear();
        if self.pending.capacity() > 16384 {
            self.pending = Vec::new();
        }
        self.state = State::Text;
        self.discarded = false;
        self.previous = 0;
    }
}
