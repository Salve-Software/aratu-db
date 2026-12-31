//! The table of the products, and the server that it syncs with.

use aratu_db::Moment;
use aratu_db::prelude::*;
use serde::Deserialize;

pub(crate) const ADDRESS: &str = match option_env!("PRICES_SERVER") {
    Some(address) => address,
    None => "http://localhost:4000",
};

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "products", index = [name])]
pub(crate) struct Product {
    #[column(primary_key)]
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) price: f64,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}

pub(crate) fn open_database() -> Db {
    let products = Rest::<Product>::at("/products")
        .list_query("modified_since={since}&page_size={limit}")
        .last_write_wins(Product::updated_at);
    let server = Server::at(ADDRESS)
        .credentials(OAuth2::new("/auth/refresh"))
        .table(products);
    Db::open_synced("prices.db", tables![Product], server)
}

pub(crate) fn add(db: Db, name: &str, price: f64) {
    db.insert(Product {
        id: new_key(),
        name: name.to_owned(),
        price,
        updated_at: Moment::now(),
    });
}

pub(crate) fn change(db: Db, id: i64, name: &str, price: f64) {
    db.update::<Product>()
        .set(Product::name, name)
        .set(Product::price, price)
        .filter(Product::id.eq(id))
        .run();
}

pub(crate) fn delete(db: Db, id: i64) {
    db.delete::<Product>().filter(Product::id.eq(id)).run();
}
