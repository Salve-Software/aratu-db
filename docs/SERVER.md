# What a server has to do

For somebody who writes the server of an app that syncs. `Rest` sends the requests below, which are the same as those of
[react-native-salve-db](https://github.com/Salve-Software/react-native-salve-db). Its
[reference server](https://github.com/Salve-Software/react-native-salve-db/tree/main/packages/salve-db-server) is an example that
runs, and this repository is tested with it.

## The requests

| | Request | Answer |
| --- | --- | --- |
| Fetch what changed | `GET /tasks?updatedAfter=1798711200000&limit=100` | `200` and a list of rows |
| A new row | `POST /tasks` with its columns | `201` and the row, with its `id` |
| A change | `PATCH /tasks/8` with the columns that changed | `200` and the row |
| A deletion | `DELETE /tasks/8` | `204`, or `404` if it is gone already |
| One row, when a user gives up a change | `GET /tasks/8` | `200` and the row, or `404` |
| Another token | `POST /auth/refresh` with `{"refreshToken": "…"}` | `{"accessToken": "…", "refreshToken": "…"}` |

```json
[
  { "id": 7, "title": "Milk", "isDone": false, "updatedAt": 1798711200500, "deletedAt": null },
  { "id": 5, "deletedAt": 1798711200900 }
]
```

A server may do each of these in another way, and the app says so:

| The server has                                    | The app says                                                    |
| ------------------------------------------------- | --------------------------------------------------------------- |
| another query                                     | `.list_query("$filter=changed gt {since}&$top={limit}")`        |
| another address for a row                         | `.item_path("{basePath}({id})")`                                |
| dates as `2026-12-31T10:00:00.000Z`               | `.dates_as_text()`, for what is sent. Both ways are read        |
| `updated_at` in place of `updatedAt`              | `.snake_case()`                                                 |
| another name for one column                       | `.field(Task::title, "TITLE")`                                  |
| other names for the two dates                     | `.date_fields("changed", "removed")`                            |
| the rows inside of something else                 | `.rows_in("data.items", "data")`                                |
| a need for all columns with each change           | `.whole_rows()`                                                 |
| a limit of 50 rows for a page                     | `.page_size(50)`                                                |
| a header of its own                               | `.header("X-Tenant", "7")`, or for all tables on the `Server`   |

## What it has to take care of

1. **The list is ordered by the date of the last change**, which is `deletedAt` for a deleted row, and then by the key. An app
   continues after the last date that it got.
2. **The server sets the dates**, and not the app. Each change needs a new `updatedAt`, also one that is made by another program.
3. **A deleted row stays in the list**, with its `id` and its `deletedAt`, for as long as a phone may be offline. If the server
   forgets it sooner, it stays on the phone.
4. **Rows have different dates.** If more rows have the same one than fit into a page, the app asks for a longer page, with up to
   10,000 rows. More than that it cannot fetch.
5. **A new row is answered with the row**, as the app does not know its key otherwise.
6. **A `POST` with the same `Idempotency-Key` as an earlier one gets the same answer**, and makes no second row. An app sends it
   again if the answer was lost on the way.
7. **An error says why**, as `{"error": "the title is too long"}`, or with `message` or `detail`. The app can show it to the user.

## Two things that are worth it

**Keep the keys of the app.** With `with_keys()` a new row is sent with its `id`, for which `new_key()` makes a UUID. The row has
the same key everywhere then, and cannot be made twice. If it is there already, answer `409`, or the row.

**Send a push without a title when something is new.** An app with the feature `background`, and `push` of Aratu, syncs then,
also while it is closed.

## What an app does with an answer

| Answer                                    | What the app does                                                                      |
| ----------------------------------------- | -------------------------------------------------------------------------------------- |
| none, 408, 425, 429, 502, 503, 504        | tries three times, for which it waits as long as `Retry-After` says, up to 20 seconds. After that it stops, and begins again after a minute, then after two, four and so on, up to an hour |
| 401                                       | gets another token once, and sends the request again                                   |
| 404 to a change                           | takes the row for deleted, and the rule for conflicts decides                          |
| 500                                       | tries three times, and goes on with the next change. After three such changes in a row it stops |
| any other error                           | keeps the change with the reason, and tries it again after 1, 4 and 16 minutes, and so on up to a day |

## Another kind of server

GraphQL, or anything else that does not fit above, needs an [`Adapter`](../crates/aratu-db/src/sync/adapter.rs). It has two
functions: `pull` fetches what changed after a position, which can be any text, and `push` sends a change. The queue, the
conflicts and the tokens are the same as with `Rest`. The tests have two of them:

- [a server that numbers its changes](../crates/aratu-db/tests/sync/adapters.rs), and has no dates
- [a server that tells at another address what was deleted](../crates/aratu-db/tests/sync/two_lists.rs)
