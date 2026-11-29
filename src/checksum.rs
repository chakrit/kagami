//! The sha256 checksum that keys every artifact (`docs/spec/caching.md`, "Content
//! addressing").

use sha2::{Digest, Sha256};

/// A lowercase hex sha256, 64 characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Checksum(Box<str>);

impl Checksum {
    /// Admits only 64 lowercase hex digits, the form registry indexes use.
    pub fn parse(text: &str) -> Option<Self> {
        let valid =
            text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));

        valid.then(|| Self(text.into()))
    }

    pub fn compute(data: &[u8]) -> Self {
        Self(format!("{:x}", Sha256::digest(data)).into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn compute_matches_the_known_empty_digest() {
        assert_eq!(Checksum::compute(b"").as_str(), EMPTY);
    }

    #[test]
    fn parse_admits_only_lowercase_hex_of_full_length() {
        assert!(Checksum::parse(EMPTY).is_some());
        assert!(Checksum::parse(&EMPTY.to_uppercase()).is_none());
        assert!(Checksum::parse(&EMPTY[1..]).is_none());
        assert!(Checksum::parse(&format!("{}g", &EMPTY[1..])).is_none());
        assert!(Checksum::parse("../../etc/passwd").is_none());
    }
}
