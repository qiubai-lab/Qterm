use base64::{Engine, engine::general_purpose::STANDARD};
use percent_encoding::percent_decode_str;
use url::Url;

use crate::Effect;

pub(crate) fn osc_body(data: &[u8]) -> Option<(&str, &'static str)> {
    let (body, end) = if let Some(body) = data.strip_suffix(b"\x07") {
        (body, "\x07")
    } else {
        let body = data
            .strip_suffix(b"\x1b\\")
            .or_else(|| data.strip_suffix(b"\xc2\x9c"))?;
        (body, "\x1b\\")
    };
    Some((std::str::from_utf8(body).ok()?, end))
}

pub(crate) fn osc_effect(body: &str) -> Option<Effect> {
    let (code, payload) = body.split_once(';')?;
    match code {
        "7" if payload.len() <= 16384 => {
            let url = Url::parse(payload).ok()?;
            if url.scheme() != "file" {
                return None;
            }
            let decoded = percent_decode_str(url.path()).decode_utf8().ok()?;
            let path = if matches!(
                decoded.as_bytes(),
                [b'/', b'a'..=b'z' | b'A'..=b'Z', b':', b'/', ..]
            ) {
                &decoded[1..]
            } else {
                &decoded
            };
            (!path.is_empty() && path.len() <= 4096 && !path.contains('\0'))
                .then(|| Effect::Cwd(path.to_owned()))
        }
        "52" => {
            let (target, value) = payload.split_once(';')?;
            if !matches!(target, "" | "c") || value.len() > 4 * (1024usize * 1024).div_ceil(3) {
                return None;
            }
            let text = STANDARD.decode(value).ok()?;
            if text.len() > 1024 * 1024 {
                return None;
            }
            Some(Effect::Clipboard(String::from_utf8(text).ok()?))
        }
        "9" | "777" if code.len() + 1 + payload.encode_utf16().take(8193).count() <= 8192 => {
            let body = if code == "777" {
                let (title, text) = payload.strip_prefix("notify;")?.split_once(';')?;
                [notification_part(title, 128), notification_part(text, 4096)]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("：")
            } else {
                let first = payload.split(';').next()?;
                if !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                notification_part(payload, 4096)
            };
            (!body.is_empty()).then_some(Effect::Attention(body))
        }
        _ => None,
    }
}

fn hidden_control(c: char) -> bool {
    c.is_control() || matches!(c,'\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn notification_part(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !hidden_control(*c))
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn http_link(raw: &str) -> Option<String> {
    let (scheme, target) = raw.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || target.starts_with('/')
        || raw.len() > 8192
        || raw
            .chars()
            .any(|c| hidden_control(c) || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then(|| raw.to_owned())
}
