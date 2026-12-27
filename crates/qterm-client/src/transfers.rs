//! API uploads stream from a caller-selected file. A one-use download ticket
//! is never passed to the system browser or combined with another origin.
use crate::{Client, Error, Method, Result, Scope};
use futures_util::TryStreamExt;
use reqwest::{
    Body,
    multipart::{Form, Part},
};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::timeout,
};
use tokio_util::io::ReaderStream;

pub type Progress = Arc<dyn Fn(u64, u64) + Send + Sync>;
pub struct Transfer<'a> {
    pub session: &'a str,
    pub path: &'a str,
    pub cancel: &'a Scope,
    pub progress: Progress,
}
const MAX_DOWNLOAD: u64 = 128 * 1024 * 1024;

impl Client {
    async fn while_transferring<T>(
        self: &Arc<Self>,
        id: &str,
        cancel: &Scope,
        report_progress: Option<&Progress>,
        scope: &Scope,
        job: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        let mut subscription = if report_progress.is_some() {
            Some(self.event_hub()?.transfer(id)?)
        } else {
            None
        };
        tokio::pin!(job);
        let updates = async {
            let (Some(progress), Some(watcher)) = (report_progress, &mut subscription) else {
                return std::future::pending::<()>().await;
            };
            while let Ok(notice) = watcher.next().await {
                if let qterm_protocol::events::Event::TransferProgress {
                    transferred_bytes,
                    received_bytes,
                    total_bytes,
                    ..
                } = &notice.event
                {
                    progress((*transferred_bytes).max(*received_bytes), *total_bytes);
                }
            }
        };
        tokio::select! {
            biased;
            _=scope.cancelled()=>Err(Error::Cancelled),
            _=cancel.cancelled()=>{
                // The server records even an early cancellation, so the
                // multipart handler cannot publish a partial file later.
                let _=timeout(Duration::from_secs(4),self.post(&format!("/transfers/{id}/cancel"),json!(null))).await;
                Err(Error::Cancelled)
            }
            value=&mut job=>value,
            _=updates=>Err(Error::Cancelled),
        }
    }
    /// A clipboard upload submits all regular files as one cancellable batch.
    /// Neither the local basename nor a local directory ever goes on the wire.
    pub async fn stage_clipboard(
        self: &Arc<Self>,
        op: &Transfer<'_>,
        files: Vec<(File, String)>,
    ) -> Result<Vec<String>> {
        let scope = self.scope()?;
        if files.is_empty() || files.len() > 128 {
            return Err(Error::InvalidRequest);
        }
        let count = files.len();
        let mut sources = Vec::with_capacity(count);
        let mut total = 0u64;
        for (file, extension) in files {
            if op.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let meta = file.metadata().await.map_err(|_| Error::InvalidRequest)?;
            if !meta.is_file()
                || extension.len() > 16
                || !extension.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                return Err(Error::InvalidRequest);
            }
            total = total
                .checked_add(meta.len())
                .filter(|n| *n <= MAX_DOWNLOAD)
                .ok_or(Error::TooLarge)?;
            let name = if extension.is_empty() {
                "file".into()
            } else {
                format!("file.{extension}")
            };
            sources.push((file, meta.len(), name));
        }
        // Older servers only report bytes after the multipart body is received.
        // Count file bytes as the transport consumes them, excluding MIME headers.
        (op.progress)(0, total);
        let mut form = Form::new();
        let mut offset = 0;
        for (file, len, name) in sources {
            let mut sent = offset;
            offset += len;
            let progress = op.progress.clone();
            let stream =
                ReaderStream::with_capacity(file.take(len), 64 * 1024).inspect_ok(move |chunk| {
                    sent += chunk.len() as u64;
                    progress(sent, total);
                });
            form = form.part(
                "file",
                Part::stream_with_length(Body::wrap_stream(stream), len).file_name(name),
            );
        }
        let task = uuid::Uuid::new_v4().to_string();
        let request = self
            .request(Method::POST, "/terminal/clipboard")?
            .query(&[("sessionId", op.session), ("taskId", task.as_str())])
            .multipart(form);
        let mut response = self
            .while_transferring(
                &task,
                op.cancel,
                None,
                &scope,
                self.exchange(request, &scope, true),
            )
            .await?;
        let paths: Vec<String> =
            serde_json::from_value(response["remotePaths"].take()).map_err(|_| Error::Protocol)?;
        if paths.len() != count
            || paths
                .iter()
                .any(|p| p.is_empty() || p.len() > 16384 || p.chars().any(char::is_control))
        {
            return Err(Error::Protocol);
        }
        Ok(paths)
    }

    pub async fn upload_entry(
        self: &Arc<Self>,
        op: &Transfer<'_>,
        relative: &str,
        file: Option<File>,
    ) -> Result<u64> {
        let scope = self.scope()?;
        if op.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let task = uuid::Uuid::new_v4().to_string();
        let (field, len, dir) = match file {
            Some(f) => {
                let m = f.metadata().await.map_err(|_| Error::InvalidRequest)?;
                if !m.is_file() {
                    return Err(Error::InvalidRequest);
                }
                let len = m.len();
                let body = Body::wrap_stream(ReaderStream::new(f.take(len)));
                (Part::stream_with_length(body, len), len, false)
            }
            None => (Part::bytes(Vec::new()), 0, true),
        };
        let req = self
            .request(Method::POST, "/transfers/upload")?
            .query(&[
                ("sessionId", op.session),
                ("path", op.path),
                ("taskId", task.as_str()),
                ("relativePath", relative),
                ("directory", if dir { "true" } else { "false" }),
            ])
            .multipart(Form::new().part("file", field.file_name("data")));
        let outcome = self
            .while_transferring(
                &task,
                op.cancel,
                Some(&op.progress),
                &scope,
                self.exchange(req, &scope, true),
            )
            .await?;
        if outcome["completed"] != true || outcome["bytes"].as_u64() != Some(len) {
            return Err(Error::Protocol);
        }
        (op.progress)(len, len);
        Ok(len)
    }

    pub async fn download_to(
        self: &Arc<Self>,
        op: &Transfer<'_>,
        directory: bool,
        target: &mut (impl AsyncWrite + Unpin),
    ) -> Result<u64> {
        let scope = self.scope()?;
        if op.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let task = uuid::Uuid::new_v4().to_string();
        let request = self.post(
            "/transfers/download",
            json!({"sessionId":op.session,"taskId":task,"path":op.path,"directory":directory}),
        );
        let ticket = self
            .while_transferring(&task, op.cancel, Some(&op.progress), &scope, request)
            .await?;
        let id = ticket["id"].as_str().ok_or(Error::Protocol)?;
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(Error::Protocol);
        }
        tokio::select! {
            biased;
            _=scope.cancelled()=>Err(Error::Cancelled),
            _=op.cancel.cancelled()=>Err(Error::Cancelled),
            result=async{
                let req=self.request(Method::GET,&format!("/downloads/{id}"))?;
                let mut response=self.checked(req,&scope,true).await?;
                let size=response.content_length().ok_or(Error::Protocol)?;
                if size>MAX_DOWNLOAD{return Err(Error::TooLarge)}
                let mut written=0;
                while let Some(bytes)=response.chunk().await.map_err(|_|Error::Disconnected)?{
                    written+=bytes.len() as u64;
                    if written>size{return Err(Error::Protocol)}
                    target.write_all(&bytes).await.map_err(|_|Error::LocalFile)?;
                    (op.progress)(written,size);
                }
                if written!=size{return Err(Error::Disconnected)}
                target.flush().await.map_err(|_|Error::LocalFile)?;
                Ok(written)
            }=>result,
        }
    }
}
