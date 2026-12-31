//! Syncs with the reference server of `react-native-salve-db`. `scripts/test_server.py` starts it, and says where it is.

use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use aratu::fetch;
use aratu::net::{Method, Request, reach_servers};
use aratu_db::prelude::*;
use aratu_db::{Moment, SignIn, TestServer, Tokens, When};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::app::App;

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "users")]
struct User {
    #[column(primary_key)]
    id: i64,
    name: String,
    email: String,
    #[column(updated_at)]
    updated_at: Moment,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "products")]
struct Product {
    #[column(primary_key)]
    id: i64,
    name: String,
    price: f64,
    #[column(updated_at)]
    updated_at: Moment,
}

// The server forgets the tokens of a user who signs in again.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn address() -> Option<String> {
    std::env::var("REFERENCE_SERVER").ok()
}

fn open(name: &str, page: u32) -> Db {
    let users = Rest::<User>::at("/users").page_size(page);
    let products = Rest::<Product>::at("/products")
        .list_query("modified_since={since}&page_size={limit}")
        .page_size(page.min(100));
    let server = Server::at(&address().expect("the address of the server"))
        .when(When::NEVER)
        .credentials(OAuth2::new("/auth/refresh"))
        .table(users.last_write_wins(User::updated_at))
        .table(products.server_wins());
    Db::open_synced(name, tables![User, Product], server)
}

fn user(name: &str, run: &str) -> User {
    User {
        id: new_key(),
        name: name.to_owned(),
        email: format!("{name}@{run}.example.com"),
        updated_at: Moment::now(),
    }
}

async fn log_in(db: Db) {
    let address = address().expect("the address of the server");
    let known = json!({ "email": "demo@salve.dev", "password": "salve-demo-2026" });
    let request = Request::new(Method::Post, format!("{address}/auth/login")).json(&known);
    let answer = fetch(request.expect("a body")).await.expect("an answer");
    let tokens = answer.json::<Json>().expect("two tokens");
    let token = |name: &str| tokens[name].as_str().expect("a token").to_owned();
    db.sign_in(
        Tokens::new(token("accessToken"))
            .refresh(token("refreshToken"))
            .user("demo"),
    );
}

async fn renewals() -> i64 {
    let address = address().expect("the address of the server");
    let answer = fetch(Request::get(format!("{address}/auth/_debug/refreshCount"))).await;
    let answer = answer.expect("an answer").json::<Json>().expect("a count");
    answer["refreshCount"].as_i64().expect("a number")
}

// The server keeps the rows of all runs.
async fn names(db: Db, of_run: &str) -> Vec<String> {
    let users = db.select::<User>().filter(User::email.contains(of_run));
    let users = users.order_by(User::name.asc()).all().await;
    let users = users.expect("the users").into_iter();
    users.map(|user| user.name).collect()
}

#[test]
fn two_phones_have_the_same_rows_after_each_has_synced() {
    if address().is_none() {
        return;
    }
    let _turn = ONE_AT_A_TIME.lock();
    reach_servers();
    let mut app = App::launch(|| open("ana.db", 200), TestServer::default);
    app.run(async |ana| {
        let run: String = new_key();
        log_in(ana).await;
        let ben = open("ben.db", 2);
        log_in(ben).await;
        ana.insert_all(["Ana", "Ben", "Cleo"].map(|name| user(name, &run)).into())
            .await
            .expect("three users");
        let pen = Product {
            id: new_key(),
            name: run.clone(),
            price: 1.5,
            updated_at: Moment::now(),
        };
        ana.insert(pen).await.expect("a product");
        log_in(ana).await;
        let report = ana.sync_all().await.expect("a session");
        assert_eq!((report.sent, report.refused), (4, 0));
        let keys = ana
            .query::<i64>("SELECT min(id) FROM users", ())
            .await
            .expect("the keys");
        assert!(keys[0] > 0, "the server gave no key: {keys:?}");

        log_in(ben).await;
        ben.sync_all().await.expect("a session");
        assert_eq!(names(ben, &run).await, ["Ana", "Ben", "Cleo"]);
        let rename = ben.update::<User>().set(User::name, "Bento");
        rename
            .filter(User::name.eq("Ben"))
            .run()
            .await
            .expect("a change");
        ben.delete::<User>()
            .filter(User::name.eq("Ana").and(User::email.contains(&run)))
            .run()
            .await
            .expect("a deletion");
        ben.delete::<Product>()
            .filter(Product::name.eq(&run))
            .run()
            .await
            .expect("a deletion");
        let report = ben.sync_all().await.expect("a session");
        assert_eq!((report.sent, report.refused), (3, 0));

        log_in(ana).await;
        ana.sync_all().await.expect("a session");
        assert_eq!(names(ana, &run).await, ["Bento", "Cleo"]);
        let pens = ana.select::<Product>().filter(Product::name.eq(&run));
        assert_eq!(pens.count().await, Ok(0));

        let wrong = User {
            email: String::new(),
            ..user("Dora", &run)
        };
        ana.insert(wrong).await.expect("a user");
        let report = ana.sync_all().await.expect("a session");
        assert_eq!((report.sent, report.refused), (0, 1));
        let reasons = ana
            .query::<String>("SELECT error FROM _aratu_db_queue", ())
            .await;
        println!("refused: {}", reasons.expect("a reason")[0]);
    });
}

#[test]
fn a_token_that_expires_is_renewed_once_and_the_user_stays() {
    if address().is_none() {
        return;
    }
    let _turn = ONE_AT_A_TIME.lock();
    reach_servers();
    let mut app = App::launch(|| open("ana.db", 200), TestServer::default);
    app.run(async |ana| {
        log_in(ana).await;
        ana.sync_all().await.expect("a session");
        let before = renewals().await;
        sleep(Duration::from_millis(3_100));
        ana.sync_all()
            .await
            .expect("a session after the token has expired");
        assert_eq!(renewals().await, before + 1);
        assert_eq!(ana.sign_in_state(), SignIn::SignedIn);
        assert_eq!(ana.user_id().as_deref(), Some("demo"));
        let start = Instant::now();
        ana.insert_all(
            (0..200)
                .map(|number| user(&format!("User {number}"), "many"))
                .collect(),
        )
        .await
        .expect("many users");
        let report = ana.sync_all().await.expect("a session");
        println!("{} rows were sent in {:?}", report.sent, start.elapsed());
        let ben = open("ben.db", 100);
        log_in(ben).await;
        let start = Instant::now();
        let report = ben.sync_all().await.expect("a session");
        println!(
            "{} rows were fetched in {:?}",
            report.saved,
            start.elapsed()
        );
        assert!(report.saved >= 200);
    });
}
