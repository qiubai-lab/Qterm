use super::{Account, Result, blocking, error, secret_error, segment};
use crate::Desktop;
use qterm_client::Client;
use qterm_core::{
    application::profile_service::{
        ProfileGroupInput, ProfileInput, delete_profile_with_network_rules,
    },
    domain::{
        credential::CredentialKind,
        profile::{AuthPreference, ConnectionProfile},
    },
};
use qterm_protocol::{
    profiles::{AuthPreferenceDto, ProfileDto},
    sessions::ForgetHostKeyDto,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
}
#[derive(Clone)]
pub struct Credential {
    pub id: String,
    pub name: String,
    pub mode: AuthPreference,
}
pub struct Directory {
    pub profiles: Vec<ConnectionProfile>,
    pub groups: Vec<Group>,
    pub credentials: Option<Vec<Credential>>,
}
pub enum Edit {
    Load,
    Save(Option<String>, ProfileInput),
    Remove(String),
    SaveGroup(Option<String>, String),
    RemoveGroup(String),
    Forget(ForgetHostKeyDto),
}
impl Account {
    pub async fn directory(self, edit: Edit) -> Result<Directory> {
        match self {
            Self::Native(h) => {
                let _guard = h.forwarding.lock().await;
                if let Edit::Remove(id) = &edit
                    && h.network
                        .list(Some(id))
                        .map_err(error)?
                        .iter()
                        .any(|r| _guard.contains_key(r.id().as_str()))
                {
                    return Err("请先停止此连接的转发规则".into());
                }
                let desktop = h.clone();
                blocking(move || native(&desktop, edit)).await
            }
            Self::Server(c) => server(&c, edit).await,
        }
    }
}
fn native(h: &Desktop, edit: Edit) -> Result<Directory> {
    let profiles = &h.profiles;
    match edit {
        Edit::Load => {}
        Edit::Save(id, input) => {
            if let Some(credential) = &input.credential_id
                && !h
                    .credentials
                    .list()
                    .map_err(secret_error)?
                    .iter()
                    .any(|i| i.id.as_str() == credential)
            {
                return Err("找不到选定凭证".into());
            }
            match id {
                Some(id) => profiles.update(&id, input),
                None => profiles.create(input),
            }
            .map_err(error)?;
        }
        Edit::SaveGroup(id, name) => {
            let input = ProfileGroupInput { name };
            match id {
                Some(id) => profiles.update_group(&id, input),
                None => profiles.create_group(input),
            }
            .map_err(error)?;
        }
        Edit::RemoveGroup(id) => profiles.delete_group(&id).map_err(error)?,
        Edit::Remove(id) => {
            delete_profile_with_network_rules(profiles, &h.network, &id).map_err(error)?;
        }
        Edit::Forget(dto) => dto.apply(&h.ssh).map_err(error)?,
    }
    let credentials = if h.credentials.status().is_ok_and(|s| s.unlocked) {
        Some(
            h.credentials
                .list()
                .map_err(secret_error)?
                .into_iter()
                .map(|c| Credential {
                    id: c.id.as_str().into(),
                    name: c.name,
                    mode: match c.kind {
                        CredentialKind::Password => AuthPreference::Password,
                        CredentialKind::PrivateKey => AuthPreference::PrivateKey,
                    },
                })
                .collect(),
        )
    } else {
        None
    };
    Ok(Directory {
        profiles: profiles.list().map_err(error)?,
        groups: profiles
            .list_groups()
            .map_err(error)?
            .into_iter()
            .map(|g| Group {
                id: g.id().as_str().into(),
                name: g.name().into(),
            })
            .collect(),
        credentials,
    })
}
async fn server(c: &Client, edit: Edit) -> Result<Directory> {
    match edit {
        Edit::Load => {}
        Edit::Save(id, input) => {
            if input.auth_preference == AuthPreference::SshAgent {
                return Err("服务器无法使用本机 SSH Agent".into());
            }
            let body = json!({"name":input.name,"username":input.username,"host":input.host,"port":input.port,
                "authPreference":AuthPreferenceDto::from(input.auth_preference),"credentialId":input.credential_id,
                "groupId":input.group_id,"jumpProfileIds":input.jump_profile_ids});
            match id {
                Some(id) => c.put(&format!("/profiles/{}", segment(&id)?), body).await,
                None => c.post("/profiles", body).await,
            }
            .map_err(error)?;
        }
        Edit::Remove(id) => {
            c.delete(&format!("/profiles/{}", segment(&id)?))
                .await
                .map_err(error)?;
        }
        Edit::SaveGroup(id, name) => {
            let body = json!({"name":name});
            match id {
                Some(id) => c.put(&format!("/groups/{}", segment(&id)?), body).await,
                None => c.post("/groups", body).await,
            }
            .map_err(error)?;
        }
        Edit::RemoveGroup(id) => {
            c.delete(&format!("/groups/{}", segment(&id)?))
                .await
                .map_err(error)?;
        }
        Edit::Forget(dto) => {
            c.post("/host-keys/forget",json!({"host":dto.host,"port":dto.port,"trustedFingerprint":dto.trusted_fingerprint})).await.map_err(error)?;
        }
    }
    let (profiles, groups, vault) =
        tokio::try_join!(c.get("/profiles"), c.get("/groups"), c.get("/vault")).map_err(error)?;
    let profiles: Vec<ProfileDto> =
        serde_json::from_value(profiles).map_err(|_| "服务器连接列表无效")?;
    let credentials = if vault["unlocked"] == true {
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            name: String,
            kind: AuthPreferenceDto,
        }
        let items: Vec<Entry> = serde_json::from_value(c.get("/credentials").await.map_err(error)?)
            .map_err(|_| "凭证列表无效")?;
        Some(
            items
                .into_iter()
                .map(|e| Credential {
                    id: e.id,
                    name: e.name,
                    mode: e.kind.into(),
                })
                .collect(),
        )
    } else {
        None
    };
    Ok(Directory {
        profiles: profiles
            .into_iter()
            .map(|p| p.into_profile().ok_or("连接信息无效"))
            .collect::<std::result::Result<_, _>>()?,
        groups: serde_json::from_value(groups).map_err(|_| "连接分组无效")?,
        credentials,
    })
}
