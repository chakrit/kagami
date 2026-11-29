# Ecosystems

Status: draft

From the brief: npm, Python, Ruby, Go, Rust, "Whatever else that's popular".

For each ecosystem kagami serves the registry's own protocol, passes upstream's
responses through unedited ([`caching.md`](caching.md), "Two cache classes"), and tells
`kagami env` which variables point the tools at it. Downloads reach kagami through the
tool's own mirror settings, never by editing the URLs an index carries. Intended: one port serves every ecosystem, each under its own path prefix (such
as `/cargo/`), named when the ecosystem is built; kagami answers a tool's conditional
requests (`If-None-Match`, `If-Modified-Since`) with 304 when the index is unchanged.

The tool settings were checked on 2026-11-29 against each tool's docs, or its
source where the docs are silent (marked "source"). The protocol notes come from memory
and are **unverified**: check them against the registry's docs before implementing.

| Ecosystem | Protocol kagami serves                                                | Pointing the tool at kagami                                                                         | How downloads reach kagami                                                                                                     |
| --------- | --------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Go        | GOPROXY protocol; `@v/<ver>.info/.mod/.zip` immutable                 | `GOPROXY`                                                                                           | same host: GOPROXY paths are relative                                                                                          |
| npm       | registry JSON (packuments) and tarballs                               | `npm_config_registry` (npm); `pnpm_config_registry` (pnpm); `YARN_NPM_REGISTRY_SERVER` (Yarn Berry) | npm: `replace-registry-host` (default `npmjs`) fetches `registry.npmjs.org` URLs from the configured registry; pnpm: unchecked |
| Python    | PEP 503 simple HTML and PEP 691 JSON; files served from a second host | `PIP_INDEX_URL` (pip); `UV_DEFAULT_INDEX` (uv; `UV_INDEX_URL` is deprecated)                        | pip: unchecked (PyPI file links name `files.pythonhosted.org`); uv: preview proxy indexes                                      |
| Ruby      | compact index (`/versions`, `/info/<gem>`) and `/gems/*.gem`          | `BUNDLE_MIRROR__HTTPS://RUBYGEMS__ORG/` (source)                                                    | same host: the compact index links relative paths (unverified)                                                                 |
| Rust      | sparse index and crate downloads                                      | source replacement, not settable by env; `kagami inject` or the shim's `--config`                   | kagami's own `config.json` `dl`, which every sparse registry serves for itself                                                 |

Cargo's docs mark every `source.*` key "Environment: not supported", so cargo needs a
config file or `cargo --config <file>` ([`cli.md`](cli.md), "How `kagami run`
injects").

### Cargo

Built 2026-11-29. Kagami serves cargo's sparse protocol under `/cargo/`:

| Path                                   | Answer                                                                                         |
| -------------------------------------- | ---------------------------------------------------------------------------------------------- |
| `/cargo/index/config.json`             | kagami's own: `dl` is `<base>/cargo/dl/{crate}/{version}/{sha256-checksum}`, no `api`          |
| `/cargo/index/<prefix>/<name>`         | the upstream's index file, fetched once per server process, with an `ETag`, and 304 on a match |
| `/cargo/dl/<crate>/<version>/<sha256>` | the `.crate`, from the first layer that holds that checksum, else from upstream                |

`<base>` is the scheme and host the tool used to reach kagami. Because the download URL
carries the checksum, kagami needs no index lookup to key an artifact, and a layer only
ever holds bytes that match their key. Upstream downloads use each upstream's own
`config.json` `dl`, expanded as cargo does (cargo's registry-index docs: the markers
`{crate}`, `{version}`, `{prefix}`, `{lowerprefix}`, `{sha256-checksum}`; with none
present, `/{crate}/{version}/download` is appended). An index path is admitted only in
the exact lowercase layout cargo uses (`1/a`, `2/ab`, `3/a/abc`, `ab/cd/abcd`).

Cargo reads 404, 410 and 451 as not found, 304 as "cache valid", and stores the `ETag`
or `Last-Modified` of a 200 for its next conditional request (checked 2026-11-29,
cargo's `src/sources/registry/http_remote.rs`). Without `api`, `cargo publish` and
`cargo search` do not go through kagami; publishing is a non-goal.

Notes per tool:

- pnpm does not read `npm_config_*` variables (pnpm docs: "Use `pnpm_config_*`
  environment variables instead").
- The Bundler variable name holds `:` and `/`, so a shell `export` cannot set it;
  `kagami run` sets it on the child process directly (Bundler `settings.rb`, source).
- Go's checksum database can stay direct or be proxied.

Plain `http://127.0.0.1` decides whether `kagami run` stays zero-config:

| Tool       | Plain HTTP on loopback                                                                          |
| ---------- | ----------------------------------------------------------------------------------------------- |
| cargo      | accepted: `sparse+http://` works with no flag (cargo's own test registry uses it; source)       |
| pip        | accepted: loopback is in pip's secure origins, no `--trusted-host` needed (source)              |
| uv         | accepted: no flag needed; `--allow-insecure-host` "is only applicable to HTTPS connections"     |
| Go         | accepted: "`GOPROXY` URLs may have the schemes `https`, `http`, or `file`"                      |
| Yarn Berry | rejected unless the host is listed in `unsafeHttpWhitelist`, which has no loopback default      |
| npm        | accepted: `strict-ssl` applies only "when making requests to the registry via https" (source)   |
| pnpm       | accepted: loopback http counts as a secure transport (`crates/network/src/auth/url.rs`, source) |
| Bundler    | accepted: no scheme check on mirrors; Bundler's own tests use an http mirror (source)           |

Lockfiles, checked 2026-11-29 in each tool's source:

- npm: `resolved` in `package-lock.json` is copied from the packument's `dist.tarball`
  (pacote `lib/registry.js`), so a rewritten tarball URL would land in the lockfile.
  npm's `replace-registry-host` (default `npmjs`) swaps `registry.npmjs.org` in recorded
  URLs for the configured registry when fetching (arborist `reify.js`), so an unchanged
  packument keeps `https://registry.npmjs.org/...` in the lockfile and still downloads
  through the configured registry. Unchecked: whether that swap keeps a path prefix
  such as `/npm/`.
- pnpm: `pnpm-lock.yaml` stores only the integrity when the tarball URL can be rebuilt
  from the name, version and configured registry, and the full URL otherwise
  (`crates/lockfile/src/resolution.rs`); so a kagami-shaped tarball URL stays out of
  the lockfile, while an unchanged npmjs.org URL is written in full.
- uv: `uv.lock` records the index URL and file URLs (`crates/uv-lock`), so
  `UV_DEFAULT_INDEX` pointed at kagami puts kagami's URL in the lockfile. uv 0.13.10
  added preview proxy indexes (`[[proxy-index]]` with `proxy-for = "pypi"`) that keep
  the upstream URLs in the lockfile; they need a config file and
  `--preview-features proxy-index`.
- Bundler: the mirror applies only when fetching; `Gemfile.lock` keeps the original
  `https://rubygems.org/` remote.
- `Cargo.lock` records the crates.io source under source replacement, so cargo is
  unaffected.

Kagami passes packuments through unedited, so npm's lockfile keeps
`https://registry.npmjs.org/...`. Unchecked, before building npm: whether pnpm fetches an
unedited npmjs.org tarball URL from the configured registry; if not, pnpm downloads
around the cache unless a pnpm setting covers it.

## Build order

Ecosystems are built in this order (chakrit, 2026-11-29):

1. Rust (cargo): "cargo first to basically self-dogfood"
2. npm
3. Python
4. Go
5. Ruby
6. Java
7. "everything else"

Java has no protocol notes yet; they are added here before it is built.

## Container registries

Kagami also caches container registries (chakrit, 2026-11-29: "docker support we still
should support docker registry caches tho, but not the `kagami run` use case."). It is
built last, after everything else (chakrit, 2026-11-29: "after, last even").

- Protocol: the OCI distribution API (`/v2/…` manifests and blobs). Blobs are addressed
  by digest, which fits the content-addressed artifact store ([`caching.md`](caching.md));
  manifests fetched by tag are an index, fetched once per server process.
- Pointing the tool at kagami is the operator's job in the container daemon's own
  config (Docker's `registry-mirrors`, containerd's registry hosts config), not
  `kagami run` or `kagami inject`. Docker's `registry-mirrors` applies only to Docker
  Hub (Docker docs: "Only the central Hub can be mirrored").
