use crate::{Access, Client, Error, Result, Scope};
use reqwest::{Method, RequestBuilder, Response, Url, header};
use serde_json::Value;
use std::{net::IpAddr, time::Duration};

pub fn endpoint(value: &str, allow_cleartext: bool) -> Result<Url> {
    let url = Url::parse(value.trim()).map_err(|_| Error::InvalidEndpoint)?;
    let host = url.host_str().ok_or(Error::InvalidEndpoint)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
        || value.contains(['\\', '@'])
    {
        return Err(Error::InvalidEndpoint);
    }
    if !allow_cleartext
        && url.scheme() == "http"
        && host != "localhost"
        && !host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    {
        return Err(Error::Unencrypted);
    }
    Ok(url)
}

fn request_timeout(path: &str) -> Duration {
    let path = path.split('?').next().unwrap_or(path);
    let seconds = match path {
        "/bootstrap" | "/runtime/sessions" => 15,
        "/terminal/clipboard" | "/files/binary" | "/local/files/binary" => 660,
        _ if ["/git/", "/transfers/", "/downloads/"]
            .iter()
            .any(|p| path.starts_with(p)) =>
        {
            660
        }
        _ if path.starts_with("/runtime/panes/") => 90,
        _ => 30,
    };
    Duration::from_secs(seconds)
}

impl Client {
    pub(crate) fn url(&self, path: &str) -> Result<Url> {
        let (path, query) = path
            .split_once('?')
            .map_or((path, None), |(p, q)| (p, Some(q)));
        let path = path.strip_prefix('/').ok_or(Error::InvalidRequest)?;
        if path.is_empty()
            || path.split('/').any(|part| {
                part.is_empty()
                    || part == "."
                    || part == ".."
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-.:~".contains(&b))
            })
        {
            return Err(Error::InvalidRequest);
        }
        let mut u = self.endpoint.clone();
        u.set_path(&format!("{}/{path}", qterm_protocol::remote::API));
        u.set_query(query);
        Ok(u)
    }
    pub(crate) fn request(&self, method: Method, path: &str) -> Result<RequestBuilder> {
        let mut req = self
            .client
            .request(method, self.url(path)?)
            .timeout(request_timeout(path))
            .header(header::ORIGIN, self.origin())
            .header("x-qterm-client", &self.client_id);
        let state = self.state.lock().unwrap();
        if !state.key.is_empty() {
            let mut proof =
                header::HeaderValue::from_str(&state.key).map_err(|_| Error::Protocol)?;
            proof.set_sensitive(true);
            req = req.header("x-qterm-access", proof);
        }
        Ok(req)
    }

    pub(crate) async fn checked(
        &self,
        req: RequestBuilder,
        scope: &Scope,
        authenticated: bool,
    ) -> Result<Response> {
        tokio::select! {
            biased;
            _=scope.cancelled()=>Err(Error::Cancelled),
            result=async {
                let response=req.send().await.map_err(|_|Error::Disconnected)?;
                let status=response.status();
                if status.is_success(){return Ok(response)}
                if status.is_redirection(){return Err(Error::Protocol)}
                let error=read_json(response,64*1024).await.unwrap_or_default();
                let code=error["code"].as_str().unwrap_or("unknown");
                if code=="terminalLocked"{self.transition(Access::Locked);return Err(Error::Locked)}
                if status==401&&authenticated{
                    self.transition(if code=="sessionReplaced"{Access::Replaced}else{Access::Expired});
                    return Err(Error::Unauthorized)
                }
                let message=error["message"].as_str().unwrap_or("服务器拒绝请求").chars()
                    .filter(|c|!c.is_control()).take(400).collect();
                Err(Error::Server{status:status.as_u16(),code:code.into(),message})
            }=>result
        }
    }
    pub(crate) async fn exchange(
        &self,
        request: RequestBuilder,
        scope: &Scope,
        authenticated: bool,
    ) -> Result<Value> {
        let response = self.checked(request, scope, authenticated).await?;
        tokio::select! {
            biased;
            _=scope.cancelled()=>Err(Error::Cancelled),
            result=read_json(response,32*1024*1024)=>result,
        }
    }
    pub(crate) async fn control(
        &self,
        method: Method,
        path: &str,
        body: Value,
        authenticated: bool,
    ) -> Result<Value> {
        let mut req = self.request(method, path)?.timeout(Duration::from_secs(25));
        if !body.is_null() {
            req = req.json(&body)
        }
        self.exchange(req, &self.shutdown, authenticated).await
    }

    pub async fn api(&self, method: Method, path: &str, body: Value) -> Result<Value> {
        let scope = self.scope()?;
        if matches!(
            path.split('?').next().unwrap_or(path),
            "/login" | "/logout" | "/auth"
        ) || path.starts_with("/access/")
            || path.starts_with("/terminal-lock")
        {
            return Err(Error::InvalidRequest);
        }
        let mut request = self.request(method, path)?;
        if !body.is_null() {
            request = request.json(&body)
        }
        self.exchange(request, &scope, true).await
    }
    pub async fn save_draft(
        &self,
        scope: &Scope,
        key: &str,
        revision: u64,
        base: Option<&Value>,
        value: &Value,
    ) -> Result<u64> {
        let current = self.scope()?;
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let write = qterm_protocol::drafts::Write::between(revision, base, value);
        let req = self
            .request(Method::PUT, &format!("/runtime/panes/{key}"))?
            .json(&write);
        let response = tokio::select! {
            biased;
            _ = scope.cancelled() => return Err(Error::Cancelled),
            response = self.exchange(req, &current, true) => response?,
        };
        response["revision"]
            .as_u64()
            .filter(|n| Some(*n) == revision.checked_add(1))
            .ok_or(Error::Protocol)
    }

    pub async fn preview_file(&self, path: &str, session: Option<&str>) -> Result<Vec<u8>> {
        let scope = self.scope()?;
        let request = match session {
            Some(id) => self
                .request(Method::POST, "/files/binary")?
                .json(&serde_json::json!({"path":path,"sessionId":id})),
            None => self
                .request(Method::POST, "/local/files/binary")?
                .json(&serde_json::json!({"path":path})),
        };
        let mut response = self.checked(request, &scope, true).await?;
        let limit = qterm_protocol::files::MAX_IMAGE_FILE_BYTES;
        if response.content_length().is_some_and(|n| n > limit) {
            return Err(Error::TooLarge);
        }
        let mut data = Vec::new();
        loop {
            let next = tokio::select! {
                biased;
                _=scope.cancelled()=>return Err(Error::Cancelled),
                part=response.chunk()=>part.map_err(|_|Error::Disconnected)?,
            };
            let Some(part) = next else { break };
            if part.len() > limit as usize - data.len() {
                return Err(Error::TooLarge);
            }
            data.extend_from_slice(&part);
        }
        Ok(data)
    }

    pub async fn prepare_reset(&self, bytes: &[u8]) -> Result<String> {
        if bytes.is_empty() || bytes.len() > 4096 {
            return Err(Error::InvalidRequest);
        }
        let scope = self.scope()?;
        let request = self
            .request(Method::POST, "/vault/reset/prepare")?
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .body(bytes.to_vec());
        let response = self.exchange(request, &scope, true).await?;
        response["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or(Error::Protocol)
    }

    /// Recovery material is bounded and must only be written to a user-selected
    /// new file. A failed save never authorizes the subsequent initialize/reset.
    pub async fn recovery_file(&self, id: &str) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        let scope = self.scope()?;
        let req = self.request(Method::GET, &format!("/vault/recovery/{id}"))?;
        let mut response = self.checked(req, &scope, true).await?;
        let mut data = zeroize::Zeroizing::new(Vec::new());
        loop {
            let part = tokio::select! {
                biased;
                _=scope.cancelled()=>return Err(Error::Cancelled),
                chunk=response.chunk()=>chunk.map_err(|_|Error::Disconnected)?,
            };
            let Some(bytes) = part else { break };
            if data.len() + bytes.len() > 4096 {
                return Err(Error::TooLarge);
            }
            data.extend_from_slice(&bytes);
        }
        if data.is_empty() {
            return Err(Error::Protocol);
        }
        Ok(data)
    }

    pub async fn get(&self, path: &str) -> Result<Value> {
        self.api(Method::GET, path, Value::Null).await
    }
    pub async fn post(&self, path: &str, body: Value) -> Result<Value> {
        self.api(Method::POST, path, body).await
    }
    pub async fn put(&self, path: &str, body: Value) -> Result<Value> {
        self.api(Method::PUT, path, body).await
    }
    pub async fn delete(&self, path: &str) -> Result<Value> {
        self.api(Method::DELETE, path, Value::Null).await
    }
}

async fn read_json(mut response: Response, limit: usize) -> Result<Value> {
    if response.status() == 204 {
        return Ok(Value::Null);
    }
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(Error::TooLarge);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Disconnected)? {
        if chunk.len() > limit - data.len() {
            return Err(Error::TooLarge);
        }
        data.extend_from_slice(&chunk);
    }
    if data.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&data).map_err(|_| Error::Protocol)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn targets_are_origin_bound_and_accept_only_explicit_plain_http() {
        for raw in [
            "ftp://localhost",
            "https://a@b",
            "https://x/path",
            "http://x/?test",
            "https://a:secret@b",
            "https://x#fragment",
        ] {
            assert!(endpoint(raw, true).is_err());
        }
        assert_eq!(
            endpoint("http://example.test", false),
            Err(Error::Unencrypted)
        );
        assert!(endpoint("http://example.test", true).is_ok());
        let c = Client::new("http://[::1]:8080/", false).unwrap();
        for path in [
            "/../x",
            "//evil",
            "/foo%2f..",
            "https://a",
            "/a\\b",
            "/../../credentials",
        ] {
            assert!(c.url(path).is_err())
        }
        assert_eq!(
            c.url("/profiles?test=http://other").unwrap().as_str(),
            "http://[::1]:8080/api/v2/profiles?test=http://other"
        );
        assert!(c.scope().is_err());
        c.transition(Access::Ready);
        let first = c.scope().unwrap();
        c.transition(Access::Locked);
        c.transition(Access::Ready);
        assert!(first.is_cancelled());
        assert!(!c.scope().unwrap().is_cancelled());
    }
}

#[cfg(test)]
mod timeout_tests {
    use super::*;

    #[test]
    fn deadlines_follow_operation_kind_even_with_query_strings() {
        for (path, seconds) in [
            ("/bootstrap", 15),
            ("/runtime/sessions", 15),
            ("/workspace", 30),
            ("/runtime/panes/block:local", 90),
            ("/transfers/upload?task=t", 660),
            ("/git/snapshot", 660),
            ("/files/binary", 660),
            ("/downloads/id", 660),
        ] {
            assert_eq!(
                request_timeout(path),
                Duration::from_secs(seconds),
                "{path}"
            );
        }
    }
}
