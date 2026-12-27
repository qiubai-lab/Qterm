use crate::{Client, Error, Result, Scope};
use futures_util::{SinkExt, StreamExt};
use reqwest::{cookie::CookieStore, header};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

pub(crate) struct Socket {
    stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    scope: Scope,
}

impl Client {
    pub(crate) fn proof(&self) -> Value {
        let state = self.state.lock().unwrap();
        json!({"clientId":self.client_id,"accessKey":state.key.as_str()})
    }
    pub(crate) async fn socket(
        &self,
        path: &str,
        mut handshake: Value,
        scope: Scope,
    ) -> Result<Socket> {
        let mut url = self.url(path)?;
        let mut cookie = self.jar.cookies(&url).ok_or(Error::Unauthorized)?;
        cookie.set_sensitive(true);
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme).map_err(|_| Error::InvalidEndpoint)?;
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|_| Error::InvalidRequest)?;
        request.headers_mut().insert(header::COOKIE, cookie);
        request.headers_mut().insert(
            header::ORIGIN,
            self.origin().parse().map_err(|_| Error::InvalidEndpoint)?,
        );
        request.headers_mut().insert(
            header::USER_AGENT,
            self.identity.parse().map_err(|_| Error::InvalidRequest)?,
        );
        let config = WebSocketConfig::default()
            .max_message_size(Some(2 * 1024 * 1024))
            .max_frame_size(Some(2 * 1024 * 1024));
        let connect = connect_async_with_config(request, Some(config), true);
        let (stream, _) = tokio::select! {
            biased;
            _=scope.cancelled()=>return Err(Error::Cancelled),
            result=timeout(Duration::from_secs(10),connect)=>result.map_err(|_|Error::Disconnected)?.map_err(|error|match error{
                tokio_tungstenite::tungstenite::Error::Http(response) if response.status()==401=>Error::Unauthorized,
                tokio_tungstenite::tungstenite::Error::Http(response) if response.status()==423=>Error::Locked,
                tokio_tungstenite::tungstenite::Error::Http(response) if response.status()==429=>{
                    let seconds=response.headers().get(header::RETRY_AFTER)
                        .and_then(|v|v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(1).clamp(1,15);
                    Error::Busy(Duration::from_secs(seconds))
                }
                _=>Error::Disconnected
            })?,
        };
        for (key, value) in self.proof().as_object().unwrap() {
            handshake[key] = value.clone();
        }
        let mut socket = Socket { stream, scope };
        socket.json(handshake).await?;
        Ok(socket)
    }
}

impl Socket {
    pub async fn json(&mut self, value: Value) -> Result<()> {
        self.send(Message::Text(value.to_string().into())).await
    }
    // receive() races user input in the viewer. Mark bytes credited as soon
    // as the frame enters the sink so cancelling a flush cannot double-send.
    pub async fn credit(&mut self, bytes: &mut usize) -> Result<()> {
        let flush = async {
            if *bytes != 0 {
                let msg = json!({"type":"ack","bytes":*bytes});
                self.stream
                    .feed(Message::Text(msg.to_string().into()))
                    .await?;
                *bytes = 0;
            }
            self.stream.flush().await
        };
        tokio::select! {
            biased;
            _ = self.scope.cancelled() => Err(Error::Cancelled),
            result = timeout(Duration::from_secs(12),flush) => result.map_err(|_|Error::Disconnected)?.map_err(|_|Error::Disconnected)
        }
    }
    pub async fn send(&mut self, message: Message) -> Result<()> {
        tokio::select! {
            biased;
            _=self.scope.cancelled()=>Err(Error::Cancelled),
            sent=timeout(Duration::from_secs(12),self.stream.send(message))=>sent.map_err(|_|Error::Disconnected)?.map_err(|_|Error::Disconnected)
        }
    }
    pub async fn receive(&mut self) -> Result<Message> {
        loop {
            let message = tokio::select! {
                biased;
                _=self.scope.cancelled()=>return Err(Error::Cancelled),
                item=timeout(Duration::from_secs(qterm_protocol::remote::IDLE_SECS + 5),self.stream.next())=>item.map_err(|_|Error::Disconnected)?.ok_or(Error::Disconnected)?.map_err(|_|Error::Disconnected)?,
            };
            match message {
                Message::Close(_) => return Err(Error::Disconnected),
                Message::Ping(_) => {
                    self.stream.flush().await.map_err(|_| Error::Disconnected)?;
                }
                Message::Pong(_) => {}
                _ => return Ok(message),
            }
        }
    }
    pub async fn value(&mut self) -> Result<Value> {
        let Message::Text(value) = self.receive().await? else {
            return Err(Error::Protocol);
        };
        serde_json::from_str(&value).map_err(|_| Error::Protocol)
    }
}

#[cfg(test)]
impl Socket {
    pub(crate) async fn raw(stream: TcpStream) -> Self {
        let stream = WebSocketStream::from_raw_socket(
            MaybeTlsStream::Plain(stream),
            tokio_tungstenite::tungstenite::protocol::Role::Client,
            None,
        )
        .await;
        Self {
            stream,
            scope: Scope::new(),
        }
    }
}
