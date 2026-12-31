use aratu::net::{Request, Response, respond_with};
use aratu::{Headless, Key, Modifiers};
use aratu_db::TestServer;
use serde_json::json;

use super::run;

fn server_with_a_sign_in() -> TestServer {
    let server = TestServer::start();
    server.require_token("first");
    let answering = server.clone();
    respond_with(move |request: &Request| {
        if !request.url.ends_with("/auth/login") {
            return Ok(answering.answer_to(request));
        }
        let is_known = String::from_utf8_lossy(&request.body).contains("low tide");
        let tokens = json!({ "accessToken": "first", "refreshToken": "second" });
        Ok(Response {
            status: if is_known { 200 } else { 401 },
            body: tokens.to_string().into_bytes(),
            ..Response::default()
        })
    });
    server
}

fn sign_in(app: &mut Headless, password: &str) {
    app.tap("Email");
    app.type_text("ana@example.com");
    app.tap("Password");
    app.type_text(password);
    app.tap("Sign in");
    app.settle();
}

fn empty(app: &mut Headless, field: &str) {
    app.tap(field);
    let all = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    app.press_key(Key::Character('a'), all);
    app.press_key(Key::Backspace, Modifiers::default());
}

fn signed_in() -> (Headless, TestServer) {
    let mut app = Headless::launch(run);
    let server = server_with_a_sign_in();
    server.add("/products", json!({ "name": "Bread", "price": 3.5 }));
    server.add("/products", json!({ "name": "Milk", "price": 1.2 }));
    sign_in(&mut app, "low tide");
    (app, server)
}

fn add(app: &mut Headless, name: &str, price: &str) {
    app.tap("New product");
    app.settle();
    app.tap("Name");
    app.type_text(name);
    app.tap("Price");
    app.type_text(price);
    app.tap("Save");
    app.settle();
}

#[test]
fn a_user_sees_the_prices_once_the_password_is_right() {
    let mut app = Headless::launch(run);
    let server = server_with_a_sign_in();
    server.add("/products", json!({ "name": "Milk", "price": 1.2 }));
    sign_in(&mut app, "high tide");
    assert!(app.find("The email or the password is wrong.").is_some());
    empty(&mut app, "Password");
    app.type_text("low tide");
    app.tap("Sign in");
    app.settle();
    assert!(app.find("Milk").is_some());
}

#[test]
fn a_product_that_is_made_without_a_network_is_sent_later() {
    let (mut app, server) = signed_in();
    app.set_online(false);
    add(&mut app, "Eggs", "4");
    assert!(app.find("Waits for the network").is_some());
    app.set_online(true);
    app.settle();
    assert_eq!(server.rows("/products").len(), 3);
    assert!(app.find("Waits for the network").is_none());
}

#[test]
fn what_the_server_refuses_says_why() {
    let (mut app, server) = signed_in();
    server.refuse(400, "too dear");
    add(&mut app, "Gold", "100000");
    app.advance(1.1);
    app.settle();
    assert!(app.find("the server answered 400: too dear").is_some());
}

#[test]
fn nothing_is_left_after_a_user_signed_out() {
    let (mut app, server) = signed_in();
    app.tap("Sign out");
    app.settle();
    assert!(app.find("Sign in to see the prices.").is_some());
    server.requests();
    app.relaunch(run);
    app.settle();
    assert!(app.find("Milk").is_none() && server.requests().is_empty());
}

#[test]
fn a_user_is_asked_before_changes_are_lost() {
    let (mut app, _server) = signed_in();
    app.set_online(false);
    add(&mut app, "Eggs", "4");
    app.tap("Sign out");
    app.settle();
    assert!(app.find("Lose 1 change?").is_some());
    app.tap("Stay");
    app.settle();
    assert!(app.find("Eggs").is_some());
}
