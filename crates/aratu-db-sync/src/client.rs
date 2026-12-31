//! Requests to the server of a sync.

mod date;
mod message;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu::net::{Method, Request, Response};
use aratu::{Moment, background, fetch, is_online, net, sleep, untrack};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::SyncError;
use crate::account::{Account, Token};

const PAUSES: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
const LONGEST_PAUSE: Duration = Duration::from_secs(20);
const UNAUTHORIZED: u16 = 401;

/// Sends requests to the server that an app syncs with. Each has its address, its headers and the token of the user, and is
/// tried again if it does not arrive.
#[derive(Clone)]
pub struct Client(Rc<Connection>);

struct Connection {
    address: String,
    headers: Vec<(String, String)>,
    timeout: Duration,
    account: Option<Account>,
    millis_ahead: Cell<i64>,
}

/// A request that is not sent yet.
#[must_use = "nothing is sent before `send` or `read` is awaited"]
pub struct Call {
    client: Client,
    request: Request,
    is_signed: bool,
}

impl Client {
    pub(crate) fn new(
        address: String,
        headers: Vec<(String, String)>,
        timeout: Duration,
        account: Option<Account>,
    ) -> Self {
        Self(Rc::new(Connection {
            address: address.trim_end_matches('/').to_owned(),
            headers,
            timeout,
            account,
            millis_ahead: Cell::new(0),
        }))
    }

    /// The phone does not answer it with what it kept of an earlier answer.
    pub fn get(&self, path: &str) -> Call {
        self.call(Method::Get, path)
            .header("Cache-Control", "no-cache")
    }

    pub fn post(&self, path: &str) -> Call {
        self.call(Method::Post, path)
    }

    pub fn put(&self, path: &str) -> Call {
        self.call(Method::Put, path)
    }

    pub fn patch(&self, path: &str) -> Call {
        self.call(Method::Patch, path)
    }

    pub fn delete(&self, path: &str) -> Call {
        self.call(Method::Delete, path)
    }

    fn call(&self, method: Method, path: &str) -> Call {
        let slash = if path.starts_with('/') { "" } else { "/" };
        let address = format!("{}{slash}{path}", self.0.address);
        let mut request = Request::new(method, address).timeout(self.0.timeout);
        request.headers.extend(self.0.headers.iter().cloned());
        Call {
            client: self.clone(),
            request,
            is_signed: true,
        }
    }

    pub(crate) fn account(&self) -> Option<&Account> {
        self.0.account.as_ref()
    }

    pub(crate) fn millis_ahead(&self) -> i64 {
        self.0.millis_ahead.get()
    }

    // The header has whole seconds, so a small difference tells nothing.
    fn note_time(&self, response: &Response) {
        let sent = response.header("Date").and_then(date::read);
        if let Some(there) = sent {
            let ahead = there.unix_millis() - Moment::now().unix_millis();
            self.0
                .millis_ahead
                .set(if ahead.abs() < 2_000 { 0 } else { ahead });
        }
    }
}

impl Call {
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.request = self.request.header(name, value);
        self
    }

    /// Adds parameters to the address, whatever is in them.
    pub fn query<const N: usize>(mut self, parameters: [(&str, &str); N]) -> Self {
        self.request = self.request.query(parameters);
        self
    }

    /// Sends a value as JSON.
    pub fn json(mut self, value: &impl Serialize) -> Result<Self, SyncError> {
        let request = self.request.json(value);
        self.request = request.map_err(|error| SyncError::Request(error.to_string()))?;
        Ok(self)
    }

    pub(crate) fn form<const N: usize>(mut self, fields: [(&str, &str); N]) -> Self {
        self.request = self.request.form(fields);
        self
    }

    pub(crate) fn unsigned(mut self) -> Self {
        self.is_signed = false;
        self
    }

    /// Sends it, and does not look at what the server answers but for an error.
    pub async fn send(self) -> Result<(), SyncError> {
        self.response().await.map(drop)
    }

    /// Reads the JSON of the answer, and hands it to `read`. Both happens on another thread, so a long answer does not hold up
    /// the screen.
    pub async fn read<T, R>(
        self,
        read: impl FnOnce(T) -> R + Send + 'static,
    ) -> Result<R, SyncError>
    where
        T: DeserializeOwned,
        R: Send + 'static,
    {
        self.read_bytes(|bytes| {
            let answer = serde_json::from_slice(bytes);
            let answer = answer.map_err(|error| SyncError::Answer(error.to_string()))?;
            Ok(read(answer))
        })
        .await
    }

    pub(crate) async fn read_bytes<R: Send + 'static>(
        self,
        read: impl FnOnce(&[u8]) -> Result<R, SyncError> + Send + 'static,
    ) -> Result<R, SyncError> {
        let response = self.response().await?;
        background(move || read(&response.body)).await
    }

    async fn response(self) -> Result<Response, SyncError> {
        let mut pauses = PAUSES.into_iter();
        let mut has_new_token = false;
        loop {
            let (request, token) = self.signed()?;
            let failure = match fetch(request).await {
                Ok(response) if response.is_ok() => {
                    self.client.note_time(&response);
                    return Ok(response);
                }
                Ok(response) if response.status == UNAUTHORIZED && !has_new_token => {
                    let Some((account, token)) = self.client.account().zip(token) else {
                        return Err(self.refused(&response));
                    };
                    Box::pin(account.renew(&self.client, &token)).await?;
                    has_new_token = true;
                    continue;
                }
                Ok(response) => {
                    self.client.note_time(&response);
                    let refused = self.refused(&response);
                    let Some(pause) = pause_after(&response) else {
                        return Err(refused);
                    };
                    (refused, pause)
                }
                Err(error) => (failed(&error), Duration::ZERO),
            };
            let (error, asked) = failure;
            let is_lost = !untrack(is_online) || matches!(error, SyncError::Request(_));
            match pauses.next() {
                Some(pause) if !is_lost && asked <= LONGEST_PAUSE => sleep(pause.max(asked)).await,
                _ => return Err(error),
            }
        }
    }

    fn signed(&self) -> Result<(Request, Option<Token>), SyncError> {
        let request = self.request.clone();
        let account = self.client.account().filter(|_| self.is_signed);
        let Some(account) = account else {
            return Ok((request, None));
        };
        let token = account.token().ok_or(SyncError::SignedOut)?;
        let (name, value) = account.header(&token.text);
        Ok((request.header(name, value), Some(token)))
    }

    fn refused(&self, response: &Response) -> SyncError {
        let message = message::of(&response.body);
        let account = self.client.account();
        let message = account.map_or_else(
            || message.clone(),
            |account| account.without_tokens(&message),
        );
        SyncError::Refused {
            status: response.status,
            message,
        }
    }
}

// A server that has too much to do, or that is started again, may answer soon. All other errors stay the same.
fn pause_after(response: &Response) -> Option<Duration> {
    let is_for_now = matches!(response.status, 408 | 425 | 429 | 500 | 502 | 503 | 504);
    let asked = response
        .header("Retry-After")
        .and_then(|seconds| seconds.parse().ok());
    is_for_now.then(|| asked.map_or(Duration::ZERO, Duration::from_secs))
}

fn failed(error: &net::Error) -> SyncError {
    match error {
        net::Error::TimedOut => SyncError::TimedOut,
        net::Error::Unreachable => SyncError::Unreachable,
        net::Error::InvalidUrl(_) | net::Error::Untrusted | net::Error::Unsupported => {
            SyncError::Request(error.to_string())
        }
        net::Error::Status(_) | net::Error::Json(_) | net::Error::Other(_) => {
            SyncError::Unreachable
        }
    }
}
