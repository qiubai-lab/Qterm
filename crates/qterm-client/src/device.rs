//! A profile-local signing key, never a reusable secret on the wire.
use crate::{Access, Client, Error, Method, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use qterm_protocol::device::{CHALLENGE, LOGIN, proof_message};
use ring::{
    rand::{SecureRandom, SystemRandom},
    signature::{Ed25519KeyPair, KeyPair},
};
use serde_json::json;
use std::sync::Arc;
use zeroize::Zeroizing;

pub struct DeviceKey(Zeroizing<[u8; 32]>);

impl DeviceKey {
    pub fn generate() -> Result<Self> {
        let mut key = Zeroizing::new([0; 32]);
        SystemRandom::new()
            .fill(key.as_mut())
            .map_err(|_| Error::Initialization)?;
        Ok(Self(key))
    }

    pub fn from_storage(bytes: &[u8]) -> Result<Self> {
        let mut key = Zeroizing::new([0; 32]);
        if bytes.len() != key.len() {
            return Err(Error::InvalidRequest);
        }
        key.copy_from_slice(bytes);
        Ok(Self(key))
    }

    pub fn storage_bytes(&self) -> &[u8] {
        self.0.as_ref()
    }

    fn pair(&self) -> Result<Ed25519KeyPair> {
        Ed25519KeyPair::from_seed_unchecked(self.storage_bytes()).map_err(|_| Error::Initialization)
    }

    pub(crate) fn public(&self) -> Result<String> {
        Ok(URL_SAFE_NO_PAD.encode(self.pair()?.public_key().as_ref()))
    }
}

impl Client {
    pub fn device_trusted(&self) -> bool {
        self.state.lock().unwrap().device_trusted
    }

    /// No local key remains to reuse. A later disconnect should revoke the grant too.
    pub fn device_key_removed(&self) {
        self.state.lock().unwrap().device_trusted = false;
    }

    /// A new session must still pass the ordinary master-password lock.
    pub async fn login_with_device(self: &Arc<Self>, key: &DeviceKey) -> Result<Access> {
        if self.access() != Access::Anonymous {
            return Err(Error::InvalidRequest);
        }
        let request = json!({"publicKey":key.public()?,"clientId":self.client_id});
        let response = self
            .control(Method::POST, CHALLENGE, request, false)
            .await?;
        let nonce = response["challenge"]
            .as_str()
            .filter(|s| s.len() == 43 && URL_SAFE_NO_PAD.decode(s).is_ok_and(|v| v.len() == 32))
            .ok_or(Error::Protocol)?;
        let message = proof_message(&self.origin(), &self.client_id, nonce);
        let signature = key.pair()?.sign(message.as_bytes());
        let proof = json!({"clientId":self.client_id, "signature":URL_SAFE_NO_PAD.encode(signature.as_ref())});
        let response = self.control(Method::POST, LOGIN, proof, false).await?;
        if response["trustedDevice"] != true || response["authenticated"] != true {
            return Err(Error::Protocol);
        }
        match self.admit(response).await? {
            Access::Locked => Ok(Access::Locked),
            _ => {
                self.disconnect();
                Err(Error::Protocol)
            }
        }
    }
}
