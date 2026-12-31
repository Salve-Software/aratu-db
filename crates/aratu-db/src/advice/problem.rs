//! Finds what makes a query slow, by what SQLite tells of its plan.

#[cfg(test)]
mod tests;

use aratu_db_core::DELETED_AT;
use aratu_db_engine::{Error, Transaction, Value};

// A scan of fewer rows is about as fast as an index.
const LARGE_TABLE: usize = 1_000;
const ADD_AN_INDEX: &str = "Add an index of the columns in its filter and order, as in \
    `#[table(index = [project_id, updated_at])]`";

type Step = (i64, i64, i64, String);

#[derive(Clone)]
pub(super) struct Asked {
    pub(super) table: &'static str,
    pub(super) key: &'static str,
    pub(super) sql: String,
    pub(super) params: Vec<Value>,
    pub(super) has_filter: bool,
    pub(super) searched: Vec<&'static str>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Finding {
    Fast,
    Slow(String),
    SlowOnceTheTableIsLarge,
}

enum Problem {
    WithManyRows(String),
    WithManyEqualRows(String, Vec<String>),
}

impl Asked {
    pub(super) fn examine(&self, tx: &mut Transaction<'_>) -> Result<Finding, Error> {
        let sql = format!("EXPLAIN QUERY PLAN {}", self.sql);
        let steps = tx.query::<Step>(&sql, self.params.clone())?.into_iter();
        let plan: Vec<_> = steps.map(|(.., step)| step).collect();
        let Some(problem) = self.problem_in(tx, &plan)? else {
            return Ok(Finding::Fast);
        };
        if self.count_up_to_large(tx)? < LARGE_TABLE {
            return Ok(Finding::SlowOnceTheTableIsLarge);
        }
        match problem {
            Problem::WithManyEqualRows(_, columns) if !self.has_many_equal(tx, &columns)? => {
                Ok(Finding::Fast)
            }
            Problem::WithManyRows(problem) | Problem::WithManyEqualRows(problem, _) => {
                Ok(Finding::Slow(problem))
            }
        }
    }

    fn problem_in(
        &self,
        tx: &mut Transaction<'_>,
        plan: &[String],
    ) -> Result<Option<Problem>, Error> {
        if let Some(problem) = self.scan_or_sort(plan) {
            let problem = format!("{problem}, so it gets slower with every row. {ADD_AN_INDEX}");
            return Ok(Some(Problem::WithManyRows(problem)));
        }
        let Some((step, index)) = plan.iter().find_map(|step| index_in(step)) else {
            return Ok(None);
        };
        let index = self.columns_of(tx, index)?;
        let is_in_the_index = |text: &str| index.iter().any(|column| column == text);
        let outside = self.searched.iter().find(|text| !is_in_the_index(text));
        if let Some(text) = outside.filter(|_| step == "SCAN") {
            let declared = declaration(&index, text);
            return Ok(Some(Problem::WithManyRows(format!(
                "looks into each row of the table for a text in `{text}`. Its index can have the text too, as in {declared}"
            ))));
        }
        let sorts = |step: &String| step.starts_with("USE TEMP B-TREE FOR LAST ");
        if !plan.iter().any(sorts) {
            return Ok(None);
        }
        let (same, declared) = (index.join("` and `"), declaration(&index, self.key));
        let problem = format!(
            "sorts all rows that have the same `{same}`. Its index can have them in order, as in {declared}"
        );
        Ok(Some(Problem::WithManyEqualRows(problem, index)))
    }

    // Without a filter all rows are asked for, and no index finds them sooner.
    fn scan_or_sort(&self, plan: &[String]) -> Option<&'static str> {
        let scans = |step: &String| {
            step.starts_with("SCAN ") && !step.contains(" INDEX ") && !step.contains("json_each")
        };
        let sorts = |step: &String| step.starts_with("USE TEMP B-TREE FOR ORDER BY");
        if plan.iter().any(sorts) {
            Some("sorts all rows that it finds")
        } else if self.has_filter && plan.iter().any(scans) {
            Some("scans the whole table")
        } else {
            None
        }
    }

    fn columns_of(&self, tx: &mut Transaction<'_>, index: &str) -> Result<Vec<String>, Error> {
        let sql = "SELECT name FROM pragma_index_info(?1) WHERE name NOT IN (?2, ?3)";
        tx.query(sql, (index, DELETED_AT, self.key))
    }

    fn count_up_to_large(&self, tx: &mut Transaction<'_>) -> Result<usize, Error> {
        let some = format!("SELECT 1 FROM \"{}\" LIMIT {LARGE_TABLE}", self.table);
        let counts = tx.query(&format!("SELECT count(*) FROM ({some})"), ())?;
        Ok(counts.first().copied().unwrap_or_default())
    }

    fn has_many_equal(&self, tx: &mut Transaction<'_>, columns: &[String]) -> Result<bool, Error> {
        let (table, columns) = (self.table, columns.join("\", \""));
        let groups = format!("SELECT count(*) FROM \"{table}\" GROUP BY \"{columns}\"");
        let largest = tx.query::<usize>(&format!("{groups} ORDER BY 1 DESC LIMIT 1"), ())?;
        Ok(largest.first().is_some_and(|rows| *rows >= LARGE_TABLE))
    }
}

fn index_in(step: &str) -> Option<(&str, &str)> {
    let (before, index) = step.split_once(" USING INDEX ")?;
    Some((before.split(' ').next()?, index.split(' ').next()?))
}

fn declaration(index: &[String], more: &str) -> String {
    format!("`#[table(index = [{}, {more}])]`", index.join(", "))
}
