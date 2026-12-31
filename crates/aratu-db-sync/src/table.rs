//! Reads and writes the rows of a table by their key, as plain values.

use aratu_db_core::upsert_columns;
use aratu_db_engine::{Error, Transaction, Value};

use crate::plan::TablePlan;

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) values: Vec<Value>,
    pub(crate) deleted_at: Value,
}

pub(crate) fn read(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    key: &Value,
) -> Result<Option<Row>, Error> {
    let columns = table.schema.columns.iter();
    let columns: Vec<_> = columns
        .map(|column| format!("\"{}\"", column.name))
        .collect();
    let sql = format!(
        "SELECT {}, deleted_at FROM \"{}\" WHERE \"{}\" = ?1",
        columns.join(", "),
        table.name(),
        table.schema.primary_key
    );
    let rows = tx.query_in_order::<Vec<Value>>(&sql, [key.clone()])?;
    Ok(rows.into_iter().next().map(|mut values| Row {
        deleted_at: values.pop().unwrap_or_default(),
        values,
    }))
}

#[derive(Default)]
pub(crate) struct Writer {
    columns: Vec<usize>,
    sql: String,
}

impl Writer {
    pub(crate) fn write(
        &mut self,
        tx: &mut Transaction<'_>,
        table: &TablePlan,
        key: Value,
        values: Vec<(usize, Value)>,
    ) -> Result<bool, Error> {
        let columns = values.iter().map(|(column, _)| *column);
        if self.sql.is_empty() || !self.columns.iter().copied().eq(columns.clone()) {
            self.columns = columns.clone().collect();
            let with_key: Vec<_> = [table.key_column()].into_iter().chain(columns).collect();
            self.sql = upsert_columns(table.schema, &with_key);
        }
        let values = values.into_iter().map(|(_, value)| value);
        let params: Vec<_> = [key].into_iter().chain(values).collect();
        tx.execute(&self.sql, params)
            .map(|changes| changes.rows > 0)
    }
}
