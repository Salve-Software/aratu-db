use aratu::Moment;
use aratu_db_engine::Value;

/// Who wins if a row was changed here and on the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The later change, by the column at this position.
    LastWriteWins(usize),
    ServerWins,
    ClientWins,
}

/// One of the two that write a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    App,
    Server,
}

impl Side {
    pub const fn name(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Server => "server",
        }
    }
}

impl Rule {
    pub(crate) fn winner(self, here: Option<i64>, there: Option<i64>, ahead: i64) -> Side {
        match self {
            Self::ServerWins => Side::Server,
            Self::ClientWins => Side::App,
            Self::LastWriteWins(_) => {
                let here = here.map(|here| here.saturating_add(ahead));
                if there.is_some() && there > here {
                    Side::Server
                } else {
                    Side::App
                }
            }
        }
    }

    pub(crate) fn date_of(self, row: &[Value]) -> Option<i64> {
        match self {
            Self::LastWriteWins(column) => row.get(column).and_then(millis),
            Self::ServerWins | Self::ClientWins => None,
        }
    }

    pub(crate) fn date_of_server(self, row: &[(usize, Value)]) -> Option<i64> {
        let date = |clock| row.iter().find(|(column, _)| *column == clock);
        match self {
            Self::LastWriteWins(clock) => date(clock).and_then(|(_, date)| millis(date)),
            Self::ServerWins | Self::ClientWins => None,
        }
    }
}

pub(crate) fn millis(date: &Value) -> Option<i64> {
    match date {
        Value::Integer(millis) => Some(*millis),
        Value::Text(text) => text.parse().ok().map(Moment::unix_millis),
        Value::Null | Value::Real(_) | Value::Blob(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    #[test]
    fn the_later_write_wins_and_the_app_if_both_are_as_late() {
        let rule = Rule::LastWriteWins(0);
        assert_eq!(rule.winner(Some(5), Some(6), 0), Side::Server);
        assert_eq!(rule.winner(Some(6), Some(5), 0), Side::App);
        assert_eq!(rule.winner(Some(5), Some(5), 0), Side::App);
        assert_eq!(rule.winner(Some(5), None, 0), Side::App);
        assert_eq!(rule.winner(None, Some(5), 0), Side::Server);
    }

    #[test]
    fn a_phone_with_a_wrong_clock_does_not_win_by_it() {
        let rule = Rule::LastWriteWins(0);
        let (written, on_server) = (10 * MINUTE, 5 * MINUTE);
        assert_eq!(rule.winner(Some(written), Some(on_server), 0), Side::App);
        let ahead = -10 * MINUTE;
        assert_eq!(
            rule.winner(Some(written), Some(on_server), ahead),
            Side::Server
        );
    }

    #[test]
    fn the_other_rules_do_not_look_at_the_dates() {
        assert_eq!(Rule::ServerWins.winner(Some(6), Some(5), 0), Side::Server);
        assert_eq!(Rule::ClientWins.winner(Some(5), Some(6), 0), Side::App);
    }

    #[test]
    fn a_date_is_a_text_or_milliseconds() {
        let row = [Value::from("2026-12-31T10:00:00.250Z"), Value::Integer(5)];
        assert_eq!(
            Rule::LastWriteWins(0).date_of(&row),
            Some(1_798_711_200_250)
        );
        assert_eq!(Rule::LastWriteWins(1).date_of(&row), Some(5));
        let of_server = [(1, Value::Integer(7))];
        assert_eq!(Rule::LastWriteWins(1).date_of_server(&of_server), Some(7));
        assert_eq!(Rule::LastWriteWins(0).date_of_server(&of_server), None);
    }
}
