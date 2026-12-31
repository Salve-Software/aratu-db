//! A server in the memory of a test, which speaks what `Rest` does.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use aratu::Moment;
use aratu::net::{Method, Request, Response, respond_with};
use serde_json::{Map, Value as Json, json};

type Row = Map<String, Json>;

/// A server for tests, which keeps its rows in memory and answers all requests of the thread. It has any list that is asked
/// for, gives each new row the next number as its `id`, and takes the date from the clock of the app.
#[derive(Clone, Default)]
pub struct TestServer(Rc<RefCell<State>>);

#[derive(Default)]
struct State {
    lists: BTreeMap<String, BTreeMap<String, Row>>,
    last_id: i64,
    last_date: i64,
    requests: Vec<String>,
    bodies: Vec<Json>,
    refusals: Vec<(u16, String)>,
    answered: BTreeMap<String, Response>,
    token: Option<String>,
    renewals: usize,
}

struct Asked<'a> {
    path: &'a str,
    query: BTreeMap<&'a str, &'a str>,
}

impl std::fmt::Debug for TestServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestServer").finish_non_exhaustive()
    }
}

impl TestServer {
    /// Begins to answer. Call it after the app is open, or before with `Headless` in the same thread.
    pub fn start() -> Self {
        let server = Self::default();
        let answering = server.clone();
        respond_with(move |request| Ok(answering.answer_to(request)));
        server
    }

    /// Adds a row, as somebody else would, and returns its `id`.
    pub fn add(&self, list: &str, row: Json) -> String {
        self.0.borrow_mut().insert(list, fields(row))
    }

    /// Changes some fields of a row, as somebody else would.
    pub fn change(&self, list: &str, id: &str, changes: Json) {
        self.0.borrow_mut().update(list, id, fields(changes));
    }

    /// Deletes a row, as somebody else would.
    pub fn delete(&self, list: &str, id: &str) {
        self.0.borrow_mut().delete(list, id);
    }

    /// Returns the rows of a list that are not deleted.
    pub fn rows(&self, list: &str) -> Vec<Json> {
        let state = self.0.borrow();
        let rows = state.lists.get(list).into_iter().flat_map(BTreeMap::values);
        let rows = rows.filter(|row| row["deletedAt"].is_null());
        rows.cloned().map(Json::Object).collect()
    }

    /// Returns the requests since this was last called, as `POST /tasks`.
    pub fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.0.borrow_mut().requests)
    }

    /// Returns what the app sent since this was last called.
    pub fn bodies(&self) -> Vec<Json> {
        std::mem::take(&mut self.0.borrow_mut().bodies)
    }

    /// Answers the next request with an error. Several calls are for several requests.
    pub fn refuse(&self, status: u16, message: &str) {
        let refusal = (status, message.to_owned());
        self.0.borrow_mut().refusals.push(refusal);
    }

    /// Takes only this token from now on. A `POST` to `/auth/refresh` gives another one.
    pub fn require_token(&self, token: &str) {
        self.0.borrow_mut().token = Some(token.to_owned());
    }

    /// Returns how many times a token was renewed.
    pub fn renewals(&self) -> usize {
        self.0.borrow().renewals
    }

    /// Answers a request, for a test that lets some of them get lost: `respond_with(move |request| Ok(server.answer_to(request)))`.
    pub fn answer_to(&self, request: &Request) -> Response {
        self.0.borrow_mut().answer(request)
    }
}

impl State {
    fn answer(&mut self, request: &Request) -> Response {
        let asked = Asked::of(&request.url);
        self.requests
            .push(format!("{} {}", request.method.name(), asked.path));
        let body = serde_json::from_slice::<Json>(&request.body).ok();
        self.bodies.extend(body.clone());
        if !self.refusals.is_empty() {
            let (status, message) = self.refusals.remove(0);
            return answer(status, &json!({ "error": message }));
        }
        if asked.path == "/auth/refresh" {
            return self.renew();
        }
        let header = |name: &str| {
            let mut headers = request.headers.iter();
            headers
                .find(|(own, _)| own == name)
                .map(|(_, value)| value.clone())
        };
        let needed = self.token.as_ref().map(|token| format!("Bearer {token}"));
        if needed.is_some() && header("Authorization") != needed {
            return answer(401, &json!({ "error": "the token has expired" }));
        }
        let id = header("Idempotency-Key");
        if let Some(known) = id.as_ref().and_then(|id| self.answered.get(id)) {
            return known.clone();
        }
        let answer = self.change(request.method, &asked, body);
        if let Some(id) = id {
            self.answered.insert(id, answer.clone());
        }
        answer
    }

    fn change(&mut self, method: Method, asked: &Asked<'_>, body: Option<Json>) -> Response {
        let (list, id) = asked.path.rsplit_once('/').unwrap_or_default();
        let body = body.map(fields).unwrap_or_default();
        match method {
            Method::Get if self.is_there(list, id) => answer(200, &self.row(list, id)),
            Method::Get if !self.lists.contains_key(list) => answer(200, &self.page(asked)),
            Method::Post => {
                let id = self.insert(asked.path, body);
                answer(201, &self.row(asked.path, &id))
            }
            Method::Patch if self.is_there(list, id) => {
                self.update(list, id, body);
                answer(200, &self.row(list, id))
            }
            Method::Delete if self.is_there(list, id) => {
                self.delete(list, id);
                answer(204, &Json::Null)
            }
            _ => answer(404, &json!({ "error": "there is no such row" })),
        }
    }

    fn page(&self, asked: &Asked<'_>) -> Json {
        let number = |name: &str| asked.query.get(name)?.parse::<i64>().ok();
        let since = number("updatedAfter").unwrap_or_default();
        let limit = number("limit").unwrap_or(i64::MAX) as usize;
        let rows = self.lists.get(asked.path);
        let rows = rows.into_iter().flat_map(BTreeMap::values);
        let mut rows: Vec<_> = rows.filter(|row| date_of(row) > since).collect();
        rows.sort_by_key(|row| date_of(row));
        let rows = rows.into_iter().take(limit).cloned();
        Json::Array(rows.map(Json::Object).collect())
    }

    // Two rows never have the same date, as with a server that takes care of it.
    fn next_date(&mut self) -> i64 {
        self.last_date = Moment::now().unix_millis().max(self.last_date + 1);
        self.last_date
    }

    fn insert(&mut self, list: &str, mut row: Row) -> String {
        self.last_id += 1;
        let id = row.get("id").cloned().unwrap_or(self.last_id.into());
        let date = self.next_date();
        row.insert("id".into(), id.clone());
        row.insert("updatedAt".into(), date.into());
        row.insert("deletedAt".into(), Json::Null);
        let id = id.as_str().map_or_else(|| id.to_string(), str::to_owned);
        let rows = self.lists.entry(list.to_owned()).or_default();
        rows.insert(id.clone(), row);
        id
    }

    fn row(&self, list: &str, id: &str) -> Json {
        let row = self.lists.get(list).and_then(|rows| rows.get(id));
        row.cloned().map_or(Json::Null, Json::Object)
    }

    fn is_there(&self, list: &str, id: &str) -> bool {
        let row = self.lists.get(list).and_then(|rows| rows.get(id));
        row.is_some_and(|row| row["deletedAt"].is_null())
    }

    fn update(&mut self, list: &str, id: &str, changes: Row) {
        let date = self.next_date();
        let row = self.lists.get_mut(list).and_then(|rows| rows.get_mut(id));
        let row = row.unwrap_or_else(|| panic!("the server has no {list}/{id}"));
        row.extend(changes);
        row.insert("updatedAt".into(), date.into());
    }

    fn delete(&mut self, list: &str, id: &str) {
        let date = self.next_date();
        let row = self.lists.get_mut(list).and_then(|rows| rows.get_mut(id));
        let row = row.unwrap_or_else(|| panic!("the server has no {list}/{id}"));
        row.retain(|name, _| name == "id");
        row.insert("deletedAt".into(), date.into());
    }

    fn renew(&mut self) -> Response {
        self.renewals += 1;
        let token = format!("token-{}", self.renewals);
        self.token = Some(token.clone());
        let next = format!("refresh-{}", self.renewals);
        answer(200, &json!({ "accessToken": token, "refreshToken": next }))
    }
}

impl<'a> Asked<'a> {
    fn of(address: &'a str) -> Self {
        let (_, rest) = address.split_once("://").unwrap_or(("", address));
        let path = rest.find('/').map_or("", |start| &rest[start..]);
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let query = query.split('&').filter_map(|pair| pair.split_once('='));
        Self {
            path,
            query: query.collect(),
        }
    }
}

fn date_of(row: &Row) -> i64 {
    let date = |name: &str| row.get(name).and_then(Json::as_i64);
    date("deletedAt")
        .or_else(|| date("updatedAt"))
        .unwrap_or_default()
}

fn fields(json: Json) -> Row {
    match json {
        Json::Object(fields) => fields,
        other => panic!("a row is an object, and not {other}"),
    }
}

fn answer(status: u16, body: &Json) -> Response {
    let body = if body.is_null() {
        Vec::new()
    } else {
        body.to_string().into_bytes()
    };
    Response {
        status,
        body,
        ..Response::default()
    }
}
