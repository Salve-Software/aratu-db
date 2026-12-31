//! The sign-in. Each server has another one, so the app does it, and hands the tokens to the database.

use aratu::fetch;
use aratu::net::{Method, Request};
use aratu::prelude::*;
use aratu_db::{Db, Tokens};
use serde::Deserialize;
use serde_json::json;

use crate::product::ADDRESS;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    access_token: String,
    refresh_token: String,
}

async fn sign_in(db: Db, email: String, password: String) -> Result<(), &'static str> {
    let unreachable = "The server cannot be reached.";
    let request = Request::new(Method::Post, format!("{ADDRESS}/auth/login"));
    let request = request.json(&json!({ "email": email, "password": password }));
    let answer = fetch(request.map_err(|_| unreachable)?).await;
    let answer = answer.map_err(|_| unreachable)?;
    if answer.status == 401 {
        return Err("The email or the password is wrong.");
    }
    let answer: Answer = answer.json().map_err(|_| "The server has a problem.")?;
    let tokens = Tokens::new(answer.access_token).refresh(answer.refresh_token);
    db.sign_in(tokens.user(email));
    Ok(())
}

pub(crate) fn screen(db: Db, why: &'static str) -> Element {
    let (email, password) = (signal(String::new()), signal(String::new()));
    let (problem, is_busy) = (signal(None), signal(false));
    let submit = move || {
        is_busy.set(true);
        spawn(async move {
            let signed_in = sign_in(db, email.get_untracked(), password.get_untracked()).await;
            problem.set(signed_in.err());
            is_busy.set(false);
        });
    };
    let is_empty = move || email.with(String::is_empty) || password.with(String::is_empty);
    page("Prices")
        .child(body(why))
        .child(text_field(email).label("Email").autofill(Autofill::Email))
        .child(
            text_field(password)
                .label("Password")
                .secure()
                .error(move || problem.get()),
        )
        .child(
            button("Sign in")
                .on_tap(submit)
                .busy(is_busy)
                .disabled(is_empty),
        )
        .into()
}
