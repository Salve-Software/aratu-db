//! The files of the page, which are part of the program.

use std::io::{self, Write};
use std::net::TcpStream;

macro_rules! files {
    ($($name:literal),+ $(,)?) => {
        &[$(($name, include_bytes!(concat!("../page/", $name)).as_slice())),+]
    };
}

const FILES: &[(&str, &[u8])] = files![
    "bars.js",
    "check.js",
    "claw.js",
    "claw/blade.svg",
    "claw/blade_dark.svg",
    "claw/finger.svg",
    "claw/finger_dark.svg",
    "claw/palm.svg",
    "claw/palm_dark.svg",
    "columns.js",
    "connection.js",
    "device.js",
    "edits.js",
    "grid.js",
    "header.js",
    "icon.js",
    "icon.png",
    "index.html",
    "library/htm-preact.js",
    "live.js",
    "look/appearance.js",
    "look/claw.css",
    "look/colors.css",
    "look/gabarito.woff2",
    "look/grid.css",
    "look/page.css",
    "look/parts.css",
    "main.js",
    "menu.js",
    "row-panel.js",
    "row.js",
    "rows.js",
    "shell.js",
    "sql-view.js",
    "statements.js",
    "studio.js",
    "table-list.js",
    "table-view.js",
    "tables.js",
    "toolbar.js",
    "welcome.js",
];
const HEADERS: &str = "Cache-Control: no-store\r\n\
    Connection: close\r\n\
    Content-Security-Policy: default-src 'self'; connect-src 'self' ws:; frame-ancestors 'none'\r\n\
    X-Content-Type-Options: nosniff\r\n";

pub(crate) fn send(stream: &TcpStream, path: &str) {
    let name = path.trim_start_matches('/');
    let name = if name.is_empty() { "index.html" } else { name };
    let mut files = FILES.iter();
    let _ = match files.find(|(known, _)| *known == name) {
        Some((name, bytes)) => write(stream, "200 OK", kind_of(name), bytes),
        None => write(
            stream,
            "404 Not Found",
            "text/plain",
            b"there is no such file",
        ),
    };
}

pub(crate) fn refuse(stream: &TcpStream) {
    let told = b"the Studio opens at http://localhost:7377, on the computer where it runs";
    let _ = write(stream, "403 Forbidden", "text/plain", told);
}

fn write(mut stream: &TcpStream, status: &str, kind: &str, bytes: &[u8]) -> io::Result<()> {
    let length = bytes.len();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n{HEADERS}\r\n"
    );
    stream.write_all(&[head.as_bytes(), bytes].concat())
}

fn kind_of(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, ending)| ending) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "text/plain; charset=utf-8",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;

    fn files_in(folder: &Path) -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).expect("the folder of the page");
        let paths = entries.map(|entry| entry.expect("an entry").path());
        let within = paths.flat_map(|path| {
            if path.is_dir() {
                files_in(&path)
            } else {
                vec![path]
            }
        });
        within.collect()
    }

    #[test]
    fn every_file_of_the_page_is_in_the_program() {
        let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("page");
        for path in files_in(&page) {
            let name = path.strip_prefix(&page).expect("a file of the page");
            let name = name.to_str().expect("a name").replace('\\', "/");
            let is_known = FILES.iter().any(|(known, _)| *known == name);
            assert!(is_known || name.ends_with("license.txt"), "{name}");
        }
    }

    #[test]
    fn a_file_is_sent_as_what_it_is() {
        for (name, _) in FILES {
            assert_ne!(kind_of(name), "text/plain; charset=utf-8", "{name}");
        }
    }
}
