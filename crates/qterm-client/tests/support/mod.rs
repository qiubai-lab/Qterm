//! Run after building qterm-server. Each server uses a private directory, a
//! random one-off password and a fresh ephemeral loopback port.
use qterm_client::{Access, Client};
use std::{
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};
use tokio::time::sleep;
use zeroize::Zeroizing;

pub struct Fixture {
    child: Child,
    pub tmp: tempfile::TempDir,
    pub origin: String,
    pub password: Zeroizing<String>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Fixture {
    pub async fn start() -> Self {
        let binary = std::env::var_os("QTERM_TEST_BINARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../crates/target/debug")
                    .join(if cfg!(windows) {
                        "qterm-server.exe"
                    } else {
                        "qterm-server"
                    })
            });
        let tmp = tempfile::tempdir().unwrap();
        let password = Zeroizing::new(uuid::Uuid::new_v4().to_string());
        let file = tmp.path().join("password");
        std::fs::write(&file, password.as_bytes()).unwrap();
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let origin = format!("http://{address}");
        let child = Command::new(binary)
            .env_remove("QTERM_PASSWORD_HASH_FILE")
            .env("QTERM_PASSWORD_FILE", &file)
            .env("QTERM_LISTEN", address.to_string())
            .env("QTERM_PUBLIC_ORIGIN", &origin)
            .env("QTERM_DATA_DIR", tmp.path().join("data"))
            .env("HOME", tmp.path())
            .stdout(Stdio::null())
            .spawn()
            .expect("build qterm-server first");
        let mut server = Self {
            child,
            tmp,
            origin,
            password,
        };
        for _ in 0..250 {
            assert!(server.child.try_wait().unwrap().is_none());
            if tokio::net::TcpStream::connect(address).await.is_ok() {
                return server;
            }
            sleep(Duration::from_millis(60)).await;
        }
        panic!("server did not become ready")
    }
    pub fn client(&self) -> Arc<Client> {
        Client::new(&self.origin, false).unwrap()
    }
    pub async fn login(&self) -> Arc<Client> {
        let c = self.client();
        assert_eq!(c.login(self.password.clone()).await.unwrap(), Access::Ready);
        c
    }
}
