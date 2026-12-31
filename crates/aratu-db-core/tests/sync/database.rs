use aratu_db_core::{
    CREATE_QUEUE, CREATE_REPLACED, CREATE_WRITER, ColumnKind, ColumnSchema, DefaultValue, Existing,
    RelationSchema, SET_WRITER, Schema, TableSchema, create_triggers, plan_migration,
};
use rusqlite::{Connection, params};

const fn column(name: &'static str, kind: ColumnKind, zero: &'static str) -> ColumnSchema {
    ColumnSchema {
        name,
        kind,
        is_nullable: false,
        default: None,
        zero: Some(zero),
    }
}

pub(crate) const PROJECTS: TableSchema = TableSchema {
    name: "projects",
    primary_key: "id",
    columns: &[
        column("id", ColumnKind::Text, "''"),
        column("name", ColumnKind::Text, "''"),
    ],
    indexes: &[],
    relations: &[],
    clock: None,
    can_recreate: false,
};

pub(crate) const TASKS: TableSchema = TableSchema {
    name: "tasks",
    primary_key: "id",
    columns: &[
        column("id", ColumnKind::Text, "''"),
        ColumnSchema {
            is_nullable: true,
            ..column("project_id", ColumnKind::Text, "''")
        },
        column("title", ColumnKind::Text, "''"),
        ColumnSchema {
            default: Some(DefaultValue {
                source: "3",
                literal: || "3".to_owned(),
            }),
            ..column("priority", ColumnKind::Integer, "0")
        },
        column("updated_at", ColumnKind::Text, "''"),
    ],
    indexes: &[],
    relations: &[RelationSchema {
        column: "project_id",
        parent: "projects",
    }],
    clock: Some("updated_at"),
    can_recreate: false,
};

const COLUMNS: [&str; 4] = ["project_id", "title", "priority", "updated_at"];

pub(crate) type Entry = (String, String, String, i64);

pub(crate) struct Database(pub(crate) Connection);

impl Database {
    pub(crate) fn new() -> Self {
        let connection = Connection::open_in_memory().expect("a database");
        let schema = Schema::new(&[&PROJECTS, &TASKS]);
        let plan = plan_migration(&schema, &Existing::default()).expect("a plan");
        for sql in &plan {
            run(&connection, sql);
        }
        run(&connection, CREATE_QUEUE);
        run(&connection, CREATE_REPLACED);
        run(&connection, CREATE_WRITER);
        let triggers = create_triggers(&PROJECTS, &["name"], None);
        let triggers = triggers.into_iter();
        let all = triggers.chain(create_triggers(&TASKS, &COLUMNS, Some("updated_at")));
        all.for_each(|sql| run(&connection, &sql));
        Self(connection)
    }

    pub(crate) fn run(&self, sql: &str) {
        run(&self.0, sql);
    }

    pub(crate) fn write_as_sync(&self, sql: &str) {
        self.0.execute(SET_WRITER, params![0]).expect("the sync");
        self.run(sql);
        self.0.execute(SET_WRITER, params![1]).expect("the app");
    }

    pub(crate) fn add_task(&self, id: &str) {
        let sql = "INSERT INTO tasks (id, title, updated_at) VALUES (?1, 'Milk', '1')";
        self.0.execute(sql, params![id]).expect("a new task");
    }

    pub(crate) fn queue(&self) -> Vec<Entry> {
        let sql =
            "SELECT table_name, row_key, change, columns FROM _aratu_db_queue ORDER BY position";
        let mut statement = self.0.prepare(sql).expect("the queue");
        let entries = statement.query_map((), |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        });
        entries
            .expect("entries")
            .collect::<Result<_, _>>()
            .expect("entries")
    }

    pub(crate) fn changes(&self) -> Vec<String> {
        self.queue().into_iter().map(|entry| entry.2).collect()
    }

    pub(crate) fn is_synced(&self) {
        self.run("DELETE FROM _aratu_db_queue");
    }

    pub(crate) fn is_sent(&self) {
        self.run("UPDATE _aratu_db_queue SET sent = version");
    }

    pub(crate) fn texts(&self, sql: &str) -> Vec<String> {
        let mut statement = self.0.prepare(sql).expect("a query");
        let texts = statement.query_map((), |row| row.get(0));
        texts
            .expect("texts")
            .collect::<Result<_, _>>()
            .expect("texts")
    }
}

pub(crate) fn entry(table: &str, key: &str, change: &str, columns: i64) -> Entry {
    (table.to_owned(), key.to_owned(), change.to_owned(), columns)
}

fn run(connection: &Connection, sql: &str) {
    let result = connection.execute(sql, ());
    result.unwrap_or_else(|error| panic!("{error}: {sql}"));
}
