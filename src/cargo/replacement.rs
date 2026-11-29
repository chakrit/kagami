//! Cargo's source replacement, which points crates.io at kagami. Cargo reads it only
//! from config files (`docs/spec/ecosystems.md`): a temp file passed with `--config` for
//! `kagami run`, or the user's own `config.toml` for `kagami inject`.

use std::fs;
use std::io::{ErrorKind, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, value};

use super::CargoError;

const SOURCE_NAME: &str = "kagami";

/// The sparse index URL for a server at `addr`; a server listening on every address is
/// reached over loopback.
fn registry_url(addr: SocketAddr) -> String {
    let reachable = match addr.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => {
            SocketAddr::new(Ipv4Addr::LOCALHOST.into(), addr.port())
        }
        IpAddr::V6(ip) if ip.is_unspecified() => {
            SocketAddr::new(Ipv6Addr::LOCALHOST.into(), addr.port())
        }
        _ => addr,
    };

    format!("sparse+http://{reachable}/cargo/index/")
}

/// Writes a config file that holds only the replacement.
pub fn write_replacement(path: &Path, addr: SocketAddr) -> Result<(), CargoError> {
    let mut doc = DocumentMut::new();
    set_replacement(&mut doc, path, addr)?;

    write_atomically(path, &doc.to_string())
}

/// Adds the replacement to an existing cargo config, keeping everything else in it,
/// comments included.
pub fn inject(path: &Path, addr: SocketAddr) -> Result<(), CargoError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(CargoError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut doc: DocumentMut = text.parse().map_err(|source| CargoError::Toml {
        path: path.to_path_buf(),
        source,
    })?;

    set_replacement(&mut doc, path, addr)?;
    write_atomically(path, &doc.to_string())
}

fn set_replacement(doc: &mut DocumentMut, path: &Path, addr: SocketAddr) -> Result<(), CargoError> {
    let source = table_at(doc.as_table_mut(), "source", path)?;
    table_at(source, "crates-io", path)?["replace-with"] = value(SOURCE_NAME);
    table_at(source, SOURCE_NAME, path)?["registry"] = value(registry_url(addr));

    Ok(())
}

/// The table under `key`, created when absent; any other value there is an error, not
/// something to overwrite.
fn table_at<'a>(
    parent: &'a mut Table,
    key: &str,
    path: &Path,
) -> Result<&'a mut Table, CargoError> {
    let not_a_table = || CargoError::NotATable {
        path: path.to_path_buf(),
        key: key.to_string(),
    };
    let item = parent.entry(key).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });

    item.as_table_mut().ok_or_else(not_a_table)
}

fn write_atomically(path: &Path, text: &str) -> Result<(), CargoError> {
    let io = |source| CargoError::Io {
        path: path.to_path_buf(),
        source,
    };
    let dir = path.parent().expect("config files live in a directory");

    fs::create_dir_all(dir).map_err(io)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(io)?;
    temp.write_all(text.as_bytes()).map_err(io)?;
    temp.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unspecified_addresses_become_loopback() {
        let any: SocketAddr = "0.0.0.0:21234".parse().expect("valid");
        let any6: SocketAddr = "[::]:21234".parse().expect("valid");
        let lan: SocketAddr = "192.168.1.5:21234".parse().expect("valid");

        assert_eq!(
            registry_url(any),
            "sparse+http://127.0.0.1:21234/cargo/index/"
        );
        assert_eq!(registry_url(any6), "sparse+http://[::1]:21234/cargo/index/");
        assert_eq!(
            registry_url(lan),
            "sparse+http://192.168.1.5:21234/cargo/index/"
        );
    }

    #[test]
    fn replacement_keeps_other_settings_and_comments() {
        let mut doc: DocumentMut = "# mine\n[build]\njobs = 2\n".parse().expect("valid");
        let addr: SocketAddr = "127.0.0.1:21234".parse().expect("valid");

        set_replacement(&mut doc, Path::new("config.toml"), addr).expect("sets");

        let text = doc.to_string();
        assert!(text.starts_with("# mine\n[build]\njobs = 2\n"));
        assert!(text.contains("[source.crates-io]\nreplace-with = \"kagami\"\n"));
        assert!(text.contains(
            "[source.kagami]\nregistry = \"sparse+http://127.0.0.1:21234/cargo/index/\"\n"
        ));
    }

    #[test]
    fn a_non_table_source_is_an_error() {
        let mut doc: DocumentMut = "source = 1\n".parse().expect("valid");
        let addr: SocketAddr = "127.0.0.1:21234".parse().expect("valid");

        let result = set_replacement(&mut doc, Path::new("config.toml"), addr);

        assert!(matches!(result, Err(CargoError::NotATable { key, .. }) if key == "source"));
    }
}
