//! Puts together a row that the app and the server changed. A column that only one of them changed is not a conflict.

use aratu_db_engine::Value;

use crate::rule::Side;

pub(crate) struct Here<'a> {
    pub(crate) values: &'a [Value],
    pub(crate) as_sent: Option<&'a [Value]>,
    pub(crate) waiting_columns: &'a [usize],
    pub(crate) clock_column: Option<usize>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Merged {
    pub(crate) of_server: Vec<(usize, Value)>,
    pub(crate) is_waiting: bool,
    pub(crate) is_conflict: bool,
}

impl Here<'_> {
    fn is_changed(&self, column: usize) -> bool {
        if !self.waiting_columns.contains(&column) {
            return false;
        }
        let is_same = |sent: &[Value]| sent[column] == self.values[column];
        !self.as_sent.is_some_and(is_same)
    }

    // A server that answers with what it got has not changed the column.
    fn only_repeats(&self, column: usize, theirs: &Value) -> bool {
        self.as_sent.is_some_and(|sent| sent[column] == *theirs)
    }
}

pub(crate) fn merge(here: &Here<'_>, server: &[(usize, Value)], winner: Side) -> Merged {
    let mut merged = Merged {
        of_server: Vec::new(),
        is_waiting: false,
        is_conflict: false,
    };
    let known = |column: usize| server.iter().any(|(known, _)| *known == column);
    let is_clock = |column: usize| here.clock_column == Some(column);
    let mut waiting = here
        .waiting_columns
        .iter()
        .filter(|column| !is_clock(**column));
    merged.is_waiting = waiting.any(|column| here.is_changed(*column) && !known(*column));
    for (column, theirs) in server.iter().filter(|(column, _)| !is_clock(*column)) {
        let mine = &here.values[*column];
        if mine == theirs {
            continue;
        }
        if here.is_changed(*column) {
            let is_conflict = !here.only_repeats(*column, theirs);
            merged.is_conflict |= is_conflict;
            if !is_conflict || winner == Side::App {
                merged.is_waiting = true;
                continue;
            }
        }
        merged.of_server.push((*column, theirs.clone()));
    }
    if !merged.is_waiting {
        let clock = server.iter().find(|(column, _)| is_clock(*column));
        merged.of_server.extend(clock.cloned());
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE: usize = 1;
    const DONE: usize = 2;
    const CLOCK: usize = 3;

    fn row(title: &str, done: i64, clock: i64) -> [Value; 4] {
        [1.into(), title.into(), done.into(), clock.into()]
    }

    fn of_server(title: &str, done: i64, clock: i64) -> Vec<(usize, Value)> {
        let values = row(title, done, clock).into_iter().enumerate();
        values.skip(1).collect()
    }

    fn here<'a>(values: &'a [Value], sent: Option<&'a [Value]>, waiting: &'a [usize]) -> Here<'a> {
        Here {
            values,
            as_sent: sent,
            waiting_columns: waiting,
            clock_column: Some(CLOCK),
        }
    }

    #[test]
    fn columns_that_only_one_side_changed_are_both_kept() {
        let mine = row("Bread", 0, 5);
        let merged = merge(
            &here(&mine, None, &[TITLE, CLOCK]),
            &of_server("Milk", 1, 9),
            Side::App,
        );
        assert_eq!(merged.of_server, [(DONE, 1.into())]);
        assert!(merged.is_waiting && merged.is_conflict);
    }

    #[test]
    fn the_server_replaces_what_the_app_changed_if_it_wins() {
        let mine = row("Bread", 0, 5);
        let merged = merge(
            &here(&mine, None, &[TITLE, CLOCK]),
            &of_server("Milk", 0, 9),
            Side::Server,
        );
        assert_eq!(
            merged.of_server,
            [(TITLE, "Milk".into()), (CLOCK, 9.into())]
        );
        assert!(!merged.is_waiting && merged.is_conflict);
    }

    #[test]
    fn the_same_change_on_both_sides_is_no_conflict_and_needs_no_request() {
        let mine = row("Bread", 0, 5);
        for winner in [Side::App, Side::Server] {
            let merged = merge(
                &here(&mine, None, &[TITLE, CLOCK]),
                &of_server("Bread", 0, 9),
                winner,
            );
            assert_eq!(merged.of_server, [(CLOCK, 9.into())]);
            assert!(!merged.is_waiting && !merged.is_conflict);
        }
    }

    #[test]
    fn what_the_user_changed_during_the_request_stays_whoever_wins() {
        let (sent, mine) = (row("Mil", 0, 5), row("Milk", 0, 6));
        for winner in [Side::App, Side::Server] {
            let here = here(&mine, Some(&sent), &[TITLE, CLOCK]);
            let merged = merge(&here, &of_server("Mil", 1, 9), winner);
            assert_eq!(merged.of_server, [(DONE, 1.into())]);
            assert!(merged.is_waiting && !merged.is_conflict);
        }
    }

    #[test]
    fn a_server_that_changed_what_it_got_conflicts_with_a_later_change() {
        let (sent, mine) = (row("milk", 0, 5), row("milk!", 0, 6));
        let here = here(&mine, Some(&sent), &[TITLE, CLOCK]);
        let merged = merge(&here, &of_server("Milk", 0, 9), Side::Server);
        assert_eq!(merged.of_server[0], (TITLE, "Milk".into()));
        assert!(!merged.is_waiting && merged.is_conflict);
    }

    #[test]
    fn a_column_that_the_server_does_not_tell_of_still_waits() {
        let mine = row("Bread", 0, 5);
        let merged = merge(
            &here(&mine, None, &[TITLE, CLOCK]),
            &[(DONE, 0.into())],
            Side::Server,
        );
        assert!(merged.is_waiting && merged.of_server.is_empty());
    }
}
