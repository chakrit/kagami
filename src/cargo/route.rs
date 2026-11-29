//! The paths cargo requests under `/cargo/`, admitted only in their exact shapes.

use crate::checksum::Checksum;

/// Longest crate name crates.io allows.
const MAX_NAME: usize = 64;
const MAX_VERSION: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub enum Route<'a> {
    /// `index/config.json`
    Config,
    /// `index/<prefix>/<name>`, the path relative to the index root.
    Index(&'a str),
    /// `dl/<crate>/<version>/<sha256>`, the download URL kagami's `config.json` gives.
    Download {
        name: &'a str,
        version: &'a str,
        checksum: Checksum,
    },
}

pub fn parse(rest: &str) -> Option<Route<'_>> {
    if rest == "index/config.json" {
        return Some(Route::Config);
    }
    if let Some(path) = rest.strip_prefix("index/") {
        return index(path).map(Route::Index);
    }

    let mut parts = rest.strip_prefix("dl/")?.split('/');
    let (name, version, sum) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !is_crate_name(name) || !is_version(version) {
        return None;
    }

    Some(Route::Download {
        name,
        version,
        checksum: Checksum::parse(sum)?,
    })
}

/// An index path is admitted only when it is exactly where cargo files that name.
fn index(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    let lowercase = name.bytes().all(|b| !b.is_ascii_uppercase());

    (lowercase && is_crate_name(name) && path == dep_path(name)).then_some(path)
}

/// cargo's index layout: `1/a`, `2/ab`, `3/a/abc`, `ab/cd/abcd`.
pub fn dep_path(name: &str) -> String {
    format!("{}/{name}", prefix(name))
}

/// cargo's `{prefix}`: the directory part of [`dep_path`].
pub fn prefix(name: &str) -> String {
    match name.len() {
        1 => "1".to_string(),
        2 => "2".to_string(),
        3 => format!("3/{}", &name[..1]),
        _ => format!("{}/{}", &name[..2], &name[2..4]),
    }
}

fn is_crate_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= MAX_VERSION
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn dep_path_matches_cargo_for_each_length() {
        assert_eq!(dep_path("a"), "1/a");
        assert_eq!(dep_path("ab"), "2/ab");
        assert_eq!(dep_path("abc"), "3/a/abc");
        assert_eq!(dep_path("serde"), "se/rd/serde");
    }

    #[test]
    fn admits_index_files_only_at_their_own_path() {
        assert_eq!(parse("index/config.json"), Some(Route::Config));
        assert_eq!(
            parse("index/se/rd/serde"),
            Some(Route::Index("se/rd/serde"))
        );
        assert_eq!(parse("index/3/a/abc"), Some(Route::Index("3/a/abc")));
        assert_eq!(parse("index/xx/rd/serde"), None);
        assert_eq!(parse("index/Se/rd/Serde"), None);
        assert_eq!(parse("index/../../etc/passwd"), None);
        assert_eq!(parse("index/se/rd/ser%2fde"), None);
    }

    #[test]
    fn admits_downloads_with_a_name_version_and_checksum() {
        let path = format!("dl/Inflector/0.11.4+build-1/{SUM}");

        let route = parse(&path);

        assert_eq!(
            route,
            Some(Route::Download {
                name: "Inflector",
                version: "0.11.4+build-1",
                checksum: Checksum::parse(SUM).expect("valid"),
            })
        );
    }

    #[test]
    fn rejects_malformed_downloads() {
        assert_eq!(parse(&format!("dl/serde/1.0.0/{SUM}/extra")), None);
        assert_eq!(parse("dl/serde/1.0.0/not-a-checksum"), None);
        assert_eq!(parse(&format!("dl/../1.0.0/{SUM}")), None);
        assert_eq!(parse(&format!("dl/serde/1.0 0/{SUM}")), None);
        assert_eq!(parse(&format!("dl//1.0.0/{SUM}")), None);
    }
}
