//! Workspace activity. Retain only running signals, never command text or percentages.
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityProtocol {
    Osc7501,
    Osc133,
    Osc9_4,
}

impl ActivityProtocol {
    pub const ALL: [Self; 3] = [Self::Osc7501, Self::Osc133, Self::Osc9_4];

    pub(super) fn parse(body: &str) -> Option<(Self, &str)> {
        let (code, data) = body.split_once(';')?;
        match code {
            "7501" => Some((Self::Osc7501, data)),
            "133" => Some((Self::Osc133, data)),
            "9" => Some((Self::Osc9_4, data.strip_prefix("4;")?)),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Activity {
    command: bool,
    progress: bool,
    working: Vec<String>,
}

impl Activity {
    pub fn running(&self) -> bool {
        self.command || self.progress || !self.working.is_empty()
    }

    pub fn clear(&mut self, protocol: ActivityProtocol) {
        match protocol {
            ActivityProtocol::Osc133 => self.command = false,
            ActivityProtocol::Osc9_4 => self.progress = false,
            ActivityProtocol::Osc7501 => self.working.clear(),
        }
    }

    pub fn report(&mut self, protocol: ActivityProtocol, report: &str) {
        match protocol {
            ActivityProtocol::Osc133 => self.shell_marker(report),
            ActivityProtocol::Osc9_4 => self.progress_report(report),
            ActivityProtocol::Osc7501 => self.program_report(report),
        }
    }

    fn shell_marker(&mut self, report: &str) {
        let mut fields = report.split(';');
        let marker = fields.next().unwrap_or_default();
        let running = match marker {
            "C" => true,
            "A" | "B" => false,
            "D" => {
                let status = fields.next().unwrap_or_default();
                if !status.is_empty() && !status.contains('=') && status.parse::<i32>().is_err() {
                    return;
                }
                false
            }
            _ => return,
        };
        // A new shell boundary retires unfinished reports from the previous command.
        self.command = running;
        self.progress = false;
        self.working.clear();
    }

    fn progress_report(&mut self, report: &str) {
        let (state, value) = report.split_once(';').unwrap_or((report, ""));
        if !value.is_empty()
            && !(state == "3" && value == ";")
            && (value.len() > 3
                || !value.bytes().all(|b| b.is_ascii_digit())
                || !matches!(value.parse::<u8>(), Ok(0..=100)))
        {
            return;
        }
        // A program may stay open between tasks. Clearing progress must not
        // reveal a stale outer shell command. 100% alone is not a clear.
        self.progress = match state {
            "1" if !value.is_empty() => true,
            "3" => true,
            "0" | "2" | "4" => false,
            _ => return,
        };
        self.command = false;
    }

    fn program_report(&mut self, report: &str) {
        let Some((state, id)) = program_status(report) else {
            return;
        };
        self.command = false;
        self.progress = false;
        if state == "clear" && id.is_empty() {
            self.working.clear();
            return;
        }
        self.working.retain(|key| {
            key != id
                && !(state == "clear" && key.strip_prefix(id).is_some_and(|s| s.starts_with('/')))
        });
        if state == "working" {
            // Bound memory even when a program never retires old IDs.
            if self.working.len() == 256 {
                self.working.remove(0);
            }
            self.working.push(id.to_owned());
        }
    }

    pub fn snapshot(&self, out: &mut String) {
        if self.command {
            out.push_str("\x1b]133;C\x1b\\");
        }
        for id in &self.working {
            out.push_str("\x1b]7501;state=working");
            if !id.is_empty() {
                out.push_str(":id=");
                out.push_str(id);
            }
            out.push_str("\x1b\\");
        }
        if self.progress {
            out.push_str("\x1b]9;4;3\x1b\\");
        }
    }
}

// https://www.superlogical.com/rex/docs/build/program-status
fn program_status(report: &str) -> Option<(&str, &str)> {
    let mut state = "";
    let mut id = "";
    for pair in report.split(':') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "state" => state = value,
            "id" => {
                // An invalid id must never address the root by accident.
                if value.len() > 128
                    || value.split('/').count() > 8
                    || !value.split('/').all(valid_segment)
                {
                    return None;
                }
                id = value;
            }
            "msg" if !valid_text(value, 2048) => return None,
            "title" if !valid_text(value, 192) => return None,
            "app" if value.len() > 32 => return None,
            _ if key.len() > 16 => return None,
            _ => {}
        }
    }
    match state {
        "working" | "idle" | "done" | "blocked" | "error" | "clear" => Some((state, id)),
        _ => None,
    }
}

fn valid_segment(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-'))
}

fn valid_text(value: &str, max: usize) -> bool {
    if value.len() > max.div_ceil(3) * 4 {
        return false;
    }
    let engine = if value.ends_with('=') {
        STANDARD
    } else {
        STANDARD_NO_PAD
    };
    engine.decode(value).is_ok_and(|bytes| {
        bytes.len() <= max
            && std::str::from_utf8(&bytes).is_ok_and(|s| !s.chars().any(char::is_control))
    })
}
