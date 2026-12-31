//! A server with an address for each table, as REST has it.

mod reader;
mod template;

use std::sync::Arc;

use aratu::Moment;
use aratu_db_core::{ColumnKind, TableSchema};
use aratu_db_engine::Value;
use serde_json::{Map, Value as Json};

use crate::SyncError;
use crate::client::{Call, Client};
use crate::json::{Dates, to_json};
use crate::remote::{Answer, Current, Remote};
use crate::row::{Change, Outgoing, Page, ServerRow, key_as_text};
use reader::{Listed, Reader};
use template::{BASE_PATH, Template};

const LIST_GAPS: [&str; 3] = ["since", "limit", "cursorField"];
const ITEM_GAPS: [&str; 2] = [BASE_PATH, "id"];
const MOST_AT_ONCE: u32 = 10_000;
// A server writes the date of a row before others see it, so a row may be there later than one with a later date.
const LATE_BY: i64 = 10_000;
const NOT_FOUND: u16 = 404;
const CONFLICT: u16 = 409;

/// The requests for a table, which are those of `react-native-salve-db` if nothing else is said.
#[derive(Clone, Debug)]
pub struct Rest {
    path: String,
    item: Template,
    list: Template,
    headers: Vec<(String, String)>,
    columns: Vec<usize>,
    sends_keys: bool,
    sends_whole_rows: bool,
    reader: Arc<Reader>,
}

impl Rest {
    /// `path` is that of the list, as `/tasks`.
    pub fn new(table: &'static TableSchema, path: &str) -> Self {
        let known = |text: &str, gaps: &[&str]| Template::parse(text, gaps);
        Self {
            path: path.to_owned(),
            item: known("{basePath}/{id}", &ITEM_GAPS).unwrap_or_else(|_| unreachable!()),
            list: known("updatedAfter={since}&limit={limit}", &LIST_GAPS)
                .unwrap_or_else(|_| unreachable!()),
            headers: Vec::new(),
            columns: Vec::new(),
            sends_keys: false,
            sends_whole_rows: false,
            reader: Arc::new(Reader::new(table)),
        }
    }

    fn change_reader(&mut self, change: impl FnOnce(&mut Reader)) {
        change(Arc::make_mut(&mut self.reader));
    }

    pub fn set_list_query(&mut self, template: &str) -> Result<(), String> {
        self.list = Template::parse(template.trim_start_matches('?'), &LIST_GAPS)?;
        Ok(())
    }

    pub fn set_item_path(&mut self, template: &str) -> Result<(), String> {
        self.item = Template::parse(template, &ITEM_GAPS)?;
        Ok(())
    }

    pub fn add_header(&mut self, name: &str, value: &str) {
        self.headers.push((name.to_owned(), value.to_owned()));
    }

    /// Takes the names of the columns as they are, and not as `updatedAt`.
    pub fn use_snake_case(&mut self) {
        self.change_reader(Reader::use_snake_case);
    }

    pub fn rename(&mut self, column: &str, name: &str) {
        self.change_reader(|reader| reader.rename(column, name));
    }

    /// Sets the names of the date by which a list is ordered, and of the one of a deletion.
    pub fn set_dates(&mut self, changed_at: &str, deleted_at: &str) {
        self.change_reader(|reader| reader.set_dates(changed_at, deleted_at));
    }

    pub fn write_dates_as(&mut self, dates: Dates) {
        self.change_reader(|reader| reader.dates = dates);
    }

    /// Finds the list, and a single row, inside of an answer, as at `data.items`.
    pub fn look_in(&mut self, list: &str, row: &str) {
        self.change_reader(|reader| reader.look_in(list, row));
    }

    pub fn send_keys(&mut self) {
        self.sends_keys = true;
    }

    pub fn send_whole_rows(&mut self) {
        self.sends_whole_rows = true;
    }

    fn with_headers(&self, call: Call) -> Call {
        let headers = self.headers.iter();
        headers.fold(call, |call, (name, value)| call.header(name, value))
    }

    fn list_address(&self, since: &str, limit: u32) -> String {
        let query = self.list.fill(&[
            ("since", since),
            ("limit", &limit.to_string()),
            ("cursorField", &self.reader.changed_at),
        ]);
        format!("{}?{query}", self.path)
    }

    fn item_address(&self, key: &Value) -> String {
        self.item
            .fill(&[(BASE_PATH, &self.path), ("id", &key_as_text(key))])
    }

    async fn rows(&self, client: &Client, since: &str, limit: u32) -> Result<Listed, SyncError> {
        let call = client.get(&self.list_address(since, limit));
        let reader = Arc::clone(&self.reader);
        let call = self.with_headers(call);
        call.read_bytes(move |bytes| reader.rows(bytes)).await
    }

    // The server only gives rows that are later than the cursor. If all rows of a page have the same date, only a longer page
    // gets past them. The last page is read again the next time as far as rows may come late.
    async fn page(
        &self,
        client: &Client,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<Page, SyncError> {
        let start = || self.reader.write_date(Moment::from_unix_millis(0));
        let since = cursor.unwrap_or_else(start);
        let begins_at = Dates::read(&since).map_or(0, Moment::unix_millis);
        let (mut asked, mut known) = (limit, 0);
        loop {
            let rows = self.rows(client, &since, asked).await?;
            let is_full = rows.count >= asked as usize;
            let back = if is_full { 1 } else { LATE_BY };
            let next = rows.newest.map(|newest| newest.unix_millis() - back);
            let next = next.map(|next| Moment::from_unix_millis(next.max(begins_at)));
            let next = next.map(|next| self.reader.write_date(next));
            let has_moved = next.as_ref().is_some_and(|next| *next != since);
            let is_cut = asked > limit && rows.count <= known;
            if has_moved || !is_full && !is_cut {
                return Ok(Page {
                    has_more: is_full && has_moved,
                    cursor: next.filter(|_| has_moved),
                    rows: rows.rows,
                });
            }
            if is_cut || asked >= MOST_AT_ONCE {
                let message = format!("more than {} rows have the same date", rows.count);
                return Err(SyncError::Answer(message));
            }
            known = rows.count;
            asked = (asked * 8).min(MOST_AT_ONCE);
        }
    }

    fn body(&self, sent: &Outgoing) -> Map<String, Json> {
        let columns = self.reader.table.columns;
        let is_sent = |place: usize| {
            sent.change == Change::Insert || self.sends_whole_rows || sent.has_changed(place)
        };
        let places = self.columns.iter().enumerate();
        let sent_columns = places.filter(|(place, _)| is_sent(*place));
        let key = self.reader.key;
        let key = (self.sends_keys && sent.change == Change::Insert).then_some(key);
        let all = key
            .into_iter()
            .chain(sent_columns.map(|(_, column)| *column));
        let fields = all.map(|column| {
            let name = self.reader.name_of(column).to_owned();
            let value = to_json(
                &sent.values[column],
                columns[column].kind,
                self.reader.dates,
            );
            (name, value)
        });
        fields.collect()
    }

    async fn insert(
        &self,
        client: &Client,
        sent: &Outgoing,
    ) -> Result<Option<ServerRow>, SyncError> {
        let call = client.post(&self.path).header("Idempotency-Key", &sent.id);
        let call = self.with_headers(call).json(&self.body(sent))?;
        let row = match self.answered(call).await {
            Err(error)
                if self.sends_keys && sent.is_repeated() && error.status() == Some(CONFLICT) =>
            {
                None
            }
            row => row?,
        };
        if row.is_none() && !self.sends_keys {
            let message =
                "a new row has to be answered with the row, as its key is not known otherwise";
            return Err(SyncError::Answer(message.to_owned()));
        }
        Ok(row)
    }

    async fn update(
        &self,
        client: &Client,
        sent: &Outgoing,
    ) -> Result<Option<ServerRow>, SyncError> {
        let call = client.patch(&self.item_address(&sent.key));
        let call = self.with_headers(call).json(&self.body(sent))?;
        self.answered(call).await
    }

    async fn delete(
        &self,
        client: &Client,
        sent: &Outgoing,
    ) -> Result<Option<ServerRow>, SyncError> {
        let call = self.with_headers(client.delete(&self.item_address(&sent.key)));
        match call.send().await {
            Err(error) if error.status() != Some(NOT_FOUND) => Err(error),
            _ => Ok(None),
        }
    }

    async fn answered(&self, call: Call) -> Result<Option<ServerRow>, SyncError> {
        let reader = Arc::clone(&self.reader);
        call.read_bytes(move |bytes| reader.answered_row(bytes))
            .await
    }
}

impl Remote for Rest {
    fn set_columns(&mut self, columns: &[usize]) {
        self.change_reader(|reader| reader.columns = columns.to_vec());
        self.columns = columns.to_vec();
    }

    fn pull<'a>(
        &'a self,
        client: &'a Client,
        cursor: Option<String>,
        limit: u32,
    ) -> Answer<'a, Page> {
        Box::pin(self.page(client, cursor, limit))
    }

    fn push<'a>(
        &'a self,
        client: &'a Client,
        change: &'a Outgoing,
    ) -> Answer<'a, Option<ServerRow>> {
        match change.change {
            Change::Insert => Box::pin(self.insert(client, change)),
            Change::Update => Box::pin(self.update(client, change)),
            Change::Delete => Box::pin(self.delete(client, change)),
        }
    }

    fn replaces_keys(&self) -> bool {
        !self.sends_keys
    }

    fn current<'a>(&'a self, client: &'a Client, key: Value) -> Answer<'a, Current> {
        Box::pin(async move {
            let call = self.with_headers(client.get(&self.item_address(&key)));
            match self.answered(call).await {
                Ok(row) => Ok(row.map_or(Current::Unknown, Current::Row)),
                Err(error) if error.status() == Some(NOT_FOUND) => Ok(Current::Gone),
                Err(error) => Err(error),
            }
        })
    }
}

/// Returns whether a column can have the date of the last write.
pub fn is_date(kind: ColumnKind) -> bool {
    matches!(kind, ColumnKind::DateTime | ColumnKind::Integer)
}
