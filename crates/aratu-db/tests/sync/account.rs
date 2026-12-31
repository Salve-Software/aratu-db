use std::cell::RefCell;
use std::rc::Rc;

use aratu::net::{Error, Request, Response, respond_with};
use aratu_db::prelude::*;
use aratu_db::{SignIn, SyncError, Tokens, When};
use serde_json::json;

use crate::app::{App, Task, last_write_wins, task};

fn with_account() -> Server {
    last_write_wins().credentials(OAuth2::new("/auth/refresh"))
}

fn tokens() -> Tokens {
    Tokens::new("first-token")
        .refresh("first-refresh")
        .user("ana")
}

fn signed_in() -> App {
    let mut app = App::open_with(with_account);
    app.server.require_token("first-token");
    app.db().sign_in(tokens());
    app.headless.settle();
    app.server.requests();
    app
}

fn state(app: &App) -> SignIn {
    let db = app.db();
    aratu::untrack(|| db.sign_in_state())
}

#[test]
fn nothing_is_sent_while_nobody_is_signed_in() {
    let mut app = App::open_with(with_account);
    app.insert(task("a"));
    assert_eq!(app.sync(), Err(SyncError::SignedOut));
    assert!(app.server.requests().is_empty());
    assert_eq!(state(&app), SignIn::SignedOut);
}

#[test]
fn a_user_who_signs_in_gets_the_rows() {
    let mut app = App::open_with(with_account);
    app.server.require_token("first-token");
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    app.db().sign_in(tokens());
    app.headless.settle();
    assert_eq!(app.titles(), ["Milk"]);
    assert_eq!(state(&app), SignIn::SignedIn);
}

#[test]
fn a_token_that_has_expired_is_renewed_once_for_all_requests() {
    let mut app = signed_in();
    app.server.require_token("another");
    app.sync().expect("a session");
    assert_eq!(app.server.renewals(), 1);
    app.sync().expect("a session");
    assert_eq!(app.server.renewals(), 1);
    app.open_again(with_account);
    app.sync().expect("a session");
    assert_eq!(app.server.renewals(), 1);
}

fn renewal(oauth: OAuth2, answer: &'static str) -> (String, String) {
    let mut app = App::open_with(|| last_write_wins().credentials(oauth));
    let asked = Rc::new(RefCell::new((String::new(), String::new())));
    let told = Rc::clone(&asked);
    respond_with(move |request: &Request| {
        let header = |name: &str| {
            let mut headers = request.headers.iter();
            let found = headers.find(|(known, _)| known.eq_ignore_ascii_case(name));
            found.map(|(_, value)| value.clone()).unwrap_or_default()
        };
        let is_renewal = request.url.ends_with("/token");
        if is_renewal {
            told.borrow_mut().0 = String::from_utf8_lossy(&request.body).into_owned();
        } else {
            told.borrow_mut().1 = header("Authorization");
        }
        let is_old = header("Authorization").ends_with("first-token");
        Ok(Response {
            status: if is_old { 401 } else { 200 },
            body: if is_renewal { answer } else { "[]" }.into(),
            ..Response::default()
        })
    });
    app.db().sign_in(tokens());
    app.headless.settle();
    asked.take()
}

#[test]
fn a_token_is_renewed_in_the_words_of_the_server() {
    let bearer = |token: &str| format!("Bearer {token}");
    let usual = OAuth2::new("/token");
    let (body, header) = renewal(usual, r#"{"accessToken": "a"}"#);
    assert_eq!(body, r#"{"refreshToken":"first-refresh"}"#);
    assert_eq!(header, bearer("a"));
    let other = OAuth2::new("/token").request("refresh");
    let (body, header) = renewal(other.answer("access", "refresh"), r#"{"access": "b"}"#);
    assert_eq!(body, r#"{"refresh":"first-refresh"}"#);
    assert_eq!(header, bearer("b"));
    let standard = OAuth2::standard("/token", "app 1");
    let (body, header) = renewal(standard, r#"{"access_token": "c"}"#);
    let expected = "grant_type=refresh_token&refresh_token=first-refresh&client_id=app+1";
    assert_eq!(body.replace("%20", "+"), expected);
    assert_eq!(header, bearer("c"));
}

#[test]
fn a_user_whose_tokens_are_worth_nothing_has_to_sign_in_again() {
    let mut app = signed_in();
    app.insert(task("a"));
    respond_with(|_: &Request| {
        Ok(Response {
            status: 401,
            ..Response::default()
        })
    });
    assert_eq!(app.sync(), Err(SyncError::SignedOut));
    assert_eq!(state(&app), SignIn::Expired);
    assert_eq!(app.waiting().len(), 1);
    app.db().sign_in(tokens());
    assert_eq!(state(&app), SignIn::SignedIn);
}

#[test]
fn a_network_that_fails_during_the_renewal_signs_nobody_out() {
    let mut app = signed_in();
    respond_with(|request: &Request| {
        if request.url.ends_with("/auth/refresh") {
            return Err(Error::Unreachable);
        }
        Ok(Response {
            status: 401,
            ..Response::default()
        })
    });
    assert_eq!(app.sync(), Err(SyncError::Unreachable));
    assert_eq!(state(&app), SignIn::SignedIn);
}

#[test]
fn the_rows_stay_after_a_user_signs_out() {
    let mut app = signed_in();
    app.insert(task("a"));
    app.db().sign_out();
    app.headless.settle();
    assert_eq!(state(&app), SignIn::SignedOut);
    assert_eq!(app.titles(), ["Task a"]);
    assert_eq!(app.waiting().len(), 1);
}

#[test]
fn a_reset_deletes_everything_and_the_next_session_fetches_it_again() {
    let mut app = signed_in();
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    app.sync().expect("a session");
    app.insert(task("a"));
    app.run(async |db| db.reset().await).expect("a reset");
    assert!(app.tasks().is_empty() && app.waiting().is_empty());
    assert_eq!(state(&app), SignIn::SignedOut);
    app.db().sign_in(tokens());
    app.headless.settle();
    app.sync().expect("a session");
    assert_eq!(app.titles(), ["Milk"]);
}

#[test]
fn a_session_that_a_reset_overtakes_writes_nothing_any_more() {
    let mut app = signed_in();
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    aratu::net::delay_answers(std::time::Duration::from_secs(5));
    let _session = app.db().sync_all();
    app.headless.advance(1.0);
    app.run(async |db| db.reset().await).expect("a reset");
    app.wait(20);
    assert!(app.tasks().is_empty());
}

#[test]
fn a_query_follows_who_is_signed_in() {
    let mut app = App::open_with(with_account);
    app.insert(Task {
        title: "ana".into(),
        ..task("a")
    });
    app.insert(Task {
        title: "ben".into(),
        ..task("b")
    });
    let db = app.db();
    let own = aratu::scope(move || db.select::<Task>().filter(Task::title.eq(db.user())).live()).1;
    app.headless.settle();
    assert!(own.get().is_empty());
    db.sign_in(tokens());
    app.headless.settle();
    assert_eq!(own.get()[0].title, "ana");
}

#[test]
fn a_token_is_in_no_error_and_no_file() {
    let mut app = signed_in();
    app.insert(task("a"));
    respond_with(|request: &Request| {
        let headers = format!("{:?}", request.headers);
        Ok(Response {
            status: 400,
            body: headers.into_bytes(),
            ..Response::default()
        })
    });
    let error = app.sync().expect_err("the fetch failed").to_string();
    let reasons = app.run(async |db| {
        db.query::<String>("SELECT error FROM _aratu_db_queue", ())
            .await
    });
    let reason = reasons.expect("a reason").remove(0);
    for text in [&error, &reason] {
        assert!(
            text.contains("400") && !text.contains("first-token"),
            "{text}"
        );
    }
    let file = aratu::Headless::directory().join("data/test.db");
    let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{error}: {file:?}"));
    let wal = std::fs::read(file.with_extension("db-wal")).unwrap_or_default();
    for bytes in [bytes, wal] {
        assert!(!bytes.windows(11).any(|part| part == b"first-token"));
    }
    let _ = When::NEVER;
}
