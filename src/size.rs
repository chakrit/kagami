//! Byte sizes, written as `"512MB"` or `"5GB"` (`docs/spec/caching.md`, "Policy block").
//! Units are decimal: 1KB is 1000 bytes.

const UNITS: [(&str, u64); 5] = [
    ("TB", 1_000_000_000_000),
    ("GB", 1_000_000_000),
    ("MB", 1_000_000),
    ("KB", 1_000),
    ("B", 1),
];

/// Parses a size such as `"20GB"`; `None` when the text is not one.
pub fn parse(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let (number, factor) = UNITS
        .iter()
        .find_map(|(unit, factor)| trimmed.strip_suffix(unit).map(|n| (n, *factor)))?;
    let digits = number.trim();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    digits.parse::<u64>().ok()?.checked_mul(factor)
}

/// Writes a size in the largest unit that keeps it at or above 1, one decimal place.
pub fn format(bytes: u64) -> String {
    let (unit, factor) = UNITS
        .iter()
        .find(|(_, factor)| bytes >= *factor)
        .copied()
        .unwrap_or(("B", 1));

    match factor {
        1 => format!("{bytes}B"),
        _ => format!("{:.1}{unit}", bytes as f64 / factor as f64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_unit() {
        assert_eq!(parse("512MB"), Some(512_000_000));
        assert_eq!(parse("5GB"), Some(5_000_000_000));
        assert_eq!(parse("2 TB"), Some(2_000_000_000_000));
        assert_eq!(parse("10KB"), Some(10_000));
        assert_eq!(parse("7B"), Some(7));
    }

    #[test]
    fn formats_in_the_largest_fitting_unit() {
        assert_eq!(format(0), "0B");
        assert_eq!(format(999), "999B");
        assert_eq!(format(1_500_000), "1.5MB");
        assert_eq!(format(5_000_000_000), "5.0GB");
    }

    #[test]
    fn rejects_text_that_is_not_a_size() {
        assert_eq!(parse("GB"), None);
        assert_eq!(parse("5"), None);
        assert_eq!(parse("1.5GB"), None);
        assert_eq!(parse("-1GB"), None);
        assert_eq!(parse("5gb"), None);
        assert_eq!(parse("99999999999TB"), None);
    }
}
