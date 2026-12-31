//! Apps and pages that connect to the Studio, each by a socket of its own.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::thread;
use std::time::Duration;

use aratu_db_studio::{Reach, Studio};
use serde_json::{Value as Json, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::handshake::client::Request;
use tungstenite::{Error, HandshakeError, Message, WebSocket};

const LONGEST_WAIT: Duration = Duration::from_secs(10);

struct Peer(WebSocket<TcpStream>);

fn open(reach: Reach) -> (u16, Option<String>) {
    let studio = Studio::open(0, reach).expect("a free port");
    let port = studio.port().expect("a port");
    let address = studio.address().map(|address| address.to_string());
    thread::spawn(move || studio.serve());
    (port, address)
}

fn stream_to(address: impl ToSocketAddrs) -> TcpStream {
    let stream = TcpStream::connect(address).expect("the Studio");
    stream.set_read_timeout(Some(LONGEST_WAIT)).expect("a time");
    stream
}

fn request(host: &str, port: u16) -> Request {
    let address = format!("ws://{host}:{port}");
    address.into_client_request().expect("an address")
}

fn fetch(host: &str, port: u16, path: &str) -> String {
    let mut stream = stream_to((host, port));
    write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n").expect("a request");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).expect("an answer");
    String::from_utf8_lossy(&answer).into_owned()
}

fn app_named(name: &str) -> Json {
    json!({ "role": "app", "deviceId": name, "platform": "ios", "dbName": "app.db" })
}

fn question(id: &str, app: &str) -> Json {
    json!({ "id": id, "type": "listTables", "deviceId": app })
}

impl Peer {
    fn connect(host: &str, port: u16, greeting: Json) -> Self {
        let connected = tungstenite::client(request(host, port), stream_to((host, port)));
        let mut peer = Self(connected.expect("a socket").0);
        peer.send(&greeting);
        peer
    }

    fn app(port: u16, name: &str) -> Self {
        Self::connect("localhost", port, app_named(name))
    }

    fn page(port: u16) -> Self {
        Self::connect("localhost", port, json!({ "role": "browser" }))
    }

    fn send(&mut self, message: &Json) {
        let message = Message::text(message.to_string());
        self.0.send(message).expect("a connection");
    }

    fn hear(&mut self) -> Json {
        let heard = self.0.read().expect("a message");
        serde_json::from_str(heard.to_text().expect("a text")).expect("JSON")
    }

    fn apps(&mut self) -> Vec<String> {
        let told = self.hear();
        assert_eq!(told["type"], "devices");
        let devices = told["devices"].as_array().expect("a list").iter();
        let names = devices.map(|device| device["id"].as_str().expect("a name").to_owned());
        names.collect()
    }

    fn is_ended(&mut self) -> bool {
        match self.0.read() {
            Err(Error::Io(error)) => error.kind() != ErrorKind::WouldBlock,
            Err(_) => true,
            Ok(message) => panic!("{message}"),
        }
    }
}

#[test]
fn a_page_sees_each_app_that_comes_and_goes() {
    let (port, _) = open(Reach::ThisComputer);
    let mut page = Peer::page(port);
    let none = json!({ "type": "devices", "devices": [], "address": null });
    assert_eq!(page.hear(), none);
    let phone = Peer::app(port, "phone");
    let device = json!([{ "id": "phone", "platform": "ios", "dbName": "app.db" }]);
    assert_eq!(page.hear()["devices"], device);
    let _tablet = Peer::app(port, "tablet");
    assert_eq!(page.apps(), ["phone", "tablet"]);
    assert_eq!(Peer::page(port).apps(), ["phone", "tablet"]);
    drop(phone);
    assert_eq!(page.apps(), ["tablet"]);
}

#[test]
fn an_answer_goes_to_the_page_that_asked() {
    let (port, _) = open(Reach::ThisComputer);
    let (mut phone, mut tablet) = (Peer::app(port, "phone"), Peer::app(port, "tablet"));
    let (mut first, mut second) = (Peer::page(port), Peer::page(port));
    while first.apps().len() < 2 {}
    while second.apps().len() < 2 {}
    first.send(&question("a", "phone"));
    second.send(&question("b", "tablet"));
    assert_eq!(phone.hear(), question("a", "phone"));
    assert_eq!(tablet.hear(), question("b", "tablet"));
    let answer = |id| json!({ "id": id, "ok": true, "result": "x".repeat(3_000_000) });
    tablet.send(&answer("b"));
    phone.send(&answer("a"));
    assert!(first.hear() == answer("a") && second.hear() == answer("b"));
}

#[test]
fn every_page_is_told_which_app_wrote() {
    let (port, _) = open(Reach::ThisComputer);
    let mut pages = [Peer::page(port), Peer::page(port)];
    let mut phone = Peer::app(port, "phone");
    phone.send(&json!({ "type": "change", "tables": ["tasks"] }));
    for page in &mut pages {
        while page.apps().is_empty() {}
        let told = json!({ "type": "change", "tables": ["tasks"], "deviceId": "phone" });
        assert_eq!(page.hear(), told);
    }
}

#[test]
fn a_question_fails_if_its_app_goes_and_no_other_one_does() {
    let (port, _) = open(Reach::ThisComputer);
    let (mut phone, mut tablet) = (Peer::app(port, "phone"), Peer::app(port, "tablet"));
    let mut page = Peer::page(port);
    while page.apps().len() < 2 {}
    page.send(&question("a", "phone"));
    page.send(&question("b", "tablet"));
    phone.hear();
    drop(phone);
    let error = "the app is not connected any more";
    let gone = |id| json!({ "id": id, "ok": false, "error": error, "isGone": true });
    assert_eq!(page.hear(), gone("a"));
    assert_eq!(page.apps(), ["tablet"]);
    tablet.hear();
    tablet.send(&json!({ "id": "b", "ok": true, "result": [] }));
    assert_eq!(page.hear()["id"], "b");
    page.send(&question("c", "phone"));
    assert_eq!(page.hear(), gone("c"));
}

#[test]
fn an_app_that_comes_again_takes_its_former_place() {
    let (port, _) = open(Reach::ThisComputer);
    let mut before = Peer::app(port, "phone");
    let mut page = Peer::page(port);
    while page.apps().is_empty() {}
    let mut after = Peer::app(port, "phone");
    assert_eq!(page.apps(), ["phone"]);
    assert!(before.is_ended());
    page.send(&question("a", "phone"));
    assert_eq!(after.hear(), question("a", "phone"));
}

#[test]
fn what_is_no_message_is_left_alone() {
    let (port, _) = open(Reach::ThisComputer);
    let mut phone = Peer::app(port, "phone");
    let mut page = Peer::page(port);
    while page.apps().is_empty() {}
    for text in [
        "",
        "{",
        "[]",
        "7",
        r#"{"type":"listTables"}"#,
        r#"{"id":7}"#,
    ] {
        for peer in [&mut page, &mut phone] {
            peer.0.send(Message::text(text)).expect("a connection");
        }
    }
    page.send(&question("a", "phone"));
    assert_eq!(phone.hear(), question("a", "phone"));
    assert!(Peer::connect("localhost", port, json!({ "role": "guest" })).is_ended());
}

#[test]
fn a_page_of_another_site_gets_no_socket() {
    let (port, _) = open(Reach::ThisComputer);
    for host in ["localhost", "example.com"] {
        let mut request = request("localhost", port);
        for (header, value) in [("Host", host), ("Origin", "http://example.com")] {
            let value = value.parse().expect("a value");
            request.headers_mut().insert(header, value);
        }
        match tungstenite::client(request, stream_to(("localhost", port))) {
            Err(HandshakeError::Failure(Error::Http(refusal))) => {
                assert_eq!(refusal.status(), 403, "{host}");
            }
            other => panic!("{host}: {other:?}"),
        }
    }
}

#[test]
fn the_page_is_sent_with_its_files() {
    let (port, _) = open(Reach::ThisComputer);
    let page = fetch("localhost", port, "/");
    assert!(page.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/html"));
    assert!(page.contains("<title>Aratu DB Studio</title>"));
    let script = fetch("localhost", port, "/main.js?again");
    assert!(script.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/javascript"));
    for path in ["/missing.js", "/../Cargo.toml", "//etc/passwd"] {
        let answer = fetch("localhost", port, path);
        assert!(answer.starts_with("HTTP/1.1 404 Not Found"), "{path}");
    }
}

#[test]
fn a_phone_connects_through_the_network_but_the_page_opens_here_alone() {
    let (port, address) = open(Reach::Network);
    let Some(address) = address else {
        return;
    };
    let mut page = Peer::page(port);
    assert_eq!(page.hear()["address"], address.as_str());
    let _phone = Peer::connect(&address, port, app_named("phone"));
    assert_eq!(page.apps(), ["phone"]);
    assert!(fetch(&address, port, "/").starts_with("HTTP/1.1 403 Forbidden"));
    assert!(Peer::connect(&address, port, json!({ "role": "browser" })).is_ended());
}

#[test]
fn the_network_does_not_reach_a_studio_for_this_computer() {
    let (port, _) = open(Reach::ThisComputer);
    let (_, address) = open(Reach::Network);
    if let Some(address) = address {
        assert!(TcpStream::connect((address.as_str(), port)).is_err());
    }
}

#[test]
fn a_second_studio_says_that_the_port_is_in_use() {
    let (port, _) = open(Reach::Network);
    for reach in [Reach::ThisComputer, Reach::Network] {
        let refused = Studio::open(port, reach).err().expect("a refusal");
        assert_eq!(refused.kind(), ErrorKind::AddrInUse);
        assert!(
            refused
                .to_string()
                .contains(&format!("port {port} is in use"))
        );
    }
}
