//! The connection to the Studio, which is tried again until it runs.

use std::hash::{BuildHasher, RandomState};
use std::time::Duration;

use aratu::net::{Message, Request, WebSocket};
use aratu::{Scope, from_outside, scope, sleep, spawn};
use aratu_db_core::TableSchema;
use aratu_db_engine::Database;
use serde_json::json;

use crate::command::{Command, failure};

const PORT: u16 = 7377;
const PAUSE: Duration = Duration::from_secs(2);
// The second is the computer, as an emulator of Android sees it.
const HOSTS: &[&str] = match option_env!("ARATU_DB_STUDIO") {
    Some(host) => &[host],
    None if cfg!(target_os = "android") => &["localhost", "10.0.2.2"],
    None => &["localhost"],
};

struct Agent {
    database: Database,
    tables: &'static [&'static TableSchema],
    greeting: String,
}

struct Following(Scope);

impl Drop for Following {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Shows a database in the Studio once that runs on this computer, until the scope ends. `name` is what the Studio calls it. A
/// phone needs the address of the computer, as in `ARATU_DB_STUDIO=192.168.1.20 aratu run ios`.
pub fn start(database: Database, name: &str, tables: &'static [&'static TableSchema]) {
    let id = from_outside(|| format!("{:016x}", RandomState::new().hash_one(name)));
    let platform = std::env::consts::OS;
    let greeting = json!({ "role": "app", "deviceId": id, "platform": platform, "dbName": name });
    let agent = Agent {
        database,
        tables,
        greeting: greeting.to_string(),
    };
    spawn(async move {
        loop {
            for host in HOSTS {
                let address = Request::get(format!("ws://{host}:{PORT}")).timeout(PAUSE);
                if let Ok(socket) = WebSocket::connect(address).await {
                    agent.serve(&socket).await;
                }
            }
            sleep(PAUSE).await;
        }
    });
}

impl Agent {
    async fn serve(&self, socket: &WebSocket) {
        socket.send(Message::Text(self.greeting.clone()));
        let _following = self.tell_of_changes(socket.clone());
        while let Ok(Some(message)) = socket.receive().await {
            let Message::Text(text) = message else {
                continue;
            };
            if let Some(command) = Command::read(&text) {
                socket.send(Message::Text(self.answer(command).await));
            }
        }
    }

    fn tell_of_changes(&self, socket: WebSocket) -> Following {
        let tell = move |tables: &[String]| {
            let change = json!({ "type": "change", "tables": tables });
            socket.send(Message::Text(change.to_string()));
        };
        Following(scope(|| self.database.on_change(tell)).0)
    }

    // The answer is written as text on the thread of the database, however many rows it has.
    async fn answer(&self, command: Command) -> String {
        let (id, tables) = (command.id.clone(), self.tables);
        let random = from_outside(|| [0, 1].map(|half: u8| RandomState::new().hash_one(half)));
        let answered = self
            .database
            .transaction(move |tx| command.run(tx, tables, random));
        answered.await.unwrap_or_else(|error| failure(&id, &error))
    }
}
