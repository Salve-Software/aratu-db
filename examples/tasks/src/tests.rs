use std::time::{Duration, Instant};

use aratu::explorer::{self, Explorer, Phone};
use aratu::{Appearance, Headless, Key, Modifiers};

use super::run;
use super::task::sample_title;

fn open() -> Headless {
    let mut app = Headless::launch(run);
    app.set_display_scale(1.0);
    app.settle();
    app
}

fn add(app: &mut Headless, title: &str) {
    app.tap("New task");
    app.settle();
    app.type_text(title);
    app.tap("Add");
    app.settle();
}

// `settle` alone allows another thread about two seconds, which a busy computer needs more of.
fn add_many(app: &mut Headless) {
    let start = Instant::now();
    app.tap("Add 10,000 tasks");
    while app.find("6,667 open").is_none() && start.elapsed() < Duration::from_mins(1) {
        app.advance(1e-6);
    }
    app.settle();
}

// `Headless::scroll_to` does not wait for the next page, and takes the last row that is there for the end.
fn scroll_until(app: &mut Headless, label: &str) {
    for _ in 0..100 {
        if app.find(label).is_some() {
            return;
        }
        app.drag([200.0, 700.0], [200.0, 300.0], 1.0);
        app.settle();
    }
    panic!("there is no {label}");
}

fn titles(app: &Headless) -> Vec<String> {
    let texts = app.read().into_iter();
    let first_words = texts.filter_map(|text| Some(text.split_once(',')?.0.to_owned()));
    let known = ["Milk", "Bread", "Apples"];
    first_words
        .filter(|title| known.contains(&title.as_str()))
        .collect()
}

#[test]
fn a_new_task_is_the_first_one() {
    let mut app = open();
    assert!(app.find("No tasks").is_some());
    add(&mut app, "Milk");
    add(&mut app, "Bread");
    assert!(app.find("No tasks").is_none());
    assert_eq!(titles(&app), ["Bread", "Milk"]);
    assert!(app.find("2 open").is_some());
}

#[test]
fn a_task_without_a_title_is_not_added() {
    let mut app = open();
    add(&mut app, "  ");
    app.go_back();
    app.settle();
    assert!(app.find("No tasks").is_some());
}

#[test]
fn a_task_can_be_added_on_a_phone_on_its_side() {
    let mut app = open();
    app.tap("New task");
    Phone::OnItsSide.give_to(&mut app);
    app.settle();
    explorer::check(&mut app);
}

#[test]
fn tasks_are_found_by_their_state_and_their_title() {
    let mut app = open();
    for title in ["Milk", "Apples", "Bread"] {
        add(&mut app, title);
    }
    app.tap("Finish Milk");
    app.settle();
    assert!(app.find("2 open").is_some());
    app.tap("Open");
    app.settle();
    assert_eq!(titles(&app), ["Bread", "Apples"]);
    app.tap("Change the order");
    app.settle();
    assert_eq!(titles(&app), ["Apples", "Bread"]);
    app.tap("Done");
    app.settle();
    assert_eq!(titles(&app), ["Milk"]);
    app.tap("All");
    app.tap("Search");
    app.type_text("b");
    app.settle();
    assert_eq!(titles(&app), ["Bread"]);
    app.type_text("x");
    app.settle();
    assert!(app.find("None is like this").is_some());
}

#[test]
fn a_task_tells_when_it_was_changed() {
    let mut app = open();
    add(&mut app, "Milk");
    app.advance(120.0);
    app.tap("Finish Milk");
    app.settle();
    app.tap("Milk");
    app.settle();
    let known = ["Created", "Jan 15, 10:00", "Changed", "Jan 15, 10:02"];
    let texts = app.read();
    assert!(texts.windows(4).any(|texts| texts == known), "{texts:?}");
}

#[test]
fn a_task_is_renamed_finished_and_deleted() {
    let mut app = open();
    add(&mut app, "Milk");
    app.tap("Milk");
    app.settle();
    app.tap("Title");
    app.type_text(" and bread");
    app.tap("Done");
    app.go_back();
    app.settle();
    assert!(app.find("Reopen Milk and bread").is_some());
    app.act("Milk and bread", "Delete");
    app.settle();
    assert!(app.find("No tasks").is_some());
}

#[test]
fn a_task_never_loses_its_title() {
    let mut app = open();
    add(&mut app, "Milk");
    app.tap("Milk");
    app.settle();
    app.tap("Title");
    app.press_key(
        Key::Character('a'),
        Modifiers {
            command: true,
            ..Modifiers::default()
        },
    );
    app.press_key(Key::Backspace, Modifiers::default());
    app.go_back();
    app.settle();
    assert_eq!(titles(&app), ["Milk"]);
}

#[test]
fn a_list_of_many_tasks_loads_them_as_it_is_scrolled() {
    let mut app = open();
    add_many(&mut app);
    assert!(app.find("6,667 open").is_some());
    let far = format!("Finish {}", sample_title(151));
    scroll_until(&mut app, &far);

    app.tap("Search");
    app.type_text("dentist");
    app.settle();
    let first = format!("Finish {}", sample_title(1));
    assert!(app.find(&first).is_some(), "the list is at its start");
}

#[test]
fn a_new_task_is_seen_in_a_list_of_many() {
    let mut app = open();
    add_many(&mut app);
    add(&mut app, "Milk");
    assert_eq!(titles(&app), ["Milk"]);
}

#[test]
fn tasks_are_there_when_the_app_is_opened_again() {
    let mut app = open();
    add(&mut app, "Milk");
    app.relaunch(run);
    app.settle();
    assert_eq!(titles(&app), ["Milk"]);
}

#[test]
fn a_slow_phone_never_says_that_there_are_no_tasks() {
    let mut app = open();
    add(&mut app, "Milk");
    Headless::set_slow_disk(true);
    app.relaunch(run);
    assert!(titles(&app).is_empty() && app.find("No tasks").is_none());
    assert!(app.find("0 open").is_none());
    app.settle();
    assert_eq!(titles(&app), ["Milk"]);
}

#[test]
fn nothing_is_wrong_for_somebody_who_tries_everything() {
    Explorer::new(run).steps(300).explore();
}

#[test]
#[ignore = "only writes the pictures of the README, into target/pictures"]
fn pictures() {
    let mut app = Headless::launch(run);
    app.set_display_scale(1.5);
    app.settle();
    add_many(&mut app);
    app.tap(&format!("Finish {}", sample_title(2)));
    for (appearance, name) in [(Appearance::Light, "light"), (Appearance::Dark, "dark")] {
        app.set_appearance(appearance);
        app.settle();
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures");
        let picture = app.save_picture(format!("{folder}/tasks-{name}.png"));
        picture.expect("a picture");
    }
}
