//! Route presentation is independent of whether the SSH connection lives here
//! or at the selected API server. Every confirmation identifies a single hop.
use crate::Challenge;
use qterm_core::domain::session::{RouteNodeMetadata, RouteStage};
use serde_json::Value;

pub(crate) fn stage_label(stage: RouteStage) -> &'static str {
    match stage {
        RouteStage::Connect => "连接",
        RouteStage::VerifyHostKey => "验证主机密钥",
        RouteStage::Authenticate => "身份认证",
        RouteStage::OpenTunnel => "建立隧道",
        RouteStage::StartSession => "启动会话",
    }
}

pub(crate) fn remote_stage(stage: &str) -> &'static str {
    stage_label(match stage {
        "verifyHostKey" => RouteStage::VerifyHostKey,
        "authenticate" => RouteStage::Authenticate,
        "openTunnel" => RouteStage::OpenTunnel,
        "startSession" => RouteStage::StartSession,
        _ => RouteStage::Connect,
    })
}

fn unsafe_character(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn label(index: usize, total: usize, name: &str, host: &str, port: u16) -> String {
    let name = name.replace(unsafe_character, " ");
    let address = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let role = if index + 1 == total {
        "目标"
    } else {
        "跳板"
    };
    format!("{}/{total}  {role}  {address}  {name}", index + 1)
}

pub(crate) fn local_node(node: &RouteNodeMetadata) -> String {
    label(
        node.index,
        node.total,
        &node.name,
        node.endpoint.host(),
        node.endpoint.port(),
    )
}

pub(crate) fn remote_node(node: &Value) -> Option<String> {
    let index = usize::try_from(node["index"].as_u64()?).ok()?;
    let total = usize::try_from(node["total"].as_u64()?).ok()?;
    let name = node["name"].as_str()?;
    let host = node["host"].as_str()?;
    let port = u16::try_from(node["port"].as_u64()?).ok()?;
    if index >= total || port == 0 || host.trim().is_empty() || host.contains(unsafe_character) {
        return None;
    }
    let role = if index + 1 == total { "target" } else { "jump" };
    if node["role"].as_str()? != role {
        return None;
    }
    Some(label(index, total, name, host, port))
}

pub(crate) fn challenge(event: &Value) -> Option<Challenge> {
    let algorithm = event["algorithm"].as_str()?;
    let fingerprint = event["fingerprint"].as_str()?;
    if algorithm.is_empty()
        || !algorithm.bytes().all(|b| b.is_ascii_graphic())
        || !fingerprint.strip_prefix("SHA256:").is_some_and(|s| {
            s.len() == 43
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        })
    {
        return None;
    }
    Some(Challenge {
        nonce: uuid::Uuid::new_v4(),
        host: remote_node(&event["node"])?,
        algorithm: algorithm.to_owned(),
        fingerprint: fingerprint.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identity_includes_hop_number_role_and_unambiguous_address() {
        let mut n =
            json!({"index":0,"total":2,"name":"Gateway\n1","host":"::1","port":2202,"role":"jump"});
        assert_eq!(remote_node(&n).unwrap(), "1/2  跳板  [::1]:2202  Gateway 1");
        n["index"] = json!(1);
        assert_eq!(remote_node(&n), None);
        n["role"] = json!("target");
        assert!(remote_node(&n).unwrap().starts_with("2/2  目标"));
        n["host"] = json!("ab\u{202e}cd");
        assert_eq!(remote_node(&n), None);
    }

    #[test]
    fn never_offer_to_trust_incomplete_remote_identity() {
        let event = json!({
            "node":{"index":0,"total":1,"name":"Host","host":"localhost","port":22,"role":"target"},
            "algorithm":"ssh-ed25519","fingerprint":format!("SHA256:{}", "a".repeat(43))
        });
        assert!(challenge(&event).is_some());
        for (pointer, value) in [
            ("/fingerprint", json!("SHA256:short")),
            ("/algorithm", json!("")),
            ("/node/host", Value::Null),
            ("/node/port", json!(65536)),
            ("/node/role", json!("jump")),
            ("/node/index", json!(u64::MAX)),
        ] {
            let mut invalid = event.clone();
            *invalid.pointer_mut(pointer).unwrap() = value;
            assert!(challenge(&invalid).is_none());
        }
    }
}
