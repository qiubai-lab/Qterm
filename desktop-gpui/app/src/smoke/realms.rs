use super::Workbench;
use gpui::{AsyncApp, Context, WeakEntity};
use qterm_client::{Access, Client};
use qterm_runtime::Phase;
use std::time::Duration;
use zeroize::Zeroizing;

const FILES: &str = "same-files";

fn ready(v: &Workbench, origin: &str) -> Option<String> {
    if v.env.title() != origin || v.env.locked || v.env.active() != FILES {
        return None;
    }
    let state = v.env.tools.get(FILES)?;
    if !state.files.draft.loaded || state.running.is_some() || state.files.draft.token.is_some() {
        return None;
    }
    let status = v.env.panes.get("same-shell")?.session.as_ref()?.status();
    (status.phase == Phase::Ready)
        .then_some(status.session_id)
        .flatten()
}

fn edited(v: &Workbench, expected: &str) -> bool {
    v.env.tools.get(FILES).is_some_and(|state| {
        let files = &state.files;
        files.dirty()
            && !files.unsent()
            && files.draft.error.is_none()
            && files
                .editor
                .as_ref()
                .is_some_and(|e| e.buffer.text == expected)
    })
}

fn prepare(v: &mut Workbench, marker: &str, cx: &mut Context<Workbench>) -> bool {
    if let Some(editor) = v.editor_mut() {
        if editor.buffer.text == marker {
            v.edit_text("draft-", cx);
        }
        return edited(v, &format!("draft-{marker}"));
    }
    let entry = v
        .env
        .tools
        .get(FILES)
        .and_then(|state| state.files.listing.as_ref())
        .and_then(|d| d.entries.iter().find(|e| e.name == "sample.txt"))
        .cloned();
    if let Some(entry) = entry {
        v.open_entry(FILES, entry, cx);
    }
    false
}

pub async fn run(this: WeakEntity<Workbench>, cx: &mut AsyncApp) {
    let mut input = Zeroizing::new(String::new());
    let _ = std::io::stdin().read_line(&mut input);
    let parts = input.split_whitespace().collect::<Vec<_>>();
    let [addr_a, pass_a, addr_b, pass_b] = parts.as_slice() else {
        cx.update(|cx| cx.quit());
        return;
    };
    if ![addr_a, addr_b]
        .iter()
        .all(|address| address.starts_with("http://127.0.0.1:"))
    {
        cx.update(|cx| cx.quit());
        return;
    }
    let a = Client::new(addr_a, false).unwrap();
    let b = Client::new(addr_b, false).unwrap();
    let again = Client::new(addr_a, false).unwrap();
    let mut step = 0;
    let mut local = None;
    let mut first = None;
    let mut second = None;
    let mut retained = None;
    for _ in 0..540 {
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
        let result = this.update(cx, |v, cx| {
            let machine = v
                .terminal()
                .filter(|s| s.status().phase == Phase::Ready)
                .map(|s| (v.env.id, s.generation));
            match step {
                0 if machine.is_some() => {
                    local = machine;
                    v.admission(a.clone(), Some(Zeroizing::new(pass_a.to_string())), cx);
                }
                1 if ready(v, &a.origin()).is_some() && prepare(v, "alpha", cx) => {
                    first = Some(v.env.id);
                    retained = ready(v, &a.origin());
                    v.admission(b.clone(), Some(Zeroizing::new(pass_b.to_string())), cx);
                }
                2 if ready(v, &b.origin()).is_some() && prepare(v, "bravo", cx) => {
                    second = Some(v.env.id);
                    assert_ne!(first, second);
                    assert_ne!(retained, ready(v, &b.origin()));
                    v.switch(first.unwrap(), cx);
                }
                3 if ready(v, &a.origin()) == retained && edited(v, "draft-alpha") => {
                    v.leave_server(true, cx);
                }
                4 if machine == local && a.access() == Access::Closed => {
                    v.admission(again.clone(), Some(Zeroizing::new(pass_a.to_string())), cx);
                }
                5 if ready(v, &again.origin()) == retained && edited(v, "draft-alpha") => {
                    assert_ne!(first, Some(v.env.id));
                    v.leave_server(true, cx);
                }
                6 if machine == local && again.access() == Access::Closed => {
                    v.switch(second.unwrap(), cx);
                }
                7 if ready(v, &b.origin()).is_some() && edited(v, "draft-bravo") => {
                    v.leave_server(true, cx);
                }
                8 if machine == local && b.access() == Access::Closed => {
                    std::fs::write(v.host.root.join("smoke.ok"), "realms").unwrap();
                }
                _ => return,
            }
            step += 1;
        });
        if result.is_err() || step == 9 {
            break;
        }
    }
    eprintln!(
        "GPUI two-server workflow {step}/9 · {:?} {:?} {:?}",
        a.access(),
        b.access(),
        again.access()
    );
    let _ = this.update(cx, |v, cx| {
        v.env.panes.clear();
        cx.quit()
    });
}
