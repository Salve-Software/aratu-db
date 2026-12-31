//! What a server says about an error, short enough for a screen.

use serde_json::Value as Json;

const LONGEST: usize = 200;
const NAMES: [&str; 5] = ["message", "error", "detail", "error_description", "title"];

pub(super) fn of(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let json = serde_json::from_str::<Json>(&text).ok();
    let message = json.as_ref().and_then(told).unwrap_or(&text);
    let words = message.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(LONGEST).collect()
}

fn told(json: &Json) -> Option<&str> {
    NAMES.iter().find_map(|name| match json.get(name)? {
        Json::String(text) => Some(text.as_str()),
        inner @ Json::Object(_) => told(inner),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_is_found_where_servers_put_it() {
        let cases = [
            (r#"{"error":"name must be a text"}"#, "name must be a text"),
            (r#"{"error":{"code":7,"message":"too long"}}"#, "too long"),
            (r#"{"detail":"not allowed"}"#, "not allowed"),
            (r#"{"code":7}"#, r#"{"code":7}"#),
            ("Bad\n  Gateway", "Bad Gateway"),
            ("", ""),
        ];
        for (body, expected) in cases {
            assert_eq!(of(body.as_bytes()), expected);
        }
    }

    #[test]
    fn a_long_page_is_cut() {
        assert_eq!(of("<html>".repeat(100).as_bytes()).len(), LONGEST);
    }
}
