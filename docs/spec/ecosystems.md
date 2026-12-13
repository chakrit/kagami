# Ecosystems

Status: draft

From the brief: npm, Python, Ruby, Go, Rust, "Whatever else that's popular".

## Attaching to tools

Kagami attaches to a tool only through that tool's own mirror or proxy facility. It
never replaces the tool's default registry or index (chakrit, 2026-11-29: "why the hell
would you even think to replace the default index in the first place?"), and it passes
upstream's responses through unedited wherever it can ([`caching.md`](caching.md), "Two
cache classes"). So the tool's source of record, and with it the lockfile, stays the public
registry. `kagami env`, `kagami run` and `kagami inject` set the facility
([`cli.md`](cli.md), "Environment commands").

Checked 2026-11-29 in each tool's docs and source (npm 11.21.3, pnpm 12.24.0, uv
0.13.10), pnpm and Gradle again on 2026-12-13 and uv's variables from uv's source
(0.13.15), not yet run against a live server:

| Tool    | Its own mirror or proxy facility                                                  | Set by                                                  | Lockfile records                                                                                                                     | Fit                                                                                                                               |
| ------- | --------------------------------------------------------------------------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------- |
| cargo   | source replacement, documented for "Mirroring" (cargo book, "Source replacement") | config file only (`--config` via the shim, or `inject`) | the crates.io source (`src/sources/replaced.rs`)                                                                                     | built; see "Cargo" below                                                                                                          |
| Go      | `GOPROXY`, Go's module proxy protocol (go.dev/ref/mod, "GOPROXY protocol")        | `GOPROXY`                                               | no proxy URL in `go.mod` or `go.sum`                                                                                                 | clean                                                                                                                             |
| Bundler | `mirror.https://rubygems.org` (`bundle config`, "Mirrors of gem sources")         | `BUNDLE_MIRROR__HTTPS://RUBYGEMS__ORG/`                 | `remote: https://rubygems.org/`                                                                                                      | clean                                                                                                                             |
| npm     | `registry`, with `replace-registry-host` (default `npmjs`)                        | `npm_config_registry`                                   | `https://registry.npmjs.org/...`                                                                                                     | clean                                                                                                                             |
| pnpm    | `registry` only; no `replace-registry-host` equivalent                            | `pnpm_config_registry`, at kagami's `/pnpm/`            | only the integrity: kagami's packuments name each tarball at pnpm's own URL for the configured registry                              | clean, with `dist.tarball` rewritten in pnpm's packuments (see below)                                                             |
| uv      | `[[proxy-index]]` with `proxy-for` (preview, uv 0.13.10+)                         | the `UV_PROXY_INDEX` variables (uv 0.13.13+)            | the upstream index and file URLs                                                                                                     | clean, with file URLs rewritten onto kagami's `artifact-base-url` (see below)                                                     |
| Gradle  | Maven `settings.xml` mirrors, `org.gradle.mirror.maven.settings` (incubating)     | `M2_HOME` and `GRADLE_OPTS` (`-D`)                      | `group:artifact:version` only, no URL (`gradle.lockfile`)                                                                            | clean; Gradle 9.8+ only (see below)                                                                                               |

How each one routes downloads:

- npm: when fetching, `replace-registry-host` swaps the protocol, host and port of a
  `registry.npmjs.org` tarball URL for the configured registry's and keeps the
  registry's path prefix, so with registry `http://127.0.0.1:2000/npm/` the tarball is
  fetched from `http://127.0.0.1:2000/npm/react/-/react-18.2.0.tgz` (arborist
  `reify.js`, `#registryResolved`). The swap applies to the fetch only; the lockfile
  keeps the packument's npmjs.org URL.
- pnpm: the resolver copies `dist.tarball` as given and installs fetch that URL
  unchanged (`crates/resolving-npm-resolver`, `crates/deps-restorer`), so an unedited
  packument sends tarball downloads straight to registry.npmjs.org. A lockfile entry
  stores the integrity alone only when `dist.tarball` is the URL pnpm builds for the
  configured registry (`npm_tarball_url`, `crates/lockfile/src/resolution/registry.rs`;
  checked 2026-12-13 on pnpm main `2112f7e`). pnpm has no facility that routes an
  unedited packument's downloads elsewhere, so kagami serves pnpm its own prefix,
  `/pnpm/`, whose packuments name each tarball at that URL,
  `<base>/pnpm/<name>/-/<name without scope>-<version>.tgz`, with every other field as
  upstream sent it ([`caching.md`](caching.md), "Two cache classes"). Every pnpm
  download then goes through kagami, and the lockfile stores the integrity alone, as it
  does without kagami. npm keeps the unedited `/npm/` prefix, since npm's lockfile
  records each `resolved` URL.
- uv: a proxy index maps every file URL in the proxy's listing from the proxy's
  `artifact-base-url` back to upstream, and an unmapped URL fails resolution
  (`crates/uv-distribution-types/src/proxy_index.rs`). PyPI's listing carries absolute
  `files.pythonhosted.org` URLs, so an unedited listing either fails or, with the
  upstream `artifact-base-url`, downloads around kagami. uv has no other way through
  kagami, so kagami's listings carry each file URL with the upstream
  `artifact-base-url` prefix (`https://files.pythonhosted.org/packages/`) replaced by
  kagami's, and every other part as upstream sent it ([`caching.md`](caching.md), "Two
  cache classes"). uv maps those URLs back to upstream for `uv.lock` and downloads
  through kagami. `kagami run` sets the proxy index by environment (`UV_PROXY_INDEX`
  and `UV_PROXY_INDEX_<NAME>_*`, uv 0.13.13+, still a preview feature). Agreed with
  chakrit 2026-12-13 ("go"), following his ruling in `caching.md`.
- Gradle: since Gradle 9.8, the incubating Gradle property
  `org.gradle.mirror.maven.settings=true` makes Gradle use the mirrors in Maven's user
  and global `settings.xml`, matching Maven Central as `central` and the Plugin Portal
  by the name `Gradle Central Plugin Repository` (gradle/gradle
  `StartParameterBuildOptions.java` and `centralizing_repositories.adoc`, checked
  2026-12-13). It is a Gradle property, not a project property, so
  `ORG_GRADLE_PROJECT_*` does not set it; `GRADLE_OPTS` passing `-D` does
  (`build_environment.adoc`, which recommends the same for `org.gradle.jvmargs`;
  unverified by a run). `kagami run` sets `M2_HOME` to a temp directory whose
  `conf/settings.xml` holds kagami's mirror, and sets `GRADLE_OPTS`; this reaches
  `./gradlew` with no shim. Gradle older than 9.8 is not supported. A user's own
  `~/.m2/settings.xml` mirror of `central` wins over kagami's. chakrit, 2026-12-13:
  "ok fine", accepting Gradle 9.8+ through the Maven-settings mirror, attached by
  `M2_HOME` plus `GRADLE_OPTS`, over editing `gradlew` or an init script.
- Go: requests are `$base/$module/@v/...` under the proxy URL, and with a proxy that
  serves `/sumdb/<name>/supported`, checksum lookups go through it too and never to
  sum.golang.org directly.
- Bundler: the mirror is used for fetching and gem downloads; the lockfile writes the
  Gemfile's remotes.
- cargo: crate downloads follow the `dl` in the index's `config.json`. Kagami serves its
  own `config.json`, whose `dl` names kagami; crates.io's says
  `https://static.crates.io/crates`, so forwarding it would send downloads around
  kagami.

Cargo's `config.json` is the registry's own file, which every cargo
registry serves for itself, so kagami serving its own edits nothing from upstream.

## Protocols

Intended: one port serves every ecosystem, each under its own path prefix (such as
`/cargo/`), named when the ecosystem is built; kagami answers a tool's conditional
requests (`If-None-Match`, `If-Modified-Since`) with 304 when the index is unchanged.
The protocol notes below come from memory and are **unverified** except where marked:
check them against the registry's docs before implementing.

| Ecosystem | Protocol kagami serves                                                |
| --------- | --------------------------------------------------------------------- |
| Go        | GOPROXY protocol; `@v/<ver>.info/.mod/.zip` immutable                 |
| npm       | registry JSON (packuments) and tarballs                               |
| Python    | PEP 503 simple HTML and PEP 691 JSON; files served from a second host |
| Ruby      | compact index (`/versions`, `/info/<gem>`) and `/gems/*.gem`          |
| Rust      | sparse index and crate downloads (built)                              |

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

### Tool notes


- pnpm does not read `npm_config_*` variables (pnpm docs: "Use `pnpm_config_*`
  environment variables instead").
- The Bundler variable name holds `:` and `/`, so a shell `export` cannot set it;
  `kagami run` sets it on the child process directly (Bundler `settings.rb`, source).
- Cargo's docs mark every `source.*` key "Environment: not supported", so cargo needs a
  config file or `cargo --config <file>` ([`cli.md`](cli.md), "How `kagami run`
  injects").

Plain `http://127.0.0.1` decides whether `kagami run` stays zero-config:

| Tool    | Plain HTTP on loopback                                                                          |
| ------- | ----------------------------------------------------------------------------------------------- |
| cargo   | accepted: `sparse+http://` works with no flag (cargo's own test registry uses it; source)       |
| uv      | accepted: no flag needed; `--allow-insecure-host` "is only applicable to HTTPS connections"     |
| Go      | accepted: "`GOPROXY` URLs may have the schemes `https`, `http`, or `file`"                      |
| npm     | accepted: `strict-ssl` applies only "when making requests to the registry via https" (source)   |
| pnpm    | accepted: loopback http counts as a secure transport (`crates/network/src/auth/url.rs`, source) |
| Bundler | accepted: no scheme check on mirrors; Bundler's own tests use an http mirror (source)           |

## Build order

Ecosystems are built in this order (chakrit, 2026-11-29):

1. Rust (cargo): "cargo first to basically self-dogfood"
2. npm
3. Python: uv only; pip only if its support is simple and needs no heavy Python
   machinery (chakrit, 2026-11-29: "python supoprted is uv-only, pip only if its
   support is simple and doesn't require heavy python machinery to assist.")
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
