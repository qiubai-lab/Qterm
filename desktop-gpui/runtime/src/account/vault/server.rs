use super::{Action, Algorithm, Kind, Outcome, Result, SecretText, blocking};
use crate::account::{error, secret_error, segment};
use qterm_client::Client;
use qterm_core::{
    domain::credential::RecoveryKeyFile,
    infrastructure::{
        persistence::recovery_file::{read_recovery_file, write_recovery_file},
        ssh::key_file::read_private_key,
    },
};
use serde_json::{Value, json};
use std::path::PathBuf;

async fn set_password(
    c: &Client,
    current: Option<PathBuf>,
    replacement: PathBuf,
    password: SecretText,
) -> Result<()> {
    let reset = current.is_some();
    let id = match current {
        Some(file) => {
            let old = blocking(move || read_recovery_file(&file).map_err(secret_error)).await?;
            c.prepare_reset(old.expose()).await.map_err(error)?
        }
        None => {
            let value = c
                .post("/vault/recovery", Value::Null)
                .await
                .map_err(error)?;
            value["id"].as_str().ok_or("无效的恢复文件响应")?.to_owned()
        }
    };
    let save = async {
        let mut bytes = c.recovery_file(segment(&id)?).await.map_err(error)?;
        blocking(move || {
            let new = RecoveryKeyFile::new(std::mem::take(&mut *bytes));
            write_recovery_file(&replacement, &new).map_err(secret_error)
        })
        .await
    }
    .await;
    if let Err(e) = save {
        let _ = c.delete("/vault/reset").await;
        return Err(e);
    }
    // Keep the saved recovery file even if the response is lost. The
    // operation might already have committed at the remote end.
    c.post(
        if reset {
            "/vault/reset"
        } else {
            "/vault/initialize"
        },
        json!({"masterPassword":password.expose(),"recoveryId":id,"savedRecovery":true}),
    )
    .await
    .map_err(|e| format!("{e} · 请保留已保存的恢复文件并核对服务器状态"))?;
    Ok(())
}

async fn commit_key(
    c: &Client,
    value: Value,
    name: String,
    phrase: Option<SecretText>,
) -> Result<()> {
    let id = segment(value["id"].as_str().ok_or("服务器未返回密钥草稿")?)?;
    let path = format!("/credentials/drafts/{id}");
    if let Err(e) = c
        .post(
            &path,
            json!({"name":name,"passphrase":phrase.as_ref().map(SecretText::expose)}),
        )
        .await
    {
        let _ = c.delete(&path).await;
        return Err(e.to_string());
    }
    Ok(())
}

fn vault_gate(status: &Value) -> Result<Option<Outcome>> {
    let initialized = status["initialized"].as_bool().ok_or("无效的凭证库状态")?;
    if status["legacy"] == true {
        return Ok(Some(Outcome::Locked { legacy: true }));
    }
    if !initialized {
        return Ok(Some(Outcome::Empty));
    }
    if status["unlocked"] != true {
        return Ok(Some(Outcome::Locked { legacy: false }));
    }
    Ok(None)
}

pub(super) async fn apply(c: &Client, action: Action) -> Result<Outcome> {
    match action {
        Action::View => {
            let status = c.get("/vault").await.map_err(error)?;
            if let Some(gate) = vault_gate(&status)? {
                return Ok(gate);
            }
            let rows = serde_json::from_value(c.get("/credentials").await.map_err(error)?)
                .map_err(|_| "无法读取凭证列表")?;
            return Ok(Outcome::Items(rows));
        }
        Action::SetPassword {
            current,
            replacement,
            password,
        } => set_password(c, current, replacement, password).await?,
        Action::Unlock(p) => {
            c.post("/vault/unlock", json!({"masterPassword":p.expose()}))
                .await
                .map_err(error)?;
        }
        Action::Lock => {
            c.post("/vault/lock", Value::Null).await.map_err(error)?;
        }
        Action::Change(old, new) => {
            c.put(
                "/vault/password",
                json!({"oldPassword":old.expose(),"newPassword":new.expose()}),
            )
            .await
            .map_err(error)?;
        }
        Action::Clear(text) => {
            c.post("/vault/clear", json!({"confirmation":text}))
                .await
                .map_err(error)?;
        }
        Action::Delete(id) => {
            c.delete(&format!("/credentials/{}", segment(&id)?))
                .await
                .map_err(error)?;
        }
        Action::Rename(id, name) => {
            c.put(
                &format!("/credentials/{}", segment(&id)?),
                json!({"name":name}),
            )
            .await
            .map_err(error)?;
        }
        Action::NewPassword(name, p) => {
            c.post("/credentials", json!({"name":name,"password":p.expose()}))
                .await
                .map_err(error)?;
        }
        Action::Generate {
            algorithm,
            name,
            comment,
        } => {
            let algorithm = match algorithm {
                Algorithm::Ed25519 => "ed25519",
                Algorithm::EcdsaP256 => "ecdsaP256",
                Algorithm::EcdsaP384 => "ecdsaP384",
                Algorithm::EcdsaP521 => "ecdsaP521",
            };
            let value = c
                .post(
                    "/credentials/drafts/generate",
                    json!({"algorithm":algorithm,"comment":comment}),
                )
                .await
                .map_err(error)?;
            commit_key(c, value, name, None).await?;
        }
        Action::Import { name, file, phrase } => {
            let bytes = blocking(move || read_private_key(&file).map_err(error)).await?;
            let content = std::str::from_utf8(&bytes).map_err(|_| "私钥格式不受支持")?;
            let value = c
                .post(
                    "/credentials/drafts/import",
                    json!({"name":name,"content":content}),
                )
                .await
                .map_err(error)?;
            commit_key(c, value, name, phrase).await?;
        }
        Action::Copy(id, kind) => {
            let id = segment(&id)?;
            let value = match kind {
                Kind::Password => {
                    c.post(&format!("/credentials/{id}/password"), Value::Null)
                        .await
                }
                Kind::PrivateKey => c.get(&format!("/credentials/{id}/public-key")).await,
            }
            .map_err(error)?;
            if let Value::String(s) = value {
                return Ok(Outcome::Copied(SecretText::new(s)));
            }
            return Err("无效的凭证响应".into());
        }
    }
    Ok(Outcome::Saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_precedes_setup_and_only_unlocked_vaults_list_credentials() {
        let mut status = json!({"initialized":false,"unlocked":false,"legacy":true});
        assert!(matches!(
            vault_gate(&status).unwrap(),
            Some(Outcome::Locked { legacy: true })
        ));
        status["legacy"] = json!(false);
        assert!(matches!(vault_gate(&status).unwrap(), Some(Outcome::Empty)));
        status["initialized"] = json!(true);
        assert!(matches!(
            vault_gate(&status).unwrap(),
            Some(Outcome::Locked { legacy: false })
        ));
        status["unlocked"] = json!(true);
        assert!(vault_gate(&status).unwrap().is_none());
    }
}
