//! Loopback fixture. The SSH peer emits only terminal probes, never a real shell.
#[cfg_attr(not(unix), allow(dead_code))]
#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;

use qterm_client::Open;
use qterm_core::{
    application::profile_service::ProfileInput,
    domain::{
        auth::{AuthRequest, SecretText},
        profile::AuthPreference,
    },
};
use qterm_protocol::sessions::SessionAuthDto;
use qterm_runtime::{Desktop, Phase, Session, SessionPurpose, Target};
use qterm_terminal::{Color, Palette, Size};
use russh::{
    Channel, ChannelId,
    keys::{
        PrivateKey,
        ssh_key::private::{Ed25519Keypair, KeypairData},
    },
    server,
};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    runtime::Handle,
    sync::mpsc,
    time::{sleep, timeout},
};

struct Peer(mpsc::UnboundedSender<Vec<u8>>);
impl server::Handler for Peer {
    type Error = russh::Error;
    async fn auth_password(&mut self, _: &str, _: &str) -> Result<server::Auth, Self::Error> {
        Ok(server::Auth::Accept)
    }
    async fn channel_open_session(
        &mut self,
        _: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }
    async fn exec_request(
        &mut self,
        channel: ChannelId,
        _: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)
    }
    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(
            channel,
            b"\x1b[?2031h\x1b]4;2;#111222\x07\x1b]4;1;?;2;?\x07\x1b]11;?\x07".to_vec(),
        )
    }
    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if data == b"probe" {
            session.data(channel, b"\x1b]4;1;?;2;?\x07\x1b]11;?\x07".to_vec())?;
        } else {
            let _ = self.0.send(data.to_vec());
        }
        Ok(())
    }
}

async fn peer() -> (u32, mpsc::UnboundedReceiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::unbounded_channel();
    let config = Arc::new(server::Config {
        keys: vec![
            PrivateKey::new(
                KeypairData::from(Ed25519Keypair::from_seed(&[9; 32])),
                "test",
            )
            .unwrap(),
        ],
        ..Default::default()
    });
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let _ = server::run_stream(config, stream, Peer(tx))
            .await
            .unwrap()
            .await;
    });
    (port.into(), rx)
}

async fn ready(session: &Session) {
    let mut accepted = false;
    loop {
        match session.status().phase {
            Phase::Verify(ch) if !accepted => {
                assert!(session.decide(ch.nonce, true));
                accepted = true;
            }
            Phase::Ready => return,
            Phase::Connecting(_) | Phase::Verify(_) => (),
            phase => panic!("unexpected phase: {phase:?}"),
        }
        sleep(Duration::from_millis(10)).await;
    }
}

fn palette(light: bool) -> Palette {
    let mut p = Palette::default();
    p.ansi[1] = if light { 0xaa3300 } else { 0xcc2244 };
    p.background = if light { 0xffffff } else { 0x101010 };
    p
}

async fn check(
    session: &Session,
    rx: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    light: bool,
    changed: bool,
) {
    let (red, bg, scheme) = if light {
        ("aaaa/3333/0000", "ffff/ffff/ffff", 2)
    } else {
        ("cccc/2222/4444", "1010/1010/1010", 1)
    };
    let mut expected = String::new();
    if changed {
        // Probe immediately, without waiting for the scheme notification.
        // The new palette must already be active when the query arrives.
        session.write("probe").unwrap();
        expected.push_str(&format!("\x1b[?997;{scheme}n"));
    }
    expected.push_str(&format!(
        "\x1b]4;1;rgb:{red}\x07\x1b]4;2;rgb:1111/1212/2222\x07\x1b]11;rgb:{bg}\x07"
    ));
    let mut replies = Vec::new();
    while replies.len() < expected.len() {
        replies.extend(rx.recv().await.unwrap());
    }
    assert_eq!(replies, expected.as_bytes());
    loop {
        if let Some(f) = session.try_frame()
            && f.colors.resolve(Color::Palette(2), 0) == 0x111222
            && f.colors.background == palette(light).background
        {
            assert_eq!(
                f.colors.resolve(Color::Palette(1), 0),
                palette(light).ansi[1]
            );
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn direct_ssh_reports_the_active_palette_from_the_first_query() {
    timeout(Duration::from_secs(25), async {
        let (port, mut rx) = peer().await;
        let tmp = tempfile::tempdir().unwrap();
        let host = Desktop::open(tmp.path().to_owned(), Handle::current()).unwrap();
        let profile = host
            .profiles
            .create(ProfileInput {
                name: "palette".into(),
                host: "127.0.0.1".into(),
                port,
                username: "fixture".into(),
                auth_preference: AuthPreference::Manual,
                credential_id: None,
                group_id: None,
                jump_profile_ids: vec![],
            })
            .unwrap();
        let session = host
            .connect_with_palette(
                Target::Ssh {
                    profile_id: profile.id().as_str().to_owned(),
                    auth: Some(AuthRequest::Password(SecretText::new("fixture".into()))),
                    directory: None,
                },
                Size::new(80, 24),
                SessionPurpose::Terminal,
                palette(false),
            )
            .unwrap();
        ready(&session).await;
        check(&session, &mut rx, false, false).await;
        session.set_palette(palette(true));
        check(&session, &mut rx, true, true).await;
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn retained_ssh_reports_once_and_keeps_overrides_on_attach() {
    timeout(Duration::from_secs(40), async {
        let (port, mut rx) = peer().await;
        let server = support::Fixture::start().await;
        let client = server.login().await;
        assert!(client.supports_terminal_palette());
        let profile = client
            .post(
                "/profiles",
                serde_json::json!({
                    "name": "palette", "host": "127.0.0.1", "port": port, "username": "fixture",
                    "authPreference": "manual", "credentialId": null, "groupId": null, "jumpProfileIds": []
                }),
            )
            .await
            .unwrap();
        let connect = |open| {
            Session::remote_with_palette(
                &Handle::current(),
                client.clone(),
                "colors".into(),
                open,
                Size::new(80, 24),
                palette(false),
            )
            .unwrap()
        };
        let session = connect(Open::Ssh {
            profile_id: profile["id"].as_str().unwrap().into(),
            auth: SessionAuthDto::Password { password: "fixture".into() },
            cwd: None,
            purpose: "terminal",
        });
        ready(&session).await;
        check(&session, &mut rx, false, false).await;
        session.set_palette(palette(true));
        check(&session, &mut rx, true, true).await;
        let session_id = session.status().session_id.unwrap();
        drop(session);
        let again = connect(Open::Attach { session_id });
        ready(&again).await;
        check(&again, &mut rx, false, true).await;
        again.terminate().unwrap().await.unwrap().unwrap();
        client.logout().await.unwrap();
    })
    .await
    .unwrap();
}

// Read from the real PTY with canonical input and echo disabled. An echoed
// command or a palette only applied to the viewer cannot satisfy this check.
#[cfg(unix)]
async fn check_pty(session: &Session, dir: &std::path::Path) {
    ready(session).await;
    let expected = b"\x1b]4;1;rgb:aaaa/3333/0000\x07\x1b]11;rgb:ffff/ffff/ffff\x1b\\";
    let script = format!(
        r#"saved=$(stty -g)
trap 'stty "$saved"' EXIT
stty raw -echo
printf '\033]4;1;?\007\033]11;?\033\\'
dd bs=1 count={} of=reply.tmp 2>/dev/null
mv reply.tmp reply.bin
"#,
        expected.len()
    );
    std::fs::write(dir.join("probe.sh"), script).unwrap();
    session.write("sh ./probe.sh\r").unwrap();
    let path = dir.join("reply.bin");
    while !path.exists() {
        sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(std::fs::read(path).unwrap(), expected);
    let frame = loop {
        if let Some(frame) = session.try_frame() {
            break frame;
        }
        sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(frame.colors.background, palette(true).background);
    assert_eq!(
        frame.colors.resolve(Color::Palette(1), 0),
        palette(true).ansi[1]
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_pty_reports_the_selected_palette() {
    timeout(Duration::from_secs(20), async {
        let tmp = tempfile::tempdir().unwrap();
        let host = Desktop::open(tmp.path().to_owned(), Handle::current()).unwrap();
        let session = host
            .connect_with_palette(
                Target::Local {
                    directory: Some(tmp.path().to_owned()),
                },
                Size::new(80, 24),
                SessionPurpose::Terminal,
                palette(true),
            )
            .unwrap();
        check_pty(&session, tmp.path()).await;
    })
    .await
    .unwrap();
}

#[cfg(unix)]
#[test]
fn legacy_palette_command_is_printable_and_sets_all_nineteen_colors() {
    let palette = palette(true);
    let command = qterm_runtime::remote::legacy_palette_command(palette);
    assert!(command.bytes().all(|b| b == b' ' || b.is_ascii_graphic()));
    let result = std::process::Command::new("sh")
        .args(["-c", &command])
        .output()
        .unwrap();
    assert!(result.status.success());
    let mut screen = qterm_terminal::Screen::new(qterm_terminal::Role::Server, Size::new(80, 24));
    assert!(screen.write(&result.stdout).is_empty());
    let frame = screen.frame();
    for (i, color) in palette.ansi.iter().enumerate() {
        assert_eq!(frame.colors.resolve(Color::Palette(i as u8), 0), *color);
    }
    assert_eq!(frame.colors.foreground, palette.foreground);
    assert_eq!(frame.colors.background, palette.background);
    assert_eq!(frame.colors.cursor, palette.cursor);
    assert!(frame.text(0).trim().is_empty());
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn server_host_pty_reports_the_viewers_palette() {
    timeout(Duration::from_secs(30), async {
        let server = support::Fixture::start().await;
        let client = server.login().await;
        let session = Session::remote_with_palette(
            &Handle::current(),
            client.clone(),
            "local-colors".into(),
            Open::Local {
                cwd: Some(server.tmp.path().display().to_string()),
                osc7: true,
            },
            Size::new(80, 24),
            palette(true),
        )
        .unwrap();
        // With QTERM_TEST_BINARY pointing to a pre-palette server, emulate
        // the user pasting the menu command at a fresh test shell prompt.
        if !client.supports_terminal_palette() {
            ready(&session).await;
            let command = qterm_runtime::remote::legacy_palette_command(palette(true));
            session.write(format!("{command}\r")).unwrap();
        }
        check_pty(&session, server.tmp.path()).await;
        session.terminate().unwrap().await.unwrap().unwrap();
        client.logout().await.unwrap();
    })
    .await
    .unwrap();
}
