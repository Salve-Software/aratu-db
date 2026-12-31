//! Uses an app that syncs in real time, and replays the recorded session.

use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

use aratu::{
    Config, Error, Input, Lived, Pointer, Replay, Signal, column, from_outside, list_of, row, run,
    tape_live, text,
};
use aratu_db::Moment;
use aratu_db::prelude::*;
use serde_json::json;

use crate::app::{TABLES, Task, task, tasks};
use crate::http::serve;

const SIZE: [f32; 2] = [300.0, 500.0];

static ADDRESS: OnceLock<String> = OnceLock::new();

fn address() -> &'static str {
    ADDRESS.get_or_init(|| {
        serve(|server| {
            for number in 0..250 {
                server.add(
                    "/tasks",
                    json!({ "title": number.to_string(), "isDone": false }),
                );
            }
        })
    })
}

fn app() -> Result<(), Error> {
    run(Config::default(), || {
        let server = Server::at(address())
            .table(Rest::<crate::app::Project>::at("/projects").server_wins())
            .table(tasks().last_write_wins(Task::updated_at));
        let db = Db::open_synced("taped.db", TABLES, server);
        let (count, unsent) = (db.select::<Task>().live_count(), db.unsent_count());
        let newest = db.select::<Task>().order_by(Task::updated_at.desc());
        let add = move || {
            let id = from_outside(Moment::now).unix_millis();
            drop(db.insert(task(&format!("local-{id}"))));
        };
        let sync = move || drop(db.sync_all());
        let item = move |shown: Signal<Task>| {
            let id = shown.with_untracked(|task| task.id.clone());
            let rename = move || {
                let update = db.update::<Task>().set(Task::title, "Changed");
                drop(update.filter(Task::id.eq(&id)).run());
            };
            row().padding(8.0).on_tap(rename).child(text(move || {
                shown.with(|task| format!("{} {}", task.id, task.title))
            }))
        };
        column()
            .fill()
            .child(text("Add").on_tap(add).padding(10.0))
            .child(text("Sync").on_tap(sync).padding(10.0))
            .child(text(move || {
                let (count, unsent) = (count.get(), unsent.get());
                format!("{count:?} tasks, {unsent:?} wait, {}", db.is_syncing())
            }))
            .child(list_of(newest.pages(20), |task| task.id.clone(), item).flex(1.0))
    })
}

fn script(seed: u64, count: u64) -> Vec<(Duration, Input)> {
    let (mut state, mut at) = (seed * 7_919 + 1, 60);
    let mut random = move |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    let pointer = Pointer::Touch(1);
    let taps = (0..count).flat_map(|_| {
        at += random(150);
        let reach = random(3) * 100 + 80;
        let (x, y) = (12.0 + random(30) as f32, 8.0 + random(reach) as f32);
        let time = Duration::from_millis(at);
        let down = (time, Input::Down { x, y, pointer });
        [down, (time, Input::Up { x, y, pointer })]
    });
    taps.collect()
}

#[test]
fn a_recorded_session_that_syncs_is_replayed_exactly() {
    let number_of = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let (seed, seconds) = (
        number_of("SEED").unwrap_or(3),
        number_of("SECONDS").unwrap_or(2),
    );
    let folder = aratu::system::data_directory();
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("the folder of this program");
    for launch in 0..2 {
        let (script, length) = (
            script(seed + 100 * launch, seconds * 12),
            Duration::from_secs(seconds),
        );
        let Lived { tape, read, .. } = tape_live(SIZE, script, length, app);
        let mut replay = Replay::of(&tape, app).expect("a tape");
        replay.play();
        let (calls, arrivals) = (replay.calls(), replay.arrivals());
        println!(
            "{calls} calls, {arrivals} arrivals, {} bytes: {:?}",
            tape.len(),
            &read[..3]
        );
        let again = replay.elements().into_iter();
        let again = again.map(|element| format!("{} {}", element.label, element.value));
        assert_eq!(again.collect::<Vec<_>>(), read);
        assert_eq!(replay.difference(), None);
    }
    fs::remove_dir_all(folder).expect("the folder of this program");
}
