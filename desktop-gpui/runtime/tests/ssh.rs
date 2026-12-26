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
use qterm_protocol::{
    network::{NetworkRuleDto, NetworkRuleInputDto},
    sessions::SessionAuthDto,
};
use qterm_runtime::{
    Desktop, Phase, Session, SessionPurpose as Purpose, Target,
    tools::{
        Endpoint, Ssh,
        network::Command,
        transfers::{Plan, State},
    },
};
use qterm_terminal::Size;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Stdio},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    runtime::Handle,
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

struct Service {
    process: Child,
    output: BufReader<ChildStdout>,
    port: u32,
    jump: u32,
    echo: u32,
    password: Zeroizing<String>,
}
impl Service {
    fn start() -> Self {
        let python = std::env::var_os("PYTHON").unwrap_or_else(|| "python".into());
        let mut process = std::process::Command::new(python)
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/native-ssh-fixture.py"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(process.stdout.take().unwrap());
        let mut header = Zeroizing::new(String::new());
        output.read_line(&mut header).unwrap();
        let mut data: Value = serde_json::from_str(&header)
            .expect("install asyncssh==2.25.0 in the test environment");
        let port = |k: &str| data[k].as_u64().unwrap() as u32;
        Self {
            process,
            output,
            port: port("port"),
            jump: port("jump"),
            echo: port("echo"),
            password: Zeroizing::new(match data["password"].take() {
                Value::String(s) => s,
                _ => panic!(),
            }),
        }
    }
    fn rotate(&mut self) {
        writeln!(self.process.stdin.as_mut().unwrap(), "rotate").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "rotated");
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        // Don't rely on EOF from every inherited handle. A blocking wait in
        // Drop would also prevent the async test timeout from taking effect.
        if let Some(mut stdin) = self.process.stdin.take() {
            let _ = writeln!(stdin, "stop");
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            match self.process.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
        if !std::thread::panicking() {
            panic!("SSH fixture did not stop within 10 seconds");
        }
    }
}
async fn settle(session: &Session, trust: bool, expected: usize) {
    let mut challenges = std::collections::HashSet::new();
    loop {
        match session.status().phase {
            Phase::Verify(ch) if challenges.insert(ch.nonce) => {
                assert!(!ch.fingerprint.is_empty());
                assert!(!session.decide(uuid::Uuid::new_v4(), true));
                assert!(session.decide(ch.nonce, trust));
            }
            Phase::Ready if trust => break,
            phase if phase.ended() && !trust => break,
            Phase::Connecting(_) | Phase::Verify(_) => {}
            other => panic!("unexpected phase {other:?}"),
        }
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(challenges.len(), expected);
}
async fn end(session: Session) {
    if let Some(done) = session.terminate() {
        done.await.unwrap().unwrap()
    }
}
async fn clipboard(target: qterm_runtime::paste::Target) {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sensitive name.txt");
    std::fs::write(&path, b"synthetic clip").unwrap();
    let qterm_runtime::paste::Payload::Files(entries) =
        qterm_runtime::paste::read(tmp.path().to_owned(), Some(vec![path.clone()]))
            .await
            .unwrap()
    else {
        panic!()
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let result = entries
        .stage(
            target,
            qterm_client::Scope::new(),
            std::sync::Arc::new(move |sent, total| tx.send((sent, total)).unwrap()),
        )
        .await;
    // The Windows fixture cannot attest POSIX 0700 on its backing volume.
    // It must fail closed, even though ordinary SFTP transfers are allowed.
    if cfg!(windows) {
        assert!(result.is_err());
    } else {
        let staged = result.unwrap();
        let len = b"synthetic clip".len() as u64;
        assert_eq!(rx.try_recv().unwrap(), (0, len));
        assert_eq!(rx.try_recv().unwrap(), (len, len));
        assert!(staged.text.contains(".qterm-clipboard-"));
        assert!(!staged.text.contains("sensitive"));
        staged.accepted();
    }
    assert_eq!(std::fs::read(path).unwrap(), b"synthetic clip");
}
async fn terminal(s: &Session) {
    s.write("native-ssh").unwrap();
    loop {
        assert_eq!(s.status().phase, Phase::Ready);
        if s.try_frame()
            .is_some_and(|f| (0..f.size.rows).any(|i| f.text(i).contains("received-native-ssh")))
        {
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }
}
async fn transfer(e: &Endpoint, p: Plan) {
    let (_ticket, mut rx) = e.clone().transfer(p, &Handle::current());
    while rx.changed().await.is_ok() {
        match &*rx.borrow_and_update() {
            State::Complete => return,
            State::Active { .. } => {}
            other => panic!("{other:?}"),
        }
    }
    panic!("transfer lost")
}
async fn sftp(e: Endpoint) {
    let listing = e.list(".".into()).await.unwrap();
    let file = listing
        .entries
        .iter()
        .find(|v| v.name == "readme.txt")
        .unwrap()
        .path
        .clone();
    let doc = e.read(file.clone()).await.unwrap();
    assert_eq!(doc.content, "loopback");
    let updated = e
        .write(file.clone(), "SFTP · 你好".into(), doc.revision.clone())
        .await
        .unwrap();
    assert_eq!(updated.content, "SFTP · 你好");
    assert!(e.write(file, "stale".into(), doc.revision).await.is_err());
    let temp = tempfile::tempdir().unwrap();
    let src = temp.path().join("中文.txt");
    let dest = temp.path().join("out.txt");
    let data = vec![31u8; 488_023];
    std::fs::write(&src, &data).unwrap();
    transfer(
        &e,
        Plan::Upload {
            paths: vec![src],
            folder: listing.path.clone(),
        },
    )
    .await;
    let remote = e
        .list(listing.path)
        .await
        .unwrap()
        .entries
        .into_iter()
        .find(|v| v.name == "中文.txt")
        .unwrap();
    transfer(
        &e,
        Plan::Download {
            path: remote.path,
            destination: dest.clone(),
            directory: false,
            overwrite: false,
        },
    )
    .await;
    assert_eq!(std::fs::read(dest).unwrap(), data);
}
async fn forwarding(e: Endpoint, profile: String, echo: u32) -> u16 {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let input = NetworkRuleInputDto::Local {
        profile_id: profile,
        name: "loopback".into(),
        bind_host: "127.0.0.1".into(),
        bind_port: port as _,
        target_host: "127.0.0.1".into(),
        target_port: echo,
    };
    let rules = e.network(Command::Save { input, id: None }).await.unwrap();
    assert!(rules.running.is_empty());
    let NetworkRuleDto::Local {
        id, exposed: false, ..
    } = &rules.rows[0]
    else {
        panic!()
    };
    let address = ("127.0.0.1", port);
    assert!(std::net::TcpListener::bind(address).is_ok());
    for stop in [true, false] {
        let rules = e.network(Command::Start(id.clone())).await.unwrap();
        assert!(rules.running.contains(id));
        // Completing one forwarded channel must leave the SSH session usable.
        for _ in 0..2 {
            let mut socket = TcpStream::connect(address).await.unwrap();
            socket.write_all(b"hello").await.unwrap();
            let mut buf = [0; 5];
            socket.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"hello");
            socket.shutdown().await.unwrap();
            assert_eq!(socket.read(&mut buf).await.unwrap(), 0);
        }
        if stop {
            assert!(
                e.network(Command::Stop(id.clone()))
                    .await
                    .unwrap()
                    .running
                    .is_empty()
            );
            // Stop signals the listener task asynchronously. Wait for its
            // socket to close before restarting the rule on the same port.
            released(port).await;
        }
    }
    port
}
async fn released(port: u16) {
    timeout(Duration::from_secs(5), async {
        while tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .is_err()
        {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("forwarding listener did not release its port");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Python with asyncssh==2.25.0"]
async fn native_jump_trust_rotation_sftp_and_forwarding() {
    timeout(Duration::from_secs(90), async {
        let mut ssh = Service::start();
        let tmp = tempfile::tempdir().unwrap();
        let h = Desktop::open(tmp.path().to_owned(), Handle::current()).unwrap();
        let key = h.credentials.prepare_initial_recovery().unwrap();
        h.credentials
            .initialize(
                SecretText::new(uuid::Uuid::new_v4().to_string()),
                key,
                Default::default(),
            )
            .unwrap();
        let password = || SecretText::new(ssh.password.to_string());
        let cred = h
            .credentials
            .create_password("jump".into(), password())
            .unwrap();
        let profile = |name: &str, port, auth_preference, credential_id, jump_profile_ids| {
            h.profiles
                .create(ProfileInput {
                    name: name.into(),
                    host: "127.0.0.1".into(),
                    port,
                    username: "fixture".into(),
                    auth_preference,
                    credential_id,
                    group_id: None,
                    jump_profile_ids,
                })
                .unwrap()
                .id()
                .as_str()
                .to_owned()
        };
        let jump = profile(
            "jump",
            ssh.jump,
            AuthPreference::Password,
            Some(cred.id.as_str().into()),
            vec![],
        );
        let id = profile("target", ssh.port, AuthPreference::Manual, None, vec![jump]);
        let open = |purpose| {
            h.connect_for(
                Target::Ssh {
                    profile_id: id.clone(),
                    auth: Some(AuthRequest::Password(password())),
                    directory: None,
                },
                Size::new(80, 24),
                purpose,
            )
            .unwrap()
        };
        let rejected = open(Purpose::Terminal);
        settle(&rejected, false, 1).await;
        end(rejected).await;
        let s = open(Purpose::Terminal);
        settle(&s, true, 2).await;
        terminal(&s).await;
        clipboard(qterm_runtime::paste::Target::Ssh(
            h.clone(),
            s.status().session_id.unwrap(),
        ))
        .await;
        end(s).await;
        let tool = |purpose, s: &Session| {
            Endpoint::native(
                h.clone(),
                purpose,
                Some(Ssh {
                    profile_id: id.clone(),
                    session_id: s.status().session_id.unwrap(),
                }),
            )
        };
        let s = open(Purpose::Files);
        settle(&s, true, 0).await;
        sftp(tool(Purpose::Files, &s)).await;
        end(s).await;
        let s = open(Purpose::Network);
        settle(&s, true, 0).await;
        let port = forwarding(tool(Purpose::Network, &s), id.clone(), ssh.echo).await;
        end(s).await;
        released(port).await;
        ssh.rotate();
        let changed = h
            .connect(
                Target::Ssh {
                    profile_id: id,
                    auth: Some(AuthRequest::Password(SecretText::new(
                        ssh.password.to_string(),
                    ))),
                    directory: None,
                },
                Size::new(80, 24),
            )
            .unwrap();
        settle(&changed, false, 0).await;
        end(changed).await;
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server and install asyncssh==2.25.0 first"]
async fn server_ssh_sftp_and_forwarding_stay_in_the_remote_environment() {
    timeout(Duration::from_secs(90),async{
        let ssh=Service::start();
        let server=support::Fixture::start().await;
        assert!(server.tmp.path().is_dir());
        let c=server.login().await;
        let target=c.post("/profiles",json!({"name":"server","host":"127.0.0.1","port":ssh.port,
            "username":"fixture","authPreference":"manual","credentialId":null,"groupId":null,"jumpProfileIds":[]})).await.unwrap();
        let id=target["id"].as_str().unwrap().to_owned();
        let open=|purpose|Session::remote(&Handle::current(),c.clone(),format!("ssh-{purpose}"),Open::Ssh{
            profile_id:id.clone(),auth:SessionAuthDto::Password{password:ssh.password.to_string()},cwd:None,purpose
        },Size::new(80,24)).unwrap();
        let tool=|purpose,s:&Session|Endpoint::server(c.clone(),purpose,Some(Ssh{profile_id:id.clone(),session_id:s.status().session_id.unwrap()})).unwrap();
        let s=open("terminal");
        settle(&s,true,1).await;
        terminal(&s).await;
        clipboard(qterm_runtime::paste::Target::Server(c.clone(),s.status().session_id.unwrap(),c.scope().unwrap())).await;
        end(s).await;
        let s=open("files");
        settle(&s,true,0).await;sftp(tool(Purpose::Files,&s)).await;end(s).await;
        let s=open("network");
        settle(&s,true,0).await;
        let port=forwarding(tool(Purpose::Network,&s),id.clone(),ssh.echo).await;
        end(s).await;released(port).await;
        assert!(c.sessions().await.unwrap().is_empty());
        c.logout().await.unwrap();
    }).await.unwrap();
}
