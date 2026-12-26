//! The device key is unique to one desktop profile and one canonical server origin.
pub const TRUST_TTL: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
pub const ENROLL_HEADER: &str = "x-qterm-device-key";
pub const KEEP_HEADER: &str = "x-qterm-keep-device";
pub const CHALLENGE: &str = "/access/device/challenge";
pub const LOGIN: &str = "/access/device/login";

/// Bind a fresh challenge to the login operation, the server and this client instance.
pub fn proof_message(origin: &str, client: &str, challenge: &str) -> String {
    format!("Qterm device login v1\n{origin}\n{client}\n{challenge}")
}
