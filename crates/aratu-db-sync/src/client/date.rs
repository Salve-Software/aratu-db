//! The date in the header of an answer, as `Thu, 31 Dec 2026 10:00:00 GMT`.

use aratu::Moment;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(super) fn read(header: &str) -> Option<Moment> {
    let (_, date) = header.split_once(", ")?;
    let mut parts = date.split(' ');
    let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
    let time = parts.next()?;
    let month = MONTHS.iter().position(|known| *known == month)? + 1;
    format!("{year}-{month:02}-{day}T{time}Z").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_has_the_time_of_the_server() {
        let expected = "2026-12-31T10:00:07Z".parse().ok();
        assert_eq!(read("Thu, 31 Dec 2026 10:00:07 GMT"), expected);
        assert_eq!(read("yesterday"), None);
        assert_eq!(read("Thu, 31 Dez 2026 10:00:07 GMT"), None);
    }
}
