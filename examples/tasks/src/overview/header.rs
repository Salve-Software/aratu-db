//! How many tasks are left, on the ground of Aratu and beside its claw.

use aratu::prelude::*;
use aratu_db::Db;

use crate::claw::Claw;
use crate::look;
use crate::task::{self, Filter, Order};

const CLAW_WIDTH: f32 = 172.0;
const CLAW_UNDER_THE_END: f32 = 22.0;
const BAR: [f32; 2] = [150.0, 8.0];
const MOTION: Spring = Spring::new(3.0, 0.9);

pub(super) fn header(db: Db, claw: Claw, covered_end: f32) -> Element {
    let count = |filter| task::find(db, "", filter, Order::Newest).live_count();
    let [all, open] = [Filter::All, Filter::Open].map(count);
    let part_done = move || match (all.get(), open.get()) {
        (Some(all), Some(open)) if all > 0 => 1.0 - open as f32 / all as f32,
        _ => 0.0,
    };
    let name = text("Tasks")
        .font_size(42.0)
        .max_text_scale(1.3)
        .weight(Weight::BLACK)
        .letter_spacing(-1.6)
        .accessibility_role(Role::Header);
    let open = move || open.get().map(|open| format!("{} open", number(open, 0)));
    let open = text(move || open().unwrap_or_else(|| " ".to_owned()))
        .font_size(17.0)
        .weight(Weight::SEMIBOLD);
    let words = column()
        .align(Align::Start)
        .gap(2.0)
        .child(name)
        .child(open)
        .child(bar(part_done).margin_edges(Insets::top(10.0)));
    let room = Insets::horizontal(20.0) + Insets::top(8.0) + Insets::bottom(20.0 + covered_end);
    let bars = || Insets {
        bottom: 0.0,
        ..safe_area()
    };
    let claw = claw.drawing(CLAW_WIDTH).absolute();
    row()
        .padding_edges(move || bars() + room)
        .margin_edges(Insets::bottom(-covered_end))
        .gradient(look::ground)
        .child(claw.right(-6.0).bottom(-CLAW_UNDER_THE_END))
        .child(words)
}

fn bar(part: impl Fn() -> f32 + 'static) -> Element {
    let [width, height] = BAR;
    let part = sprung(part, MOTION);
    let done = row()
        .width_fraction(part)
        .radius(height / 2.0)
        .background(theme::text);
    row()
        .size(width, height)
        .radius(height / 2.0)
        .background(|| theme::text().with_opacity(0.18))
        .accessibility_hidden()
        .child(done)
}
