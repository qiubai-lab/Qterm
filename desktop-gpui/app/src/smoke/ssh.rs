//! Connect only to the ephemeral loopback service in scripts/native-ssh-fixture.py.
//! The expected key comes over an independent pipe, before opening any socket.
use super::{Workbench, type_text};
use anyhow::{Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, WeakEntity};
use qterm_core::{
    application::profile_service::ProfileInput,
    domain::{
        auth::{AuthRequest, SecretText},
        profile::AuthPreference,
        settings::AppTheme,
    },
};
use qterm_runtime::Phase;
use std::{net::TcpListener, time::Duration};
use zeroize::Zeroizing;

type View = WeakEntity<Workbench>;

fn profile(v: &mut Workbench, name: &str, port: u16) -> Result<String> {
    let p = v.host.profiles.create(ProfileInput {
        name: name.into(),
        host: "127.0.0.1".into(),
        port: port.into(),
        username: "fixture".into(),
        auth_preference: AuthPreference::Manual,
        credential_id: None,
        group_id: None,
        jump_profile_ids: vec![],
    })?;
    let id = p.id().as_str().to_owned();
    v.env.profiles.push(p);
    Ok(id)
}

fn contains(v: &Workbench, text: &str) -> bool {
    v.env
        .pane()
        .and_then(|p| p.frame.as_ref())
        .is_some_and(|f| (0..f.size.rows).any(|y| f.text(y).contains(text)))
}

async fn wait(
    view: &View,
    cx: &mut AsyncApp,
    label: &str,
    check: impl Fn(&Workbench, &Phase) -> bool,
) -> Result<Phase> {
    for _ in 0..250 {
        cx.background_executor()
            .timer(Duration::from_millis(55))
            .await;
        if let Some(phase) = view.update(cx, |v, _| {
            let phase = v.terminal()?.status().phase;
            check(v, &phase).then_some(phase)
        })? {
            eprintln!("SSH probe {label}");
            return Ok(phase);
        }
    }
    let state = view.update(cx, |v, _| v.terminal().map(|s| s.status().phase))?;
    anyhow::bail!("SSH timeout at {label} ({state:?})")
}

async fn mark(view: &View, cx: &mut AsyncApp, name: &str) -> Result<()> {
    view.update(cx, |v, _| std::fs::write(v.host.root.join(name), "ready"))??;
    cx.background_executor()
        .timer(Duration::from_millis(1400))
        .await;
    Ok(())
}

async fn exercise(handle: AnyWindowHandle, view: &View, cx: &mut AsyncApp) -> Result<()> {
    let mut line = Zeroizing::new(String::new());
    std::io::stdin().read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let port = parts.next().unwrap_or("").parse::<u16>()?;
    let fingerprint = parts.next().unwrap_or("");
    let password = parts.next().unwrap_or("");
    ensure!(port > 1024 && !password.is_empty() && fingerprint.starts_with("SHA256:"));
    let auth = || Some(AuthRequest::Password(SecretText::new(password.to_owned())));
    let stalled = TcpListener::bind(("127.0.0.1", 0))?;
    wait(view, cx, "local ready", |_, s| *s == Phase::Ready).await?;
    let (block, original, id) = view.update(cx, |v, cx| -> Result<_> {
        v.env.settings.appearance.theme = match std::env::var("QTERM_SMOKE_THEME").as_deref() {
            Ok("dark") => AppTheme::Dark,
            Ok("light") => AppTheme::Light,
            _ => AppTheme::Cyberpunk,
        };
        let original = v.terminal().unwrap().generation;
        let slow = profile(v, "等待握手", stalled.local_addr()?.port())?;
        let id = profile(v, "测试主机", port)?;
        v.choose_target(Some(slow), auth(), cx);
        Ok((v.env.active().to_owned(), original, id))
    })??;
    wait(view, cx, "connecting", |_, s| {
        matches!(s, Phase::Connecting(_))
    })
    .await?;
    mark(view, cx, "ssh.connecting").await?;
    view.update(cx, |v, cx| {
        v.cancel_connection(cx);
        assert!(v.terminal().is_none());
        v.choose_target(Some(id.clone()), auth(), cx);
    })?;
    drop(stalled);

    let mut rejected = None;
    for accept in [false, true] {
        let Phase::Verify(prompt) =
            wait(view, cx, "host key", |_, s| matches!(s, Phase::Verify(_))).await?
        else {
            unreachable!()
        };
        ensure!(prompt.host.contains(&format!("127.0.0.1:{port}")));
        ensure!(prompt.algorithm == "ssh-ed25519" && prompt.fingerprint == fingerprint);
        type_text(handle, cx, "\r");
        view.update(cx, |v, _| {
            assert_eq!(v.dialogs.last().unwrap().selected, 0);
            if let Some(nonce) = rejected {
                assert!(!v.terminal().unwrap().decide(nonce, true));
            }
        })?;
        if accept {
            mark(view, cx, "ssh.verify").await?;
            handle.update(cx, |_, w, cx| {
                w.dispatch_keystroke(gpui::Keystroke::parse("tab").unwrap(), cx);
            })?;
            view.update(cx, |v, _| assert_eq!(v.dialogs.last().unwrap().selected, 1))?;
        }
        type_text(handle, cx, "\r");
        if !accept {
            rejected = Some(prompt.nonce);
            wait(view, cx, "key rejected", |_, s| s.ended()).await?;
            mark(view, cx, "ssh.rejected").await?;
            view.update(cx, |v, cx| {
                v.restart(cx);
                let prompt = v.dialogs.last_mut().unwrap();
                assert_eq!(prompt.title, "SSH 身份认证");
                let field = prompt.current_field().unwrap();
                assert!(field.value().is_empty());
                field.insert(password);
            })?;
            type_text(handle, cx, "\r");
        }
    }

    wait(view, cx, "authenticated", |v, s| {
        *s == Phase::Ready && contains(v, "fixture-terminal")
    })
    .await?;
    let original_size = view.update(cx, |v, _| v.env.pane().unwrap().grid.unwrap().size())?;
    handle.update(cx, |_, w, _| {
        w.resize(gpui::size(gpui::px(800.), gpui::px(505.)))
    })?;
    wait(view, cx, "remote PTY resized", |v, s| {
        let Some(grid) = v.env.pane().and_then(|p| p.grid) else {
            return false;
        };
        let size = grid.size();
        *s == Phase::Ready
            && size != original_size
            && contains(v, &format!("resized-{}x{}", size.columns, size.rows))
    })
    .await?;
    let connected = view.update(cx, |v, cx| {
        let generation = v.terminal().unwrap().generation;
        v.restart(cx);
        assert!(
            v.dialogs
                .last_mut()
                .unwrap()
                .current_field()
                .unwrap()
                .value()
                .is_empty()
        );
        generation
    })?;
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
    })?;
    view.update(cx, |v, _| {
        assert!(v.dialogs.is_empty());
        assert_eq!(v.terminal().unwrap().generation, connected);
    })?;
    type_text(handle, cx, "hello\r");
    wait(view, cx, "echo", |v, _| contains(v, "received-h")).await?;
    view.update(cx, |v, cx| {
        let remote = v.terminal().unwrap().generation;
        assert_ne!(remote, original);
        v.choose_target(None, None, cx);
        assert_ne!(v.terminal().unwrap().generation, remote);
        assert_eq!(v.env.active(), block);
    })?;
    wait(view, cx, "local restored", |v, s| {
        *s == Phase::Ready && !contains(v, "fixture-terminal")
    })
    .await?;
    type_text(
        handle,
        cx,
        if cfg!(windows) {
            "set QTERM_PROBE=native\recho %QTERM_PROBE%-ready\r"
        } else {
            "printf 'native-%s\\n' ready\r"
        },
    );
    wait(view, cx, "keyboard restored", |v, _| super::found(v)).await?;
    Ok(())
}

pub async fn run(handle: AnyWindowHandle, view: View, cx: &mut AsyncApp) {
    let result = exercise(handle, &view, cx).await;
    let _ = view.update(cx, |v, cx| {
        match result {
            Ok(()) => std::fs::write(v.host.root.join("smoke.ok"), "ready").unwrap(),
            Err(error) => eprintln!("{error}"),
        }
        v.env.panes.clear();
        cx.quit();
    });
}
