//! A server on this computer, for tests with real requests.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use aratu::net::{Method, Request, Response};
use aratu_db::TestServer;

const METHODS: [Method; 5] = [
    Method::Get,
    Method::Post,
    Method::Put,
    Method::Patch,
    Method::Delete,
];

// A busy Mac opens connections by which it sends nothing.
const LONGEST_SILENCE: Duration = Duration::from_millis(200);

pub(crate) fn serve(fill: impl FnOnce(&TestServer) + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("the port");
    thread::spawn(move || {
        let server = TestServer::start();
        fill(&server);
        for (number, connection) in listener.incoming().enumerate() {
            let mut connection = connection.expect("a connection");
            let limit = connection.set_read_timeout(Some(LONGEST_SILENCE));
            limit.expect("a connection that ends");
            let Some(request) = read(&connection) else {
                continue;
            };
            thread::sleep(Duration::from_millis(number as u64 * 7 % 23));
            write(&mut connection, &server.answer_to(&request));
        }
    });
    format!("http://{address}")
}

fn read(connection: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(connection);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut words = line.split(' ');
    let (method, path) = (words.next()?, words.next()?);
    let method = METHODS.into_iter().find(|known| known.name() == method)?;
    let mut request = Request::new(method, format!("http://localhost{path}"));
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().ok()?;
        }
        request.headers.push((name.to_owned(), value.to_owned()));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    request.body = body;
    Some(request)
}

fn write(connection: &mut TcpStream, response: &Response) {
    let Response { status, body, .. } = response;
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status} Answer\r\nContent-Length: {length}\r\nCache-Control: max-age=600\r\n\
         Connection: close\r\n\r\n"
    );
    let _ = connection.write_all(&[head.as_bytes(), body].concat());
}
