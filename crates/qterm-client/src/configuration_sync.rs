use crate::{Client, Error, Result, Scope};
use qterm_protocol::configuration_sync::*;
use reqwest::Method;
use serde::{Serialize, de::DeserializeOwned};

impl Client {
    pub fn sync_available(&self) -> bool {
        self.access() == crate::Access::Ready && crate::endpoint(&self.origin(), false).is_ok()
    }
    async fn sync_request<T: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        input: &T,
        scope: &Scope,
    ) -> Result<R> {
        crate::endpoint(&self.origin(), false)?;
        if scope.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let request = self.request(Method::POST, path)?.json(input);
        let value = self.exchange(request, scope, true).await?;
        serde_json::from_value(value).map_err(|_| Error::Protocol)
    }
    pub async fn sync_authorize(&self, input: &Authorize, scope: &Scope) -> Result<Authorized> {
        self.sync_request(AUTHORIZE, input, scope).await
    }
    pub async fn sync_preview(&self, input: &Preview, scope: &Scope) -> Result<()> {
        self.sync_request(PREVIEW, input, scope).await
    }
    pub async fn sync_commit(&self, input: Commit, scope: &Scope) -> Result<Applied> {
        self.cache.lock().unwrap().uncertain();
        self.sync_request(COMMIT, &input, scope).await
    }
    pub async fn sync_cancel(&self, ticket: Ticket, scope: &Scope) -> Result<()> {
        self.sync_request(CANCEL, &ticket, scope).await
    }
    pub async fn sync_result(&self, operation: &str, scope: &Scope) -> Result<Option<Receipt>> {
        self.sync_request(
            RESULT,
            &Ticket {
                operation: operation.into(),
            },
            scope,
        )
        .await
    }
}
