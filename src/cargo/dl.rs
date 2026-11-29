//! A registry's `dl` template, expanded as cargo expands it (cargo's registry-index
//! docs: with no marker present, `/{crate}/{version}/download` is appended).

use super::route::prefix;
use crate::checksum::Checksum;

const MARKERS: [&str; 5] = [
    "{crate}",
    "{version}",
    "{prefix}",
    "{lowerprefix}",
    "{sha256-checksum}",
];

pub fn expand(template: &str, name: &str, version: &str, checksum: &Checksum) -> String {
    if !MARKERS.iter().any(|marker| template.contains(marker)) {
        return format!("{template}/{name}/{version}/download");
    }

    let dir = prefix(name);
    template
        .replace("{crate}", name)
        .replace("{version}", version)
        .replace("{prefix}", &dir)
        .replace("{lowerprefix}", &dir.to_lowercase())
        .replace("{sha256-checksum}", checksum.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum() -> Checksum {
        Checksum::compute(b"")
    }

    #[test]
    fn appends_the_default_path_without_markers() {
        let url = expand("https://static.crates.io/crates", "serde", "1.0.0", &sum());

        assert_eq!(url, "https://static.crates.io/crates/serde/1.0.0/download");
    }

    #[test]
    fn fills_every_marker() {
        let template =
            "https://m.example/{lowerprefix}/{prefix}/{crate}-{version}?h={sha256-checksum}";

        let url = expand(template, "Serde", "1.0.0", &sum());

        assert_eq!(
            url,
            format!(
                "https://m.example/se/rd/Se/rd/Serde-1.0.0?h={}",
                sum().as_str()
            )
        );
    }
}
