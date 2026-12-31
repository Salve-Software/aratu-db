//! A task in the list: a circle to finish it, its title, and a swipe that deletes it.

use aratu::prelude::*;
use aratu_db::Db;

use crate::Screen;
use crate::claw::Claw;
use crate::task::{self, Task};

const SIDE: f32 = 16.0;
const CORNER: f32 = 16.0;
const CIRCLE: f32 = 26.0;
const CIRCLE_WITH_ROOM: [f32; 2] = [58.0, 48.0];
const MOTION: Spring = Spring::new(5.0, 0.6);

pub(super) fn task_row(db: Db, screens: Stack<Screen>, claw: Claw, task: Signal<Task>) -> Element {
    let id = move || task.with_untracked(|task| task.id.clone());
    let is_done = memo(move || task.with(|task| task.is_done));
    let name = move || {
        let verb = if is_done.get() { "Reopen" } else { "Finish" };
        task.with(|task| format!("{verb} {}", task.title))
    };
    let finish = move || {
        let is_finished = !is_done.get_untracked();
        task::finish(db, &id(), is_finished);
        if is_finished {
            claw.snap();
        }
    };
    let content = row()
        .align(Align::Center)
        .padding_edges(Insets::vertical(8.0) + Insets::right(SIDE))
        .background(theme::surface)
        .child(circle(is_done).on_tap(finish).accessibility_label(name))
        .child(words(task, is_done))
        .fade_on_press()
        .on_tap(move || screens.push(Screen::Editor(id())));
    let delete = swipe_action("Delete", move || task::delete(db, &id()));
    let content = swipeable(content)
        .trailing(delete.icon(icons::DELETE).destructive())
        .item(id);
    column()
        .margin_edges(Insets::horizontal(SIDE))
        .radius(CORNER)
        .clip()
        .child(content)
}

fn words(task: Signal<Task>, is_done: Memo<bool>) -> Element {
    let title = rich(move || {
        let title = span(task.with(|task| task.title.clone()));
        vec![if is_done.get() { title.strike() } else { title }]
    });
    let ink = move || {
        if is_done.get() {
            theme::muted_text()
        } else {
            theme::text()
        }
    };
    let when = move || task.with(|task| task.created_at.written("d MMM H:mm"));
    column()
        .flex(1.0)
        .gap(2.0)
        .child(title.font_size(17.0).color(ink))
        .child(caption(when))
}

fn circle(is_done: Memo<bool>) -> Element {
    let part = sprung(move || if is_done.get() { 1.0 } else { 0.0 }, MOTION);
    let check = icon(icons::CHECK)
        .font_size(16.0)
        .max_text_scale(1.0)
        .color(theme::on_accent)
        .scale(part);
    let edge = move || {
        if is_done.get() {
            theme::accent()
        } else {
            theme::muted_text()
        }
    };
    let fill = move || {
        if is_done.get() {
            theme::accent()
        } else {
            Rgba::TRANSPARENT
        }
    };
    let circle = row()
        .size(CIRCLE, CIRCLE)
        .center()
        .radius(CIRCLE / 2.0)
        .border(2.0, edge)
        .background(fill)
        .child(check);
    let [width, height] = CIRCLE_WITH_ROOM;
    row().size(width, height).center().child(circle)
}
