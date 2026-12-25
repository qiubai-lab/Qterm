//! Real OpenSSH counterpart to the deterministic AsyncSSH fixture. Runs
//! exclusively on loopback in a disposable Linux account with its own HOME.
#![cfg(target_os = "linux")]

use qterm_core::{
    application::profile_service::ProfileInput,
    domain::{
        auth::{SecretBytes, SecretText},
        profile::AuthPreference,
    },
};
use qterm_runtime::{Desktop, Phase, Session, Target};
use qterm_terminal::Size;
use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};
use tokio::time::{sleep, timeout};

struct Sshd {
    child: Child,
    fingerprint: String,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn generate(path: &Path) {
    assert!(
        Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

async fn endpoint(root: &Path, name: &str, port: u16, forward: bool) -> Sshd {
    let key = root.join(name);
    generate(&key);
    let public = Command::new("ssh-keygen")
        .args(["-E", "sha256", "-lf"])
        .arg(key.with_extension("pub"))
        .output()
        .unwrap();
    assert!(public.status.success());
    let fingerprint = String::from_utf8(public.stdout)
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .to_owned();
    let config = root.join(format!("{name}.conf"));
    fs::write(
        &config,
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\n\
             AuthorizedKeysFile {}\nStrictModes no\nAuthenticationMethods publickey\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\n\
             PermitRootLogin prohibit-password\nAllowTcpForwarding {}\nLogLevel ERROR\n",
            key.display(),
            root.join(format!("{name}.pid")).display(),
            root.join("client.pub").display(),
            if forward { "local" } else { "no" }
        ),
    )
    .unwrap();
    let mut service = Sshd {
        child: Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(config)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
        fingerprint,
    };
    for _ in 0..100 {
        assert!(service.child.try_wait().unwrap().is_none(), "sshd exited");
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return service;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("sshd did not start")
}

fn port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn settle(session: &Session, expected: &[(&Sshd, u16)], trust: bool) -> Phase {
    let mut previous = None;
    let mut verified = 0;
    loop {
        let phase = session.status().phase;
        match &phase {
            Phase::Verify(ch) if previous != Some(ch.nonce) => {
                let (server, port) = expected[verified];
                assert_eq!(ch.fingerprint, server.fingerprint);
                assert!(ch.host.contains(&format!("127.0.0.1:{port}")));
                assert!(!session.decide(previous.unwrap_or_default(), true));
                assert!(session.decide(ch.nonce, trust));
                previous = Some(ch.nonce);
                verified += 1;
            }
            Phase::Connecting(_) | Phase::Verify(_) => {}
            _ => {
                assert_eq!(verified, expected.len());
                return phase;
            }
        }
        sleep(Duration::from_millis(20)).await;
    }
}

async fn check_shell(session: &Session) {
    session.write("printf 'native-%s\\n' openssh\r").unwrap();
    loop {
        assert_eq!(session.status().phase, Phase::Ready);
        if session.try_frame().is_some_and(|frame| {
            (0..frame.size.rows).any(|i| frame.text(i).trim() == "native-openssh")
        }) {
            return;
        }
        sleep(Duration::from_millis(30)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Linux OpenSSH, ssh-keygen and a disposable user; see desktop-gpui/README.md"]
async fn real_openssh_verifies_each_hop_rejects_rotation_and_keeps_trust_per_endpoint() {
    timeout(Duration::from_secs(120), async {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let client = dir.join("client");
        generate(&client);
        let direct_port = port();
        let direct = endpoint(dir, "endpoint", direct_port, false).await;
        let jump_port = port();
        let jump = endpoint(dir, "gateway", jump_port, true).await;
        let relay_port = port();
        let relay = endpoint(dir, "relay", relay_port, true).await;
        let host = Desktop::open(dir.join("profile"), tokio::runtime::Handle::current()).unwrap();
        let recovery = host.credentials.prepare_initial_recovery().unwrap();
        host.credentials
            .initialize(
                SecretText::new(uuid::Uuid::new_v4().to_string()),
                recovery,
                Default::default(),
            )
            .unwrap();
        let credential = host
            .credentials
            .import_private_key(
                "test".into(),
                SecretBytes::new(fs::read(&client).unwrap()),
                None,
                "Ed25519".into(),
            )
            .unwrap();
        let profile = |name: &str, port: u16, jump_profile_ids| {
            host.profiles
                .create(ProfileInput {
                    name: name.into(),
                    host: "127.0.0.1".into(),
                    port: port.into(),
                    username: std::env::var("USER").unwrap(),
                    auth_preference: AuthPreference::PrivateKey,
                    credential_id: Some(credential.id.as_str().into()),
                    group_id: None,
                    jump_profile_ids,
                })
                .unwrap()
                .id()
                .as_str()
                .to_owned()
        };
        let gateway = profile("gateway", jump_port, vec![]);
        let relay_profile = profile("relay", relay_port, vec![]);
        let tunnel = profile(
            "via gateway and relay",
            direct_port,
            vec![gateway, relay_profile],
        );
        let connect = |id: &str| {
            host.connect(
                Target::Ssh {
                    profile_id: id.to_owned(),
                    auth: None,
                    directory: Some(dir.to_string_lossy().into_owned()),
                },
                Size::new(100, 30),
            )
            .unwrap()
        };
        let first = connect(&tunnel);
        let result = settle(&first, &[(&jump, jump_port)], false).await;
        assert!(result.ended());
        drop(first);
        let routed = connect(&tunnel);
        let route = [
            (&jump, jump_port),
            (&relay, relay_port),
            (&direct, direct_port),
        ];
        assert_eq!(settle(&routed, &route, true).await, Phase::Ready);
        check_shell(&routed).await;
        drop(routed);
        let again = connect(&tunnel);
        assert_eq!(settle(&again, &[], true).await, Phase::Ready);
        check_shell(&again).await;
        drop(again);
        let id = profile("direct", direct_port, vec![]);
        let local = connect(&id);
        assert_eq!(settle(&local, &[], true).await, Phase::Ready);
        check_shell(&local).await;
        drop(local);
        drop(direct);
        let _rotated = endpoint(dir, "rotation", direct_port, false).await;
        let changed = connect(&tunnel);
        let phase = settle(&changed, &[], false).await;
        assert!(
            matches!(&phase, Phase::Failed(message) if message.contains("主机密钥已变更")),
            "{phase:?}"
        );
        assert!(changed.write("date\r").is_err());
        drop(changed);

        // A changed jump must stop us even before reaching the rotated target.
        drop(relay);
        let _rotated_relay = endpoint(dir, "rotated-relay", relay_port, true).await;
        let blocked = connect(&tunnel);
        let phase = settle(&blocked, &[], false).await;
        assert!(
            matches!(&phase, Phase::Failed(message) if message.contains("主机密钥已变更")),
            "{phase:?}"
        );
        assert!(blocked.write("date\r").is_err());
    })
    .await
    .unwrap();
}
