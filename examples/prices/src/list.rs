//! The list of the prices. It shows what is on the phone, with a network and without one.

use aratu::prelude::*;
use aratu_db::prelude::*;
use aratu_db::{Live, Unsent};

use crate::editor;
use crate::product::{self, Product};

const SIDE: f32 = 16.0;

pub(crate) fn screen(db: Db) -> Element {
    let search = signal(String::new());
    let (edited, is_editing) = (signal(None), signal(false));
    let edit = move |product: Option<Product>| {
        edited.set(product);
        is_editing.set(true);
    };
    let field = Element::from(search_field(search).placeholder("Search"));
    let content = column()
        .fill()
        .child(status(db))
        .child(field.margin(SIDE))
        .child(products(db, search, edit).flex(1.0));
    let page = page("Prices")
        .action(icons::ADD, "New product", move || edit(None))
        .trailing(sign_out(db))
        .filled_by(content);
    let form = move || editor::form(db, edited.get_untracked(), is_editing);
    column().fill().child(page).child(sheet(is_editing, form))
}

fn products(
    db: Db,
    search: Signal<String>,
    edit: impl Fn(Option<Product>) + Copy + 'static,
) -> Element {
    let products = db.pages_with(30, move || {
        let found = search.with(|search| Product::name.contains(search.as_str()));
        let products = db.select::<Product>().filter(found);
        products.order_by(Product::name.asc())
    });
    let unsent = db.unsent::<Product>();
    let row = move |product| product_row(db, product, unsent, edit);
    let list = infinite_list(products, |product| product.id, row);
    let is_loading = signal(false);
    let refresh = move || {
        spawn(async move {
            let _ = db.sync_all().await;
            is_loading.set(false);
        });
    };
    refreshable(list, is_loading, refresh).into()
}

fn product_row(
    db: Db,
    product: Signal<Product>,
    unsent: Live<Unsent<Product>>,
    edit: impl Fn(Option<Product>) + Copy + 'static,
) -> Element {
    let id = move || product.with(|product| product.id);
    let note = memo(move || {
        let mut changes = unsent.get().into_iter();
        let change = changes.find(|change| change.key == id())?;
        Some(change.reason.unwrap_or("Waits for the network".to_owned()))
    });
    let row = move |has_note| {
        let name = move || product.with(|product| product.name.clone());
        let price = move || product.with(|product| format!("{:.2}", product.price));
        let row = list_row(name).value(price);
        let row = row.on_tap(move || edit(Some(product.get_untracked())));
        if has_note {
            row.subtitle(move || note.get()).into()
        } else {
            row.into()
        }
    };
    let row = one_of(move || note.with(Option::is_some), row);
    let delete = swipe_action("Delete", move || product::delete(db, id()));
    swipeable(row)
        .trailing(delete.icon(icons::DELETE).destructive())
        .item(id)
        .into()
}

fn status(db: Db) -> Element {
    let unsent = db.unsent_count();
    let words = move || {
        if db.is_syncing() {
            return "Syncing…".to_owned();
        }
        let waiting = unsent.get().filter(|count| *count > 0);
        let waiting = waiting.map(|count| format!("{} to send", changes(count)));
        if let Some(error) = db.sync_error() {
            let waiting = waiting.unwrap_or_else(|| "Not up to date".to_owned());
            return format!("{waiting}: {error}");
        }
        let synced = || Some(format!("Synced at {}", db.synced_at()?.written("H:mm")));
        waiting.or_else(synced).unwrap_or_default()
    };
    caption(words).margin_edges(Insets::horizontal(SIDE) + Insets::top(8.0))
}

fn changes(count: i64) -> String {
    match count {
        1 => "1 change".to_owned(),
        count => format!("{count} changes"),
    }
}

// What was not sent yet is lost with the rows, so the user is asked first.
fn sign_out(db: Db) -> Element {
    let (unsent, is_asking) = (db.unsent_count(), signal(false));
    let leave = move || {
        spawn(async move { drop(db.reset().await) });
    };
    let ask = move || {
        if unsent.get_untracked().unwrap_or_default() > 0 {
            is_asking.set(true);
        } else {
            leave();
        }
    };
    let question = show(is_asking, move || {
        let count = unsent.get_untracked().unwrap_or_default();
        let title = format!("Lose {}?", changes(count));
        dialog(is_asking, title)
            .message("The server does not have what you wrote last.")
            .action("Sign out", ButtonKind::Danger, leave)
            .action("Stay", ButtonKind::Primary, || {})
            .into()
    });
    let button = button("Sign out").kind(ButtonKind::Plain).small();
    row().child(button.on_tap(ask)).child(question)
}
