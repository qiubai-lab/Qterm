//! A single device grant follows the server's single-workbench ownership model.
//! Only the public key lives on the server. Restarting the service forgets it.
use super::{Access, Admission, occupied, valid_client};
use crate::{
    auth::{check_origin, random_token},
    error::{ApiError, Result},
    state::ServerState,
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use qterm_protocol::device::{ENROLL_HEADER, TRUST_TTL, proof_message};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const CHALLENGE_TTL: Duration = Duration::from_secs(60);

pub(super) struct TrustedDevice {
    key: [u8; 32],
    pub(super) expires: Instant,
    pub(super) challenge: Option<Challenge>,
}

pub(super) struct Challenge {
    client: String,
    nonce: String,
    expires: Instant,
}

impl TrustedDevice {
    pub(super) fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            expires: Instant::now() + TRUST_TTL,
            challenge: None,
        }
    }
}

fn decode<const N: usize>(s: &str) -> Result<[u8; N]> {
    URL_SAFE_NO_PAD
        .decode(s)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(ApiError::invalid)
}

pub fn enrollment(headers: &HeaderMap) -> Result<Option<[u8; 32]>> {
    headers
        .get(ENROLL_HEADER)
        .map(|v| decode(v.to_str().map_err(|_| ApiError::invalid())?))
        .transpose()
}

impl Access {
    pub fn forget_device(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.device = None;
        for pending in inner.pending.values_mut() {
            pending.device_key = None;
        }
    }

    pub fn device_trusted(&self, cookie: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.login.as_ref().is_some_and(|l| l.cookie == cookie)
            && inner
                .device
                .as_ref()
                .is_some_and(|d| d.expires > Instant::now())
    }

    fn challenge(&self, client: &str, key: [u8; 32]) -> Result<String> {
        valid_client(client)?;
        let mut inner = self.inner.lock().unwrap();
        let device = inner
            .device
            .as_mut()
            .filter(|d| d.expires > Instant::now() && d.key == key)
            .ok_or_else(ApiError::unauthorized)?;
        let nonce = random_token()?;
        device.challenge = Some(Challenge {
            client: client.into(),
            nonce: nonce.clone(),
            expires: Instant::now() + CHALLENGE_TTL,
        });
        Ok(nonce)
    }

    pub(crate) fn device_login(
        &self,
        origin: &str,
        client: &str,
        signature: &[u8; 64],
    ) -> Result<Admission> {
        let mut inner = self.inner.lock().unwrap();
        let device = inner
            .device
            .as_mut()
            .filter(|d| d.expires > Instant::now())
            .ok_or_else(ApiError::unauthorized)?;
        let challenge = device
            .challenge
            .take()
            .filter(|c| c.client == client && c.expires > Instant::now())
            .ok_or_else(ApiError::unauthorized)?;
        let message = proof_message(origin, client, &challenge.nonce);
        UnparsedPublicKey::new(&ED25519, device.key)
            .verify(message.as_bytes(), signature)
            .map_err(|_| ApiError::unauthorized())?;
        // A remembered device can never silently take over a live workstation.
        if inner
            .login
            .as_ref()
            .is_some_and(|l| l.claimed && occupied(l))
        {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "deviceBusy",
                "已有客户端在线，请使用登录密码确认接管",
            ));
        }
        let device = inner.device.take();
        self.grant(&mut inner, client, true, device)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChallengeRequest {
    client_id: String,
    public_key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeviceLogin {
    client_id: String,
    signature: String,
}

pub async fn challenge(
    State(state): State<Arc<ServerState>>,
    headers: HeaderMap,
    Json(input): Json<ChallengeRequest>,
) -> Result<Json<Value>> {
    check_origin(&headers, &state.config.origin)?;
    let nonce = state
        .auth
        .access
        .challenge(&input.client_id, decode(&input.public_key)?)?;
    Ok(Json(json!({"challenge":nonce})))
}

pub async fn login(
    State(state): State<Arc<ServerState>>,
    headers: HeaderMap,
    Json(input): Json<DeviceLogin>,
) -> Result<Response> {
    check_origin(&headers, &state.config.origin)?;
    let admission =
        crate::access_lifecycle::device_login(&state, &input.client_id, &decode(&input.signature)?)
            .await?;
    crate::access_transport::admitted(&state, admission)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    const ORIGIN: &str = "http://example.test:8080";

    fn enrolled() -> (Access, Ed25519KeyPair, [u8; 32]) {
        let access = Access::default();
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = pair.public_key().as_ref().try_into().unwrap();
        access.password_login("first", true, Some(key)).unwrap();
        (access, pair, key)
    }

    fn sign(access: &Access, pair: &Ed25519KeyPair, key: [u8; 32]) -> [u8; 64] {
        let nonce = access.challenge("next", key).unwrap();
        let message = proof_message(ORIGIN, "next", &nonce);
        pair.sign(message.as_bytes()).as_ref().try_into().unwrap()
    }

    #[test]
    fn device_never_replaces_a_live_owner_or_extends_its_deadline() {
        let (access, pair, key) = enrolled();
        let expiry = access
            .inner
            .lock()
            .unwrap()
            .device
            .as_ref()
            .unwrap()
            .expires;
        let proof = sign(&access, &pair, key);
        assert!(access.device_login(ORIGIN, "next", &proof).is_err());
        access.end_session(true);
        let proof = sign(&access, &pair, key);
        access.device_login(ORIGIN, "next", &proof).unwrap();
        {
            let inner = access.inner.lock().unwrap();
            assert_eq!(inner.device.as_ref().unwrap().expires, expiry);
            assert!(inner.login.as_ref().unwrap().terminal_locked);
        }
        access.end_session(true);
        assert!(access.device_login(ORIGIN, "next", &proof).is_err());
        let proof = sign(&access, &pair, key);
        access
            .inner
            .lock()
            .unwrap()
            .device
            .as_mut()
            .unwrap()
            .expires = Instant::now();
        assert!(access.device_login(ORIGIN, "next", &proof).is_err());
        assert!(access.challenge("next", key).is_err());
    }

    #[test]
    fn detached_client_can_restart_within_the_presence_grace_period() {
        let (access, pair, key) = enrolled();
        let owner = access
            .inner
            .lock()
            .unwrap()
            .login
            .as_ref()
            .unwrap()
            .owner
            .clone();
        let transport = access.attach(&owner, true).unwrap();
        assert!(access.detach(&owner, &transport, true));
        let proof = sign(&access, &pair, key);
        access.device_login(ORIGIN, "next", &proof).unwrap();
        assert!(!access.valid(&owner));
        assert!(
            access
                .inner
                .lock()
                .unwrap()
                .login
                .as_ref()
                .unwrap()
                .terminal_locked
        );
    }

    #[test]
    fn device_proof_is_bound_to_one_attempt_and_one_server() {
        let (access, pair, key) = enrolled();
        access.end_session(true);
        assert!(access.challenge("next", [0; 32]).is_err());
        let proof = sign(&access, &pair, key);
        assert!(
            access
                .device_login("https://example.test:8080", "next", &proof)
                .is_err()
        );
        assert!(access.device_login(ORIGIN, "next", &proof).is_err());
        let proof = sign(&access, &pair, key);
        assert!(access.device_login(ORIGIN, "other", &proof).is_err());
        let proof = sign(&access, &pair, key);
        access
            .inner
            .lock()
            .unwrap()
            .device
            .as_mut()
            .unwrap()
            .challenge
            .as_mut()
            .unwrap()
            .expires = Instant::now();
        assert!(access.device_login(ORIGIN, "next", &proof).is_err());
        let proof = sign(&access, &pair, key);
        access.forget_device();
        assert!(access.device_login(ORIGIN, "next", &proof).is_err());
    }

    #[test]
    fn only_confirmed_takeover_replaces_trust_and_a_master_is_required() {
        let (access, _, key) = enrolled();
        let Admission::Occupied { ticket } =
            access.password_login("other", true, Some([8; 32])).unwrap()
        else {
            panic!()
        };
        assert!(access.challenge("next", key).is_ok());
        access.takeover(&ticket, "other", true).unwrap();
        assert!(access.challenge("next", key).is_err());
        assert!(access.challenge("next", [8; 32]).is_ok());
        access.revoke();
        access.password_login("first", false, Some(key)).unwrap();
        assert!(access.challenge("next", key).is_err());
    }
}
