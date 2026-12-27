//! Store results only, never credentials or document contents. The runtime
//! mutex serializes the lookup, revision check, commit and receipt insertion.
use crate::error::{ApiError, Result};
use axum::http::StatusCode;
use ring::digest::{self, SHA256};
use serde_json::Value;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use uuid::Uuid;

const MAX_ENTRIES: usize = 512;
const TTL: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Receipts(VecDeque<(Instant, Operation, Value)>);

pub struct Operation {
    id: Uuid,
    owner: digest::Digest,
    resource: String,
    content: digest::Digest,
}

impl Operation {
    pub fn parse(owner: &str, resource: &str, input: &mut Value) -> Result<Self> {
        let id = input
            .as_object_mut()
            .and_then(|obj| obj.remove("operationId"))
            .and_then(|value| Uuid::parse_str(value.as_str()?).ok())
            .ok_or_else(ApiError::invalid)?;
        let content = digest::digest(
            &SHA256,
            &serde_json::to_vec(input).map_err(|_| ApiError::invalid())?,
        );
        Ok(Self {
            id,
            owner: digest::digest(&SHA256, owner.as_bytes()),
            resource: resource.into(),
            content,
        })
    }
}

impl Receipts {
    pub fn lookup(&mut self, op: &Operation) -> Result<Option<Value>> {
        while self
            .0
            .front()
            .is_some_and(|(when, ..)| when.elapsed() >= TTL)
        {
            self.0.pop_front();
        }
        for (_, prior, response) in self.0.iter().rev() {
            if prior.id == op.id
                && prior.resource == op.resource
                && prior.owner.as_ref() == op.owner.as_ref()
            {
                if prior.content.as_ref() != op.content.as_ref() {
                    return Err(ApiError::new(
                        StatusCode::CONFLICT,
                        "operationMismatch",
                        "保存操作已用于不同内容",
                    ));
                }
                return Ok(Some(response.clone()));
            }
        }
        Ok(None)
    }
    pub fn store(&mut self, op: Operation, response: Value) -> Value {
        if self.0.len() == MAX_ENTRIES {
            self.0.pop_front();
        }
        self.0.push_back((Instant::now(), op, response.clone()));
        response
    }
}
