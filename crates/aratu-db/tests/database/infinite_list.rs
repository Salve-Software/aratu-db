use std::cell::RefCell;
use std::rc::Rc;

use aratu::{Element, Headless, Signal, signal, text};
use aratu_db::prelude::*;
use aratu_db::{Order, Pages};

use crate::tables::{Project, Task, task};

// What a list expects of a row until it has measured it.
const ROW: f32 = 64.0;
const VIEW: [f32; 2] = [300.0, 500.0];

struct List {
    app: Headless,
    db: Db,
    tasks: Pages<Task>,
    position: Signal<f64>,
}

fn tasks(numbers: impl Iterator<Item = u32>) -> Vec<Task> {
    let title = |number| format!("Task {number}");
    let tasks = numbers.map(|number| task(&format!("{number:05}"), &title(number)));
    tasks.collect()
}

fn list_of_tasks(count: u32, page: u32) -> List {
    let bind = |list: Element, position| list.position(position);
    open_list(count, page, || Task::id.asc(), bind)
}

fn open_list(
    count: u32,
    page: u32,
    order: impl Fn() -> Order<Task> + 'static,
    bind: impl FnOnce(Element, Signal<f64>) -> Element + 'static,
) -> List {
    let shown = Rc::new(RefCell::new(None));
    let place = Rc::clone(&shown);
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        let db = Db::open("list.db", tables![Project, Task]);
        db.insert_all(tasks(10_000..10_000 + count));
        let tasks = db.pages_with(page, move || db.select::<Task>().order_by(order()));
        let position = signal(0.0);
        *place.borrow_mut() = Some((db, tasks, position));
        let row = |task: Signal<Task>| text(move || task.get().title).height(ROW);
        let list = infinite_list(tasks, |task| task.id.clone(), row);
        bind(list, position).fill()
    });
    app.settle();
    let (db, tasks, position) = shown.borrow_mut().take().expect("the list");
    List {
        app,
        db,
        tasks,
        position,
    }
}

impl List {
    fn count(&self) -> usize {
        self.tasks.with(Vec::len)
    }

    fn scroll_to(&mut self, position: f32) {
        self.position.set(position.into());
        self.app.settle();
    }

    fn insert_above(&mut self, count: u32) {
        self.db.insert_all(tasks(0..count));
        self.app.settle();
    }

    // On iOS a screen reader is also told of the rows next to those.
    fn in_sight(&self) -> Vec<(String, f32)> {
        let elements = self.app.elements().into_iter();
        let texts = elements.filter(|element| element.label.starts_with("Task"));
        let rows = texts.map(|text| (text.label, text.frame[1]));
        rows.filter(|(_, top)| *top > -ROW && *top < VIEW[1])
            .collect()
    }
}

#[test]
fn the_next_page_comes_before_the_end_is_in_sight_and_no_sooner() {
    let mut list = list_of_tasks(200, 40);
    assert_eq!(list.count(), 40);
    list.scroll_to(1_200.0);
    assert_eq!(list.count(), 40, "860 points are left");
    list.scroll_to(1_300.0);
    assert_eq!(list.count(), 80, "760 points were left");
    for _ in 0..10 {
        list.scroll_to(f32::INFINITY);
    }
    assert_eq!(list.count(), 200);
    assert!(!list.tasks.has_next_page());
}

#[test]
fn small_pages_come_until_they_reach_past_the_screen() {
    let list = list_of_tasks(200, 5);
    let left = |count: f32| count * ROW - VIEW[1];
    let count = list.count() as f32;
    assert!(left(count) > 800.0 && left(count - 5.0) <= 800.0, "{count}");
}

#[test]
fn a_list_of_few_rows_loads_nothing_more() {
    let list = list_of_tasks(3, 40);
    assert_eq!((list.count(), list.in_sight().len()), (3, 3));
    assert!(!list.tasks.is_fetching_next_page());
}

#[test]
fn what_is_in_sight_stays_in_place_when_rows_come_above() {
    let mut list = list_of_tasks(200, 40);
    list.scroll_to(1_230.0);
    let (before, count) = (list.in_sight(), list.count());
    assert_eq!(before[0].0, "Task 10019");
    list.insert_above(500);
    assert_eq!(list.in_sight(), before);
    assert_eq!(list.count(), count + 500);
}

#[test]
fn a_list_at_its_start_shows_new_rows_and_stays_as_long_as_it_was() {
    let mut list = list_of_tasks(200, 40);
    list.insert_above(1_000);
    assert_eq!(list.in_sight()[0], ("Task 0".into(), 0.0));
    assert_eq!(list.count(), 40);

    list.scroll_to(100.0);
    list.scroll_to(0.0);
    list.insert_above(0);
    assert_eq!(list.count(), 40);
}

#[test]
fn another_query_shows_its_first_rows_and_the_same_one_keeps_the_place() {
    let (is_descending, is_touched) = (signal(false), signal(0));
    let order = move || {
        is_touched.get();
        if is_descending.get() {
            Task::id.desc()
        } else {
            Task::id.asc()
        }
    };
    let mut list = open_list(200, 40, order, |list, _| list);
    list.app.drag([150.0, 450.0], [150.0, 20.0], 0.2);
    list.app.settle();
    let before = list.in_sight();
    assert_ne!(before[0].0, "Task 10000");
    is_touched.set(1);
    list.app.settle();
    assert_eq!(list.in_sight(), before);
    is_descending.set(true);
    list.app.settle();
    assert_eq!(list.in_sight()[0], ("Task 10199".into(), 0.0));
    assert_eq!(list.count(), 40);
}
