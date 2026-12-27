use super::{Account, Result, error};
use crate::device_trust::DeviceStore;
use qterm_client::{Client, Error};
use qterm_core::domain::auth::SecretText;

impl Account {
    fn password_server(&self) -> Result<&Client> {
        let Self::Server(client) = self else {
            return Err("请先连接服务器".into());
        };
        if !client.supports_password_change() {
            return Err("请升级服务端后再修改连接密码".into());
        }
        qterm_client::endpoint(&client.origin(), false)
            .map_err(|_| "修改连接密码请使用 HTTPS 或本机回环地址")?;
        Ok(client)
    }

    pub async fn can_verify_server_master(self) -> Result<bool> {
        let status = self.password_server()?.get("/vault").await.map_err(error)?;
        Ok(status["initialized"] == true && status["legacy"] == false)
    }

    pub async fn change_login_password(
        self,
        old: SecretText,
        master: SecretText,
        new: SecretText,
        store: DeviceStore,
    ) -> Result<&'static str> {
        let client = self.password_server()?;
        let origin = client.origin();
        client
            .change_login_password(old.expose(), master.expose(), new.expose())
            .await
            .map_err(|e| match e {
                Error::Disconnected | Error::Cancelled => {
                    "未能确认修改结果，请重新连接并核对密码".to_owned()
                }
                _ => error(e),
            })?;
        drop((old, master, new));
        // Remove only the key for the origin that completed the operation.
        if !matches!(
            tokio::task::spawn_blocking(move || store.forget(&origin)).await,
            Ok(Ok(()))
        ) {
            return Ok("连接密码已修改，服务端已取消信任，但无法删除本机设备密钥");
        }
        Ok("连接密码已修改，设备信任已取消。下次连接请使用新密码")
    }
}
