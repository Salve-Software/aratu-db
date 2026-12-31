use aratu_db_engine::{Database, Error, Transaction, Value};

use crate::app::{app_with_notes, wait};

const IS_ITSELF: &str = "SELECT 1 FROM notes WHERE id = ?1";

fn current(tx: &mut Transaction<'_>, value: impl Into<Value>) -> Result<Value, Error> {
    Ok(tx.query::<Value>("SELECT ?@0", [value.into()])?.remove(0))
}

fn replace(database: &Database) {
    drop(database.transaction(|tx| {
        tx.follow_replaced(vec![IS_ITSELF.to_owned(), IS_ITSELF.to_owned()]);
        tx.replace(0, 11.into(), 17.into());
        tx.replace(0, "a".into(), "b".into());
        Ok(())
    }));
}

#[test]
fn a_parameter_is_the_value_that_took_the_place_of_another() {
    let (mut app, database) = app_with_notes(&[]);
    replace(&database);
    let found = database.transaction(|tx| {
        let known = (current(tx, 11)?, current(tx, "a")?);
        let others = (current(tx, 12)?, current(tx, "11")?, current(tx, 11.0)?);
        let of_other_groups = tx.query::<(i64, i64)>("SELECT ?@1, ?@7", (11, 11))?;
        let beside_others = tx.query::<(i64, i64, i64)>("SELECT ?, ?@0, ?", (11, 11, 11))?;
        Ok((known, others, of_other_groups, beside_others))
    });
    let known = (17.into(), "b".into());
    let others = (12.into(), "11".into(), 11.0.into());
    let expected = (known, others, vec![(11, 11)], vec![(11, 17, 11)]);
    assert_eq!(wait(&mut app, found), Ok(expected));
}

#[test]
fn each_value_of_a_list_is_the_one_that_counts_now() {
    let (mut app, database) = app_with_notes(&[]);
    replace(&database);
    let list = |json: &'static str| {
        database.transaction(move |tx| tx.query::<String>("SELECT ?@0[]", (json,)))
    };
    let mixed = list(r#"["a", 11, "c", 12, null, 1.5]"#);
    let expected = r#"["b",17,"c",12,null,1.5]"#.to_owned();
    assert_eq!(wait(&mut app, mixed), Ok(vec![expected]));
    for same in [r#"["c",  12]"#, "[]", "a"] {
        let found = list(same);
        assert_eq!(wait(&mut app, found), Ok(vec![same.to_owned()]));
    }
}

#[test]
fn a_value_that_is_there_again_is_itself() {
    let (mut app, database) = app_with_notes(&["one"]);
    drop(database.transaction(|tx| {
        tx.follow_replaced(vec![IS_ITSELF.to_owned()]);
        tx.replace(0, 1.into(), 7.into());
        Ok(())
    }));
    let found = database.transaction(|tx| {
        let before = (current(tx, 1)?, tx.current(0, 1.into())?);
        tx.execute("DELETE FROM notes WHERE id = 1", ())?;
        let list = tx.query::<String>("SELECT ?@0[]", ("[1]",))?;
        Ok((before, (current(tx, 1)?, tx.current(0, 1.into())?), list))
    });
    let expected = (
        (1.into(), 1.into()),
        (7.into(), 7.into()),
        vec!["[7]".into()],
    );
    assert_eq!(wait(&mut app, found), Ok(expected));
}

#[test]
fn an_undone_transaction_takes_a_replaced_value_back() {
    let (mut app, database) = app_with_notes(&[]);
    replace(&database);
    for undone in [
        |tx: &mut Transaction<'_>| tx.replace(0, 11.into(), 18.into()),
        |tx: &mut Transaction<'_>| tx.replace(0, 12.into(), 19.into()),
        |tx: &mut Transaction<'_>| tx.forget_replaced(),
    ] {
        let failed = database.transaction::<()>(move |tx| {
            undone(tx);
            Err(Error::Cancelled("no".into()))
        });
        assert!(wait(&mut app, failed).is_err());
        let found = database.transaction(|tx| Ok((current(tx, 11)?, current(tx, 12)?)));
        assert_eq!(wait(&mut app, found), Ok((17.into(), 12.into())));
    }
}

#[test]
fn all_values_are_themselves_once_they_are_forgotten() {
    let (mut app, database) = app_with_notes(&[]);
    replace(&database);
    let found = database.transaction(|tx| {
        tx.forget_replaced();
        Ok((current(tx, 11)?, current(tx, "a")?))
    });
    assert_eq!(wait(&mut app, found), Ok((11.into(), "a".into())));
}
