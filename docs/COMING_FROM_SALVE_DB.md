# Coming from react-native-salve-db

Each feature of [react-native-salve-db](https://github.com/Salve-Software/react-native-salve-db) and what to use instead,
including its open pull requests #147 and #68. Features marked **planned** do not exist yet.

## Tables

| react-native-salve-db                        | aratu-db                                                                                 |
| -------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `satisfies ISchemaDefinition<Task>`          | `#[derive(Deserialize, Table)]` on `struct Task`                                         |
| `name`                                       | `#[table(name = "tasks")]`                                                               |
| `version`                                    | not needed: changes are detected ([ADR-0003](adrs/adr-0003-migrations-without-versions.md)) |
| `primaryKey`                                 | `#[column(primary_key)]`                                                                 |
| `text`, `integer`, `real`, `boolean`, `blob` | `String`, `i64` and smaller, `f64`, `bool`, `Vec<u8>`                                    |
| `datetime`                                   | `Moment` ([ADR-0005](adrs/adr-0005-dates-as-text.md)), and also `Date` and `Time`        |
| a union of strings, as `'food' \| 'other'`   | an enum with `#[derive(ColumnEnum)]`                                                     |
| `nullable`                                   | `Option<…>`                                                                              |
| `unique`, `default`                          | `#[column(unique)]`, `#[column(default = …)]`                                            |
| `indexes`                                    | `#[column(index)]`, or `#[table(index = [a, b], unique = [c, d])]`                       |
| `relations`                                  | `#[column(references = Project)]`                                                        |
| `deletedAt`                                  | `deleted_at`, in every table                                                             |
| `updatedAt: Date.now()` in each write        | `#[column(updated_at)]`, which `update` and `delete` set                                 |
| dropping the table for another primary key   | `#[table(recreate)]`                                                                     |

## Queries

| react-native-salve-db                        | aratu-db                                                                   |
| -------------------------------------------- | -------------------------------------------------------------------------- |
| `Database.configure`, `Database.register`    | `Db::open("app.db", tables![Project, Task])`                               |
| `useDatabaseReady()`                         | `db.is_ready()` and `db.error()`; queries do not have to wait              |
| `Database.select(TaskSchema)`                | `db.select::<Task>()`                                                      |
| `.where(…)`                                  | `.filter(…)`, as `where` is a reserved word in Rust                        |
| `.orderBy('title', 'desc')`                  | `.order_by(Task::title.desc())`, which can be called again                 |
| `.limit(20)`, `.offset(20)`                  | the same                                                                   |
| `.columns(['id', 'title'])`                  | `.columns((Task::id, Task::title))`, or a struct with `#[derive(Row)]`     |
| `.toSQL()`                                   | `.to_sql()`                                                                |
| `.execute()`                                 | `.all().await`, `.first().await`                                           |
| `eq`, `ne`, `gt`, `gte`, `lt`, `lte`, `like` | `Task::title.eq(…)` and so on; `contains` is for a search field            |
| `inArray`, `isNull`, `isNotNull`             | `in_array`, `is_null`, `is_not_null`                                       |
| `and`, `or`, `not`                           | `.and(…)`, `.or(…)` and `!`, or `and([…])` and `or([…])` for a list        |
| `Database.count(TaskSchema)`                 | `db.select::<Task>().count().await`, or `.live_count()`                    |
| `Database.insert(TaskSchema).values(task)`   | `db.insert(task)`                                                          |
| `.values(tasks)`, up to 500                  | `db.insert_all(tasks)`, without a maximum                                  |
| `.onConflictDoUpdate()`                      | `db.upsert(task)`, which also restores a deleted row                       |
| `Database.update(TaskSchema).set({ … })`     | `db.update::<Task>().set(Task::title, "…")`                                |
| `Database.delete(TaskSchema)`                | `db.delete::<Task>()`                                                      |
| an update or a deletion without `where`      | `.every_row()`, so that it cannot happen by mistake                        |
| `Database.transaction((tx) => …)`            | `db.transaction(\|tx\| …)`                                                 |
| `Database.execute(sql, params)`              | `db.query(sql, params)` or `db.execute(sql, params)`                       |
| an index and a limit are required            | neither is ([ADR-0004](adrs/adr-0004-queries-without-an-index.md))         |

## Screens

| react-native-salve-db                        | aratu-db                                                                  |
| -------------------------------------------- | ------------------------------------------------------------------------- |
| `useQuery`                                   | `.live()`, which returns a `Live<Task>`                                   |
| `deps`, and variables in `where`             | a signal, a memo or a closure as the value                                |
| no render when the rows did not change (#147) | the same                                                                 |
| an unchanged row keeps its identity (#147)   | the key of the row in `list_of`                                           |
| another order or filter in the same list     | `db.live_with(\|\| …)` and `db.pages_with(30, \|\| …)`, whose closure reads signals |
| `useInfiniteQuery`, by keyset (#147)         | `.pages(30)`, and `infinite_list` to show them ([ADR-0006](adrs/adr-0006-a-list-without-an-end.md)) |
| `fetchNextPage`, `hasNextPage`               | `fetch_next_page()`, `has_next_page()`, `is_fetching_next_page()`         |
| one page, read once                          | `.limit(30).after(last_row).all()`                                        |
| `liveQueryThrottleMs` (#147)                 | not needed: writes are joined for up to 8 ms ([measurements](benchmarks/2026-12-30-imports.md)) |
| `subscribeToChanges`                         | `db.on_change(\|tables\| …)`, or `db.on_change_of::<Task>(\|\| …)`          |

## Sync, account and Studio

All of it is **planned**: `sync`, `syncAll`, conflict rules, sync triggers, `background`, `credentials`, `logout`, `reset`,
`setCurrentUser` and `currentUser`, `useSyncStatus` (#68), and Studio.

The R8 rules and the pod header of #147 are not needed, as Aratu's tool builds the app.
