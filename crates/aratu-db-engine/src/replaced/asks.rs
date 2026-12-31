//! Finds the parameters of a statement that ask for the value that counts now, and writes them as SQLite knows them.

const MARK: &str = "?@";
const OF_A_LIST: &str = "[]";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) param: usize,
    pub(super) group: usize,
    pub(super) is_list: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Asks {
    pub(crate) sql: String,
    pub(super) places: Vec<Place>,
}

impl Asks {
    pub(crate) fn of(sql: &str) -> Option<Self> {
        if !sql.contains(MARK) {
            return None;
        }
        let (mut written, mut places) = (String::with_capacity(sql.len()), Vec::new());
        let (mut params, mut copied, mut quote) = (0, 0, None);
        for (at, letter) in sql.char_indices() {
            if let Some(open) = quote {
                quote = Some(open).filter(|open| *open != letter);
            } else if matches!(letter, '\'' | '"') {
                quote = Some(letter);
            } else if letter == '?' {
                if let Some((place, length)) = Place::read(&sql[at..], params) {
                    written.push_str(&sql[copied..=at]);
                    copied = at + length;
                    places.push(place);
                }
                params += 1;
            }
        }
        written.push_str(&sql[copied..]);
        let sql = written;
        (!places.is_empty()).then_some(Self { sql, places })
    }
}

impl Place {
    fn read(text: &str, param: usize) -> Option<(Self, usize)> {
        let rest = text.strip_prefix(MARK)?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let group = rest[..digits].parse().ok()?;
        let is_list = rest[digits..].starts_with(OF_A_LIST);
        let length = MARK.len() + digits + if is_list { OF_A_LIST.len() } else { 0 };
        let place = Self {
            param,
            group,
            is_list,
        };
        Some((place, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(sql: &str, places: &[(usize, usize, bool)]) -> Asks {
        let places = places.iter().map(|&(param, group, is_list)| Place {
            param,
            group,
            is_list,
        });
        Asks {
            sql: sql.to_owned(),
            places: places.collect(),
        }
    }

    #[test]
    fn each_place_has_the_number_of_its_parameter() {
        let found =
            Asks::of("UPDATE a SET b = ?, c = ?@12 WHERE d = ?@0 AND e IN json_each(?@3[])");
        let sql = "UPDATE a SET b = ?, c = ? WHERE d = ? AND e IN json_each(?)";
        let places = [(1, 12, false), (2, 0, false), (3, 3, true)];
        assert_eq!(found, Some(asks(sql, &places)));
    }

    #[test]
    fn texts_and_names_stay_as_they_are() {
        let found = Asks::of("SELECT '?@1', 'it''s ?@1', \"what?\", \"'\" FROM a WHERE id = ?@1");
        let sql = "SELECT '?@1', 'it''s ?@1', \"what?\", \"'\" FROM a WHERE id = ?";
        assert_eq!(found, Some(asks(sql, &[(0, 1, false)])));
    }

    #[test]
    fn a_statement_that_does_not_ask_is_left_alone() {
        for sql in ["SELECT ?, ?2", "SELECT '?@1'", "SELECT ?@name", "SELECT ?@"] {
            assert_eq!(Asks::of(sql), None, "{sql}");
        }
    }
}
