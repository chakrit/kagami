//! `kagami.toml`: where it is found, what it says, and the defaults when there is none
//! (`docs/spec/config.md`).

mod vars;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use reqwest::Url;
use serde::Deserialize;

use crate::paths::Paths;
use crate::size;

pub const FILE_NAME: &str = "kagami.toml";

/// The name under which a source list names the public registry itself.
pub const PUBLIC: &str = "public";

const CRATES_IO_INDEX: &str = "https://index.crates.io/";
const DEFAULT_LAYER: &str = "disk";
const SOURCE_LAYER: &str = "source";
const LOCAL_DEFAULT_MAX_SIZE: u64 = 5_000_000_000;
const MEMORY_DEFAULT_MAX_SIZE: u64 = 512_000_000;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{}: no such config file", path.display())]
    Missing { path: PathBuf },
    #[error("{}: {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: {source}", path.display())]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("{}: environment variable {name} is not set", path.display())]
    UnsetVar { path: PathBuf, name: String },
    #[error("{}: `layers` names `{name}`, which has no [layer.{name}]", path.display())]
    UnknownLayer { path: PathBuf, name: String },
    #[error("{}: `layers` lists `{name}` twice", path.display())]
    DuplicateLayer { path: PathBuf, name: String },
    #[error("{}: the source layer `{name}` must come last in `layers`", path.display())]
    SourceNotLast { path: PathBuf, name: String },
    #[error("{}: layer `{name}` has kind `{kind}`; supported kinds are `memory`, `local` and `source`", path.display())]
    LayerKind {
        path: PathBuf,
        name: String,
        kind: String,
    },
    #[error("{}: layer `{name}` is a memory layer and takes no `path`", path.display())]
    MemoryPath { path: PathBuf, name: String },
    #[error("{}: layer `{name}` is a source layer and takes no `path` or `cache`", path.display())]
    SourceSettings { path: PathBuf, name: String },
    #[error("{}: layer `{name}` has max_size `{value}`, which is not a size such as \"5GB\"", path.display())]
    BadSize {
        path: PathBuf,
        name: String,
        value: String,
    },
    #[error("{}: [sources.cargo] lists mirror `{name}`, which has no [mirrors.{name}]", path.display())]
    UnknownMirror { path: PathBuf, name: String },
    #[error("{}: mirror `{name}` has kind `{kind}`; supported kinds are `cargo`", path.display())]
    MirrorKind {
        path: PathBuf,
        name: String,
        kind: String,
    },
    #[error("{}: mirror `{name}` lists no urls", path.display())]
    NoMirrorUrls { path: PathBuf, name: String },
    #[error("{}: mirror `{name}` has url `{url}`, which is not an http or https URL", path.display())]
    BadMirrorUrl {
        path: PathBuf,
        name: String,
        url: String,
    },
}

/// Where the effective configuration came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    File(PathBuf),
    Defaults,
}

impl Origin {
    /// Identifies the configuration across processes, so commands find the server that
    /// runs with the same config (`docs/spec/cli.md`, "Run file").
    pub fn key(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Defaults => "defaults".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub origin: Origin,
    /// The cache layers in lookup order, without the source layer.
    pub layers: Vec<CacheLayer>,
    /// The end of the chain; without it a miss in every layer is a miss.
    pub source: Option<Source>,
    /// Layers the file defines but the `layers` list leaves out: kept for later, not read.
    pub unused: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CacheLayer {
    pub name: String,
    pub kind: CacheKind,
    pub mode: Mode,
    pub max_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheKind {
    /// Held by one server process, gone when it exits.
    Memory,
    Local {
        path: PathBuf,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Never evict; writes that would pass `max_size` are not stored.
    Full,
    /// Evict least recently used artifacts to make room.
    #[default]
    Lru,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Lru => "lru",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    /// Cargo upstreams in the order they are tried.
    pub cargo: Vec<Upstream>,
}

#[derive(Debug, Clone)]
pub struct Upstream {
    /// The mirror name the config gave it, or [`PUBLIC`].
    pub name: String,
    /// The registry's index root, ending in `/`.
    pub url: Url,
}

/// Finds and loads the config per `docs/spec/config.md`, "Finding the config".
pub fn load(
    paths: &Paths,
    flag: Option<&Path>,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<Config, ConfigError> {
    match find(paths, flag)? {
        Some(path) => load_file(paths, path, env),
        None => Ok(defaults(paths)),
    }
}

fn find(paths: &Paths, flag: Option<&Path>) -> Result<Option<PathBuf>, ConfigError> {
    if let Some(path) = flag {
        let given = paths.cwd.join(path);
        return match given.is_file() {
            true => Ok(Some(given)),
            false => Err(ConfigError::Missing { path: given }),
        };
    }

    let nearest = paths
        .cwd
        .ancestors()
        .map(|dir| dir.join(FILE_NAME))
        .find(|candidate| candidate.is_file());
    let user = Some(paths.config.join(FILE_NAME)).filter(|candidate| candidate.is_file());

    Ok(nearest.or(user))
}

fn defaults(paths: &Paths) -> Config {
    Config {
        origin: Origin::Defaults,
        layers: vec![default_local(DEFAULT_LAYER, paths)],
        source: Some(Source {
            name: SOURCE_LAYER.to_string(),
            cargo: vec![public_cargo()],
        }),
        unused: Vec::new(),
    }
}

fn default_local(name: &str, paths: &Paths) -> CacheLayer {
    CacheLayer {
        name: name.to_string(),
        kind: CacheKind::Local {
            path: paths.cache.clone(),
        },
        mode: Mode::Lru,
        max_size: LOCAL_DEFAULT_MAX_SIZE,
    }
}

fn public_cargo() -> Upstream {
    Upstream {
        name: PUBLIC.to_string(),
        url: Url::parse(CRATES_IO_INDEX).expect("the crates.io index URL is valid"),
    }
}

fn load_file(
    paths: &Paths,
    path: PathBuf,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<Config, ConfigError> {
    let path = path.canonicalize().map_err(|source| ConfigError::Read {
        path: path.clone(),
        source,
    })?;
    let text = std::fs::read_to_string(&path).map_err(|source| ConfigError::Read {
        path: path.clone(),
        source,
    })?;

    let mut table: toml::Table = text.parse().map_err(|source| ConfigError::Parse {
        path: path.clone(),
        source,
    })?;
    let unused = take_unused_layers(&mut table);
    let table = vars::substitute(table, env).map_err(|unset| ConfigError::UnsetVar {
        path: path.clone(),
        name: unset.0,
    })?;
    let raw = RawFile::deserialize(table).map_err(|source| ConfigError::Parse {
        path: path.clone(),
        source,
    })?;

    Validator { paths, path }.validate(raw, unused)
}

/// Removes the `[layer.<name>]` tables the `layers` list leaves out and returns their names. They are kept
/// in the file for later, like commented-out code, so nothing in them is substituted
/// or checked (chakrit, 2026-11-29). A malformed list is left for serde to report.
fn take_unused_layers(table: &mut toml::Table) -> Vec<String> {
    let listed: Vec<String> = table
        .get("layers")
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let Some(tables) = table.get_mut("layer").and_then(toml::Value::as_table_mut) else {
        return Vec::new();
    };

    let unused: Vec<String> = tables
        .keys()
        .filter(|name| !listed.contains(name))
        .cloned()
        .collect();
    tables.retain(|name, _| listed.iter().any(|entry| entry == name));
    unused
}

// -- the file as written; serde parses, `Validator` checks --

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawFile {
    layers: Vec<String>,
    layer: BTreeMap<String, RawLayer>,
    sources: RawSources,
    mirrors: BTreeMap<String, RawMirror>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawLayer {
    kind: String,
    path: PathBuf,
    cache: Option<RawCache>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawCache {
    mode: Mode,
    max_size: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawSources {
    cargo: RawSourceList,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawSourceList {
    mirrors: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawMirror {
    kind: String,
    urls: Vec<String>,
}

struct Validator<'a> {
    paths: &'a Paths,
    path: PathBuf,
}

impl Validator<'_> {
    fn validate(self, raw: RawFile, unused: Vec<String>) -> Result<Config, ConfigError> {
        let cargo = self.cargo_upstreams(&raw.sources.cargo, &raw.mirrors)?;
        if raw.layers.is_empty() {
            return Ok(self.default_chain(cargo, unused));
        }
        self.check_listing(&raw.layers, &raw.layer)?;
        let (layers, source) = self.chain(&raw.layers, &raw.layer, cargo)?;

        Ok(Config {
            origin: Origin::File(self.path),
            layers,
            source,
            unused,
        })
    }

    /// A file with an empty `layers` list keeps the default chain with its own upstreams.
    fn default_chain(self, cargo: Vec<Upstream>, unused: Vec<String>) -> Config {
        let base = defaults(self.paths);
        let source = Source {
            name: SOURCE_LAYER.to_string(),
            cargo,
        };

        Config {
            origin: Origin::File(self.path),
            layers: base.layers,
            source: Some(source),
            unused,
        }
    }

    fn check_listing(
        &self,
        order: &[String],
        layers: &BTreeMap<String, RawLayer>,
    ) -> Result<(), ConfigError> {
        let mut seen = HashSet::new();
        if let Some(name) = order.iter().find(|name| !seen.insert(name.as_str())) {
            return Err(ConfigError::DuplicateLayer {
                path: self.path.clone(),
                name: name.clone(),
            });
        }

        match order.iter().find(|name| !layers.contains_key(*name)) {
            Some(name) => Err(ConfigError::UnknownLayer {
                path: self.path.clone(),
                name: name.clone(),
            }),
            None => Ok(()),
        }
    }

    fn chain(
        &self,
        order: &[String],
        layers: &BTreeMap<String, RawLayer>,
        cargo: Vec<Upstream>,
    ) -> Result<(Vec<CacheLayer>, Option<Source>), ConfigError> {
        let mut caches = Vec::new();
        let mut source = None;

        for name in order {
            let layer = &layers[name];
            if let Some(Source { name: earlier, .. }) = &source {
                return Err(ConfigError::SourceNotLast {
                    path: self.path.clone(),
                    name: earlier.clone(),
                });
            }
            match layer.kind.as_str() {
                "memory" => caches.push(self.memory(name, layer)?),
                "local" => caches.push(self.local(name, layer)?),
                "source" => source = Some(self.source(name, layer, cargo.clone())?),
                other => {
                    return Err(ConfigError::LayerKind {
                        path: self.path.clone(),
                        name: name.clone(),
                        kind: other.to_string(),
                    });
                }
            }
        }

        Ok((caches, source))
    }

    fn memory(&self, name: &str, raw: &RawLayer) -> Result<CacheLayer, ConfigError> {
        if !raw.path.as_os_str().is_empty() {
            return Err(ConfigError::MemoryPath {
                path: self.path.clone(),
                name: name.to_string(),
            });
        }

        let (mode, max_size) = self.policy(name, raw, MEMORY_DEFAULT_MAX_SIZE)?;
        Ok(CacheLayer {
            name: name.to_string(),
            kind: CacheKind::Memory,
            mode,
            max_size,
        })
    }

    fn local(&self, name: &str, raw: &RawLayer) -> Result<CacheLayer, ConfigError> {
        let dir = self.path.parent().unwrap_or(Path::new("/"));
        let path = match raw.path.as_os_str().is_empty() {
            true => self.paths.cache.clone(),
            false => dir.join(&raw.path),
        };

        let (mode, max_size) = self.policy(name, raw, LOCAL_DEFAULT_MAX_SIZE)?;
        Ok(CacheLayer {
            name: name.to_string(),
            kind: CacheKind::Local { path },
            mode,
            max_size,
        })
    }

    /// The layer's `[layer.<name>.cache]` policy, with its kind's default size.
    fn policy(
        &self,
        name: &str,
        raw: &RawLayer,
        default_max: u64,
    ) -> Result<(Mode, u64), ConfigError> {
        let Some(cache) = &raw.cache else {
            return Ok((Mode::default(), default_max));
        };
        if cache.max_size.is_empty() {
            return Ok((cache.mode, default_max));
        }

        let max_size = size::parse(&cache.max_size).ok_or_else(|| ConfigError::BadSize {
            path: self.path.clone(),
            name: name.to_string(),
            value: cache.max_size.clone(),
        })?;
        Ok((cache.mode, max_size))
    }

    fn source(
        &self,
        name: &str,
        raw: &RawLayer,
        cargo: Vec<Upstream>,
    ) -> Result<Source, ConfigError> {
        if !raw.path.as_os_str().is_empty() || raw.cache.is_some() {
            return Err(ConfigError::SourceSettings {
                path: self.path.clone(),
                name: name.to_string(),
            });
        }

        Ok(Source {
            name: name.to_string(),
            cargo,
        })
    }

    fn cargo_upstreams(
        &self,
        list: &RawSourceList,
        mirrors: &BTreeMap<String, RawMirror>,
    ) -> Result<Vec<Upstream>, ConfigError> {
        if list.mirrors.is_empty() {
            return Ok(vec![public_cargo()]);
        }

        let per_name = list
            .mirrors
            .iter()
            .map(|name| self.mirror_upstreams(name, mirrors))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(per_name.into_iter().flatten().collect())
    }

    fn mirror_upstreams(
        &self,
        name: &str,
        mirrors: &BTreeMap<String, RawMirror>,
    ) -> Result<Vec<Upstream>, ConfigError> {
        if name == PUBLIC {
            return Ok(vec![public_cargo()]);
        }
        let Some(mirror) = mirrors.get(name) else {
            return Err(ConfigError::UnknownMirror {
                path: self.path.clone(),
                name: name.to_string(),
            });
        };
        if mirror.kind != "cargo" {
            return Err(ConfigError::MirrorKind {
                path: self.path.clone(),
                name: name.to_string(),
                kind: mirror.kind.clone(),
            });
        }
        if mirror.urls.is_empty() {
            return Err(ConfigError::NoMirrorUrls {
                path: self.path.clone(),
                name: name.to_string(),
            });
        }

        mirror
            .urls
            .iter()
            .map(|url| {
                let url = index_root(url).ok_or_else(|| ConfigError::BadMirrorUrl {
                    path: self.path.clone(),
                    name: name.to_string(),
                    url: url.clone(),
                })?;
                Ok(Upstream {
                    name: name.to_string(),
                    url,
                })
            })
            .collect()
    }
}

/// Parses an index root URL, adding the trailing `/` that relative joins need.
fn index_root(text: &str) -> Option<Url> {
    let with_slash = match text.ends_with('/') {
        true => text.to_string(),
        false => format!("{text}/"),
    };
    let url = Url::parse(&with_slash).ok()?;

    matches!(url.scheme(), "http" | "https").then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_root_adds_the_trailing_slash() {
        let url = index_root("https://mirror.example/cargo").expect("valid");

        assert_eq!(url.as_str(), "https://mirror.example/cargo/");
    }

    #[test]
    fn index_root_rejects_other_schemes() {
        assert!(index_root("ftp://mirror.example/").is_none());
        assert!(index_root("not a url").is_none());
    }
}
