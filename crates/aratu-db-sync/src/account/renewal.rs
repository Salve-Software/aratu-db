//! How a token is sent, and where the server gives another one.

use serde_json::{Value as Json, json};

use super::Tokens;
use crate::SyncError;
use crate::client::Client;

/// The tokens of OAuth 2, which the app got as its user signed in. Each request has the first one, and it is renewed when
/// the server no longer takes it.
#[derive(Clone, Debug)]
pub struct OAuth2 {
    header: String,
    scheme: String,
    renewal: Option<Renewal>,
}

#[derive(Clone, Debug)]
struct Renewal {
    path: String,
    client: Option<String>,
    request: String,
    access: String,
    refresh: String,
}

impl OAuth2 {
    /// Renews the token by a `POST` to this path with `{"refreshToken": "…"}`. The answer has an `accessToken` and maybe
    /// another `refreshToken`.
    pub fn new(path: &str) -> Self {
        Self {
            renewal: Some(Renewal {
                path: path.to_owned(),
                client: None,
                request: "refreshToken".to_owned(),
                access: "accessToken".to_owned(),
                refresh: "refreshToken".to_owned(),
            }),
            ..Self::without_renewal()
        }
    }

    /// Renews the token as RFC 6749 says, by a form with `grant_type=refresh_token` and the id of the app.
    pub fn standard(path: &str, client_id: &str) -> Self {
        Self {
            renewal: Some(Renewal {
                path: path.to_owned(),
                client: Some(client_id.to_owned()),
                request: "refresh_token".to_owned(),
                access: "access_token".to_owned(),
                refresh: "refresh_token".to_owned(),
            }),
            ..Self::without_renewal()
        }
    }

    /// Takes a token that lasts until the user signs out.
    pub fn without_renewal() -> Self {
        Self {
            header: "Authorization".to_owned(),
            scheme: "Bearer".to_owned(),
            renewal: None,
        }
    }

    /// Sends the token in this header, after this word: `Authorization` and `Bearer` if nothing else is said. Without a word
    /// the header is the token alone.
    pub fn header(mut self, name: &str, scheme: &str) -> Self {
        name.clone_into(&mut self.header);
        scheme.clone_into(&mut self.scheme);
        self
    }

    /// The name of the token in the request for another one, as `refresh` for `{"refresh": "…"}`.
    pub fn request(mut self, refresh: &str) -> Self {
        if let Some(renewal) = &mut self.renewal {
            refresh.clone_into(&mut renewal.request);
        }
        self
    }

    /// Where the tokens are in the answer, as `data.access` for `{"data": {"access": "…"}}`.
    pub fn answer(mut self, access: &str, refresh: &str) -> Self {
        if let Some(renewal) = &mut self.renewal {
            access.clone_into(&mut renewal.access);
            refresh.clone_into(&mut renewal.refresh);
        }
        self
    }

    pub(super) fn header_with(&self, token: &str) -> (String, String) {
        let space = if self.scheme.is_empty() { "" } else { " " };
        (
            self.header.clone(),
            format!("{}{space}{token}", self.scheme),
        )
    }

    pub(super) async fn renew(&self, client: &Client, known: &Tokens) -> Result<Tokens, SyncError> {
        let (Some(renewal), Some(refresh)) = (&self.renewal, &known.refresh) else {
            return Err(SyncError::Refused {
                status: 401,
                message: String::new(),
            });
        };
        let request = client.post(&renewal.path).unsigned();
        let request = match &renewal.client {
            Some(client_id) => request.form([
                ("grant_type", "refresh_token"),
                (&renewal.request, refresh),
                ("client_id", client_id),
            ]),
            None => request.json(&json!({ (&renewal.request): refresh }))?,
        };
        let (access, next) = (renewal.access.clone(), renewal.refresh.clone());
        let found = request.read(move |answer: Json| (at(&answer, &access), at(&answer, &next)));
        let (access, next) = found.await?;
        let missing = || SyncError::Answer("there is no new token in it".to_owned());
        Ok(Tokens {
            access: access.ok_or_else(missing)?,
            refresh: next.or_else(|| known.refresh.clone()),
            user: known.user.clone(),
        })
    }
}

// `$.` is how `react-native-salve-db` begins such a path.
fn at(json: &Json, path: &str) -> Option<String> {
    let path = path.strip_prefix("$.").unwrap_or(path);
    let found = path
        .split('.')
        .try_fold(json, |json, name| json.get(name))?;
    found.as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_sent_as_the_server_wants_it() {
        let sent = |oauth: OAuth2| oauth.header_with("abc");
        let bearer = ("Authorization".to_owned(), "Bearer abc".to_owned());
        assert_eq!(sent(OAuth2::new("/refresh")), bearer);
        let alone = ("X-Token".to_owned(), "abc".to_owned());
        assert_eq!(sent(OAuth2::without_renewal().header("X-Token", "")), alone);
    }

    #[test]
    fn a_token_is_found_by_its_path() {
        let answer = json!({ "data": { "access": "abc" }, "refreshToken": "def" });
        assert_eq!(at(&answer, "data.access").as_deref(), Some("abc"));
        assert_eq!(at(&answer, "$.refreshToken").as_deref(), Some("def"));
        assert_eq!(at(&answer, "data.refresh"), None);
    }
}
