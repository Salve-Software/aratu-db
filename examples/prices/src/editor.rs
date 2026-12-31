//! What is written of a product, for a new one and for one that is there.

use std::ops::RangeInclusive;

use aratu::prelude::*;
use aratu_db::Db;

use crate::product::{self, Product};

const PRICES: RangeInclusive<f64> = 0.0..=1_000_000.0;

pub(crate) fn form(db: Db, edited: Option<Product>, is_open: Signal<bool>) -> Element {
    let (id, name, price) = match edited {
        Some(product) => (Some(product.id), product.name, Some(product.price)),
        None => (None, String::new(), None),
    };
    let (name, price) = (signal(name), signal(price));
    let save = move || {
        let name = name.with_untracked(|name| name.trim().to_owned());
        let price = price.get_untracked().unwrap_or_default();
        match id {
            Some(id) => product::change(db, id, &name, price),
            None => product::add(db, &name, price),
        }
        is_open.set(false);
    };
    let is_incomplete = move || {
        let has_name = name.with(|name| !name.trim().is_empty());
        !has_name || price.get().is_none()
    };
    let what = if id.is_some() {
        "Change the product"
    } else {
        "New product"
    };
    column()
        .gap(16.0)
        .child(heading(what))
        .child(text_field(name).label("Name"))
        .child(number_field(price, PRICES).label("Price").decimals(2))
        .child(button("Save").on_tap(save).disabled(is_incomplete))
}
