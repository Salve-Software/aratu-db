//! What a table costs that syncs.

use aratu_db::Moment;
use aratu_db::prelude::*;

use super::{NEW, Stage};
use crate::sync::{answer_with, give_keys, pages, server};
use crate::tasks::{Task, task};

const PAGE: i64 = 100;

fn open(stage: &mut Stage<'_>) {
    stage.db = Db::open_synced("synced.db", tables![Task], server(PAGE as u32));
}

fn sync(stage: &mut Stage<'_>) {
    let session = stage.db.sync_all();
    stage.wait(async move { assert!(session.await.is_ok()) });
}

pub(super) fn insert_rows(stage: &mut Stage<'_>, rounds: i64) {
    open(stage);
    super::insert_rows(stage, rounds);
}

pub(super) fn update_rows(stage: &mut Stage<'_>, rounds: i64) {
    open(stage);
    stage.run_there(move |tx| {
        tx.insert(task(1))?;
        for round in 0..rounds {
            let change = tx.update::<Task>().set(Task::is_done, round % 2 == 0);
            change.filter(Task::id.eq(1)).run()?;
        }
        Ok(())
    });
}

pub(super) fn send_rows(stage: &mut Stage<'_>, rounds: i64) {
    open(stage);
    give_keys(NEW + rounds);
    super::insert_rows(stage, rounds);
    sync(stage);
    let sent = stage
        .db
        .select::<Task>()
        .filter(Task::updated_at.eq(Moment::from_unix_millis(0)));
    stage.wait(async move { assert_eq!(sent.count().await, Ok(0)) });
}

pub(super) fn fetch_rows(stage: &mut Stage<'_>, rounds: i64) {
    open(stage);
    answer_with(pages(rounds * PAGE, PAGE), PAGE);
    sync(stage);
    let count = stage.db.select::<Task>().count();
    stage.wait(async move { assert_eq!(count.await, Ok(rounds * PAGE)) });
}
