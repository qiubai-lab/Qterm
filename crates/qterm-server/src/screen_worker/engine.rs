//! Private stdio worker. The API server keeps the PTYs and the recovery log.
use super::process::MAX_REPLY;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use qterm_protocol::remote::TerminalPalette;
use qterm_terminal::{Effect, Role, Screen, Size};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Read, Write},
};

const MAX_REQUEST: usize = 2 * MAX_REPLY;
const MAX_SCREENS: usize = 32;

fn size(request: &Value) -> Option<Size> {
    let columns = request["columns"].as_u64()?;
    let rows = request["rows"].as_u64()?;
    if !(2..=500).contains(&columns) || !(1..=300).contains(&rows) {
        return None;
    }
    Some(Size::new(columns as usize, rows as usize))
}

#[derive(Default)]
struct Engine(HashMap<String, Screen>);

impl Engine {
    fn call(&mut self, request: &Value) -> Option<Value> {
        let id = request["id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 128)?;
        let op = request["op"].as_str()?;
        match op {
            "destroy" => {
                self.0.remove(id);
            }
            "create" | "restore" => {
                if !self.0.contains_key(id) && self.0.len() >= MAX_SCREENS {
                    return None;
                }
                let state = if op == "restore" {
                    &request["snapshot"]
                } else {
                    request
                };
                let palette =
                    serde_json::from_value::<Option<TerminalPalette>>(state["palette"].clone())
                        .ok()?;
                let mut screen = Screen::with_palette(
                    Role::Server,
                    size(state)?,
                    palette.map(Into::into).unwrap_or_default(),
                );
                if op == "restore" {
                    let pending = STANDARD
                        .decode(state["pending"].as_str().unwrap_or_default())
                        .ok()?;
                    screen.restore(
                        state["data"].as_str()?.as_bytes(),
                        &pending,
                        state["cwd"].as_str().map(str::to_owned),
                    );
                }
                self.0.insert(id.to_owned(), screen);
            }
            "palette" => {
                let colors: TerminalPalette =
                    serde_json::from_value(request["palette"].clone()).ok()?;
                let screen = self.0.get_mut(id)?;
                let mut replies = Vec::new();
                if let Some(Effect::Reply(report)) = screen.set_palette(colors.into()) {
                    replies.push(report);
                }
                return Some(json!({"ok":true,"responses":replies}));
            }
            "write" => {
                let screen = self.0.get_mut(id)?;
                let bytes = STANDARD.decode(request["data"].as_str()?).ok()?;
                let replies: Vec<String> = screen
                    .write(&bytes)
                    .into_iter()
                    .filter_map(|effect| {
                        if let Effect::Reply(reply) = effect {
                            Some(reply)
                        } else {
                            None
                        }
                    })
                    .collect();
                return Some(json!({"ok":true,"cwd":screen.cwd(),"responses":replies}));
            }
            "resize" => self.0.get_mut(id)?.resize(size(request)?),
            "snapshot" => {
                let screen = self.0.get_mut(id)?;
                let size = screen.size();
                let data = screen.snapshot()?;
                return Some(json!({"ok":true,"columns":size.columns,"rows":size.rows,
                    "palette":screen.palette().rgb(),"cwd":screen.cwd(),"data":data,"pending":STANDARD.encode(screen.pending())}));
            }
            _ => return None,
        }
        Some(json!({"ok":true}))
    }
}

pub fn run() -> io::Result<()> {
    let mut engine = Engine::default();
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    writeln!(output, "\nQTERM-SCREEN-1")?;
    output.flush()?;
    let mut line = Vec::new();
    loop {
        #[cfg(test)]
        if std::env::var("QTERM_SCREEN_TEST").as_deref() == Ok("hang") {
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        line.clear();
        input
            .by_ref()
            .take(MAX_REQUEST as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if line.is_empty() {
            return Ok(());
        }
        if line.len() > MAX_REQUEST || line.last() != Some(&b'\n') {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let request: Value = serde_json::from_slice(&line)?;
        #[cfg(test)]
        if std::env::var("QTERM_SCREEN_TEST").as_deref() == Ok("reject")
            && request["op"] == "write"
            && request["id"] == "bad"
        {
            writeln!(output, "{{\"ok\":false}}")?;
            output.flush()?;
            continue;
        }
        let result = engine.call(&request).unwrap_or_else(|| json!({"ok":false}));
        #[cfg(test)]
        if request["op"] == "write"
            && let Ok(flag) = std::env::var("QTERM_SCREEN_TEST")
            && let Some(path) = flag.strip_prefix("once:")
            && std::fs::File::create_new(path).is_ok()
        {
            std::process::exit(23);
        }
        let response = serde_json::to_vec(&result)?;
        if response.len() >= MAX_REPLY {
            writeln!(output, "{{\"ok\":false}}")?;
        } else {
            output.write_all(&response)?;
            output.write_all(b"\n")?;
        }
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_and_repeated_cleanup_are_local_to_the_screen() {
        let mut engine = Engine::default();
        let mut create = json!({"op":"create","id":"s","columns":501,"rows":24});
        assert!(engine.call(&create).is_none());
        create["columns"] = json!(80);
        assert!(engine.call(&create).is_some());
        assert!(
            engine
                .call(&json!({"op":"resize","id":"s","columns":30,"rows":0}))
                .is_none()
        );
        assert_eq!(
            engine.call(&json!({"op":"snapshot","id":"s"})).unwrap()["columns"],
            80
        );
        for _ in 0..2 {
            assert!(engine.call(&json!({"op":"destroy","id":"s"})).is_some());
        }
        assert!(engine.0.is_empty());
    }
}
