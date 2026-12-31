//! Keys for new rows, which no other phone makes.

const HIGHEST_OF_JSON: u64 = 1 << 53;

/// Returns a UUID of the seventh version, which begins with the time. So the keys of later rows are higher, and an index of them
/// is written at its end.
pub fn new_text_key(unix_millis: i64, random: [u64; 2]) -> String {
    let time = unix_millis.max(0).unsigned_abs() << 16;
    let high = time | 0x7000 | random[0] >> 52;
    let low = 1 << 63 | random[1] >> 2;
    let hex = format!("{high:016x}{low:016x}");
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    parts.join("-")
}

/// Returns a number below zero, so that a server can give another one that no row has. JSON has it exactly.
pub fn new_number_key(random: [u64; 2]) -> i64 {
    -1 - (random[0] % HIGHEST_OF_JSON) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    // The example of RFC 9562.
    #[test]
    fn a_text_is_a_uuid_of_the_seventh_version() {
        let random = [0xcc3 << 52, 0x18c4_dc0c_0c07_398f << 2];
        let key = new_text_key(0x017f_22e2_79b0, random);
        assert_eq!(key, "017f22e2-79b0-7cc3-98c4-dc0c0c07398f");
        let highest = new_text_key(0x017f_22e2_79b0, [u64::MAX; 2]);
        assert_eq!(highest, "017f22e2-79b0-7fff-bfff-ffffffffffff");
    }

    #[test]
    fn later_keys_are_higher() {
        let (early, late) = (1_798_711_200_000, 1_798_711_200_001);
        assert!(new_text_key(early, [u64::MAX; 2]) < new_text_key(late, [0; 2]));
    }

    #[test]
    fn a_number_is_below_zero_and_exact_in_json() {
        assert_eq!(new_number_key([0; 2]), -1);
        assert_eq!(new_number_key([u64::MAX; 2]), -(1 << 53));
    }
}
