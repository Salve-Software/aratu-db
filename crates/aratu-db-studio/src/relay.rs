//! Passes what a page asks to an app, and the answer back. An app tells every page what was written.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use tungstenite::Utf8Bytes;

use crate::socket::{Incoming, Outgoing, locked};

pub(crate) struct Relay {
    connected: Mutex<Connected>,
    address: Option<IpAddr>,
}

#[derive(Default)]
struct Connected {
    last: u64,
    apps: Vec<App>,
    pages: Vec<Page>,
    questions: HashMap<String, Question>,
}

struct App {
    number: u64,
    device: Device,
    outgoing: Outgoing,
}

struct Page {
    number: u64,
    outgoing: Outgoing,
}

struct Question {
    page: u64,
    app: u64,
}

#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "lowercase")]
enum Greeting {
    App(Device),
    Browser,
}

#[derive(Deserialize, Serialize)]
struct Device {
    #[serde(rename(deserialize = "deviceId"))]
    id: String,
    #[serde(default)]
    platform: String,
    #[serde(default, rename = "dbName")]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asked {
    id: String,
    #[serde(default)]
    device_id: String,
}

#[derive(Deserialize)]
struct Told {
    id: Option<String>,
}

impl Relay {
    pub(crate) fn new(address: Option<IpAddr>) -> Self {
        Self {
            connected: Mutex::default(),
            address,
        }
    }

    pub(crate) fn follow(&self, mut incoming: Incoming, is_of_this_computer: bool) {
        let greeting = incoming.next();
        let greeting = greeting.and_then(|text| serde_json::from_str(&text).ok());
        match greeting {
            Some(Greeting::App(device)) => self.follow_app(device, incoming),
            Some(Greeting::Browser) if is_of_this_computer => self.follow_page(incoming),
            _ => {}
        }
    }

    fn follow_app(&self, device: Device, mut incoming: Incoming) {
        let mut connected = locked(&self.connected);
        let known = connected.apps.iter().find(|app| app.device.id == device.id);
        if let Some(before) = known.map(|app| app.number) {
            connected.remove_app(before);
        }
        let number = connected.next_number();
        let outgoing = incoming.outgoing();
        connected.apps.push(App {
            number,
            device,
            outgoing,
        });
        connected.tell_pages(self.devices(&connected));
        drop(connected);
        while let Some(text) = incoming.next() {
            locked(&self.connected).pass_on(number, text);
        }
        let mut connected = locked(&self.connected);
        if connected.remove_app(number) {
            connected.tell_pages(self.devices(&connected));
        }
    }

    fn follow_page(&self, mut incoming: Incoming) {
        let mut connected = locked(&self.connected);
        let number = connected.next_number();
        let outgoing = incoming.outgoing();
        outgoing.send(self.devices(&connected));
        connected.pages.push(Page { number, outgoing });
        drop(connected);
        while let Some(text) = incoming.next() {
            locked(&self.connected).ask(number, text);
        }
        let mut connected = locked(&self.connected);
        connected.pages.retain(|page| page.number != number);
        connected.questions.retain(|_, asked| asked.page != number);
    }

    fn devices(&self, connected: &Connected) -> Utf8Bytes {
        let devices: Vec<_> = connected.apps.iter().map(|app| &app.device).collect();
        let told = json!({ "type": "devices", "devices": devices, "address": self.address });
        told.to_string().into()
    }
}

impl Connected {
    fn next_number(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn page(&self, number: u64) -> Option<&Page> {
        self.pages.iter().find(|page| page.number == number)
    }

    fn tell_pages(&self, text: Utf8Bytes) {
        for page in &self.pages {
            page.outgoing.send(text.clone());
        }
    }

    fn ask(&mut self, page: u64, text: Utf8Bytes) {
        let Ok(asked) = serde_json::from_str::<Asked>(&text) else {
            return;
        };
        let mut apps = self.apps.iter();
        if let Some(app) = apps.find(|app| app.device.id == asked.device_id) {
            let question = Question {
                page,
                app: app.number,
            };
            self.questions.insert(asked.id, question);
            app.outgoing.send(text);
        } else if let Some(page) = self.page(page) {
            page.outgoing.send(gone(&asked.id));
        }
    }

    fn pass_on(&mut self, app: u64, text: Utf8Bytes) {
        let Ok(told) = serde_json::from_str::<Told>(&text) else {
            return;
        };
        if let Some(id) = told.id {
            let asked = self.questions.remove(&id);
            if let Some(page) = asked.and_then(|asked| self.page(asked.page)) {
                page.outgoing.send(text);
            }
            return;
        }
        let known = self.apps.iter().find(|known| known.number == app);
        if let (Some(app), Ok(mut news)) = (known, serde_json::from_str::<Json>(&text)) {
            news["deviceId"] = app.device.id.as_str().into();
            self.tell_pages(news.to_string().into());
        }
    }

    fn remove_app(&mut self, number: u64) -> bool {
        let Some(at) = self.apps.iter().position(|app| app.number == number) else {
            return false;
        };
        self.apps.remove(at).outgoing.close();
        let of_the_app = |_: &String, asked: &mut Question| asked.app == number;
        let unanswered: Vec<_> = self.questions.extract_if(of_the_app).collect();
        for (id, asked) in unanswered {
            if let Some(page) = self.page(asked.page) {
                page.outgoing.send(gone(&id));
            }
        }
        true
    }
}

fn gone(id: &str) -> String {
    let error = "the app is not connected any more";
    json!({ "id": id, "ok": false, "error": error, "isGone": true }).to_string()
}
