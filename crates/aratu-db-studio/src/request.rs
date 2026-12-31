//! What a browser or an app asks for first, before a page is sent or a socket is open.

use std::io::Read;
use std::net::{IpAddr, TcpStream};

use tungstenite::handshake::machine::TryParse;
use tungstenite::handshake::server::Request;

const LONGEST: usize = 16 * 1024;

pub(crate) struct Asked {
    pub(crate) request: Request,
    pub(crate) rest: Vec<u8>,
}

impl Asked {
    pub(crate) fn read(mut stream: &TcpStream) -> Option<Self> {
        let mut read = Vec::new();
        let mut part = [0; 4 * 1024];
        while read.len() < LONGEST {
            let count = stream.read(&mut part).ok().filter(|count| *count > 0)?;
            read.extend_from_slice(&part[..count]);
            if let Some((length, request)) = Request::try_parse(&read).ok()? {
                let rest = read.split_off(length);
                return Some(Self { request, rest });
            }
        }
        None
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.request.headers().get(name)?.to_str().ok()
    }

    pub(crate) fn wants_a_socket(&self) -> bool {
        let upgrade = self.header("upgrade");
        upgrade.is_some_and(|to| to.eq_ignore_ascii_case("websocket"))
    }

    // Each page of the internet may open a socket to this computer, and give it a name of its own. A browser tells which page
    // it is and which name it used, and an app is no page.
    pub(crate) fn is_of_another_page(&self) -> bool {
        let origin = self.header("origin");
        if self.wants_a_socket() && origin.is_none() {
            return false;
        }
        let Some(host) = self.header("host") else {
            return true;
        };
        !is_an_address(host) || origin.is_some_and(|origin| origin != format!("http://{host}"))
    }
}

fn is_an_address(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|digit| digit.is_ascii_digit()) => name,
        _ => host,
    };
    let inner = name
        .strip_prefix('[')
        .and_then(|name| name.strip_suffix(']'));
    name == "localhost" || inner.unwrap_or(name).parse::<IpAddr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(headers: &[(&str, &str)]) -> Asked {
        let mut request = Request::builder();
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        Asked {
            request: request.body(()).expect("a request"),
            rest: Vec::new(),
        }
    }

    #[test]
    fn this_computer_is_known_by_its_addresses() {
        for host in [
            "localhost:7377",
            "localhost",
            "127.0.0.1:7377",
            "[::1]:7377",
            "10.0.2.2:7377",
        ] {
            assert!(!asked(&[("host", host)]).is_of_another_page(), "{host}");
        }
    }

    #[test]
    fn a_name_that_leads_here_is_refused() {
        for host in ["example.com:7377", "localhost.example.com", "", ":7377"] {
            assert!(asked(&[("host", host)]).is_of_another_page(), "{host}");
        }
        assert!(asked(&[]).is_of_another_page());
    }

    #[test]
    fn an_app_may_call_this_computer_by_a_name() {
        let app = [("host", "my-mac.local:7377"), ("upgrade", "websocket")];
        assert!(!asked(&app).is_of_another_page());
        let page = [app[0], app[1], ("origin", "http://my-mac.local:7377")];
        assert!(asked(&page).is_of_another_page());
    }

    #[test]
    fn a_page_of_another_place_is_refused() {
        let from = |origin| asked(&[("host", "localhost:7377"), ("origin", origin)]);
        assert!(!from("http://localhost:7377").is_of_another_page());
        for origin in [
            "https://example.com",
            "http://localhost:3000",
            "null",
            "https://localhost:7377",
        ] {
            assert!(from(origin).is_of_another_page(), "{origin}");
        }
    }
}
