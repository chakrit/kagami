# Rust stack and conventions

Status: draft

chakrit, 2026-11-29: "we'll do this in rust also" and "for rust stuff look in ace-rs/ace
and code rust skill and base rust-decisiosn from there." Unless a line says otherwise,
each rule below follows `github.com/ace-rs/ace` (its `Cargo.toml`, `AGENTS.md` and
`docs/spec/`) and the school's `code` skill, Rust rules (`rust.md`).

## Toolchain and crate

- Stable Rust pinned in `rust-toolchain.toml` (ace pins `channel = "1.96.0"`,
  `components = ["rustfmt", "clippy"]`, `profile = "minimal"`).
- One binary crate, `edition = "2024"`, no workspace and no library crate.
- Unix only: macOS and Linux. Windows is banned: no Windows target, build, code path
  or `cfg` branch (chakrit, 2026-11-29: "drop windows support and completely ban it,
  thanks.").
- `license = "MIT"`, matching the repo's `LICENSE` (chakrit, 2026-11-29: "MIT's fine").
- `src/main.rs` starts with `#![deny(warnings)]`. A task is done only with
  `cargo clippy --all-targets --all-features` and `cargo test` both clean.
- `[profile.test] debug = "line-tables-only"`, as in ace.
- `build.rs` embeds the short git hash; the version string is
  `<CARGO_PKG_VERSION> (<hash>)`. Versions change only with `cargo set-version`.
- The agent picks dependencies without asking: a crate ace already uses first, otherwise
  one that fits the `code` skill's Rust rules (chakrit, 2026-11-29: "you make those
  decisions, i don't want more questions to think through. prefer ones i'm using w ace
  but otherwise pick one that align with rust/code philosophy that we have"). This
  replaces ace's rule that every dependency change needs approval. Dependencies turn
  default features off and enable only what is used.

## Crates

| Need                      | Crate                                                                                           |
| ------------------------- | ----------------------------------------------------------------------------------------------- |
| Argument parsing          | `clap` (derive); help text in doc comments, matching behavior                                   |
| Output, progress, prompts | `console`, `indicatif`, `inquire`; default features trimmed                                     |
| Errors                    | `thiserror`; no `anyhow`                                                                        |
| Config                    | `serde` with `toml`; `toml_edit` for comment-preserving edits (`kagami init` and later writers) |
| Tests                     | `tempfile`, `assert_cmd`, `predicates`                                                          |

**Async**, unlike ace, because kagami needs HTTP/2 ([`server.md`](server.md)), and
Rust's HTTP/2 implementation runs on tokio. The async crates, picked under the
dependency rule above, with `sha2` for artifact content hashes:

| Need                  | Crate                                                                                                         |
| --------------------- | ------------------------------------------------------------------------------------------------------------- |
| Runtime               | `tokio`, built through its runtime builder rather than the `#[tokio::main]` macro (`code` · few-dependencies) |
| Server                | `hyper` with `hyper-util`'s connection builder for HTTP/1.1 and h2c on one port                               |
| Optional TLS          | `tokio-rustls` on rustls with `ring`                                                                          |
| Upstream HTTP client  | `reqwest` with `http2`, `rustls-no-provider` and `ring` (`code` · rustls-ring-provider)                       |
| Content hashes        | `sha2`                                                                                                        |
| HTTP types and bodies | `http`, `http-body-util`, `bytes` (hyper's own)                                                               |
| JSON                  | `serde_json` (cargo's `config.json`, run files, status)                                                       |
| Process signals       | `nix` with `signal`, Unix only, as in ace                                                                     |
| Temp files            | `tempfile`, for write-then-rename and shim directories                                                        |

TLS, toward tools and upstreams, is rustls with the `ring` provider only, never OpenSSL
or `aws-lc-rs` (`code` · rustls-ring-provider).

## Code layout

- `src/cmd/`: one file per command, with the clap `Cli` in `src/cmd/mod.rs`. Commands
  stay thin and call into the modules that do the work.
- A dependency direction between modules, with no module importing one to its right
  (ace `docs/spec/architecture.md`):

  `main` → `cmd` → `shim`, `instance` → `server` → `cargo` → `layer`, `upstream` →
  `config`, `runfile`, `process`, `reply`, `checksum`, `size`, `paths`

  `shim` writes the cargo replacement through `cargo`; `layer` locks through
  `process`. Each module owns its own mutations: `layer` every write under a layer's
  directory, `runfile` the run files, `cargo` cargo's config files, `shim` the shim
  directories.
- One `thiserror` enum per module; the command layer's error maps every failure to an
  exit class, with no catch-all variant (ace `docs/spec/exit-codes.md`: Usage 1,
  Unavailable 2, Operational 3, Cancelled 130).
- Files and paths follow XDG first, then Unix convention where it makes sense (chakrit,
  2026-11-29: "for files and path and such prefer xdg and then unix convention where
  make sense ok?").
- Paths (`XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_RUNTIME_DIR`, with empty meaning
  unset) are resolved once in `main` and passed down. Nothing reads
  ambient paths later. ace hand-rolls this instead of the archived `dirs` crate.
- Config and DTO structs: `#[derive(Default)]` with struct-level `#[serde(default)]`;
  serde parses, a separate pass validates.

## Tests

- Unit tests: an inline `#[cfg(test)] mod tests` at the end of the file, pure logic
  only, with no filesystem or network.
- Integration tests: `tests/<command>_test.rs`, helpers in `tests/common/`. A `TestEnv`
  wraps a `tempfile::TempDir`; every CLI invocation calls `env_clear()` and points `HOME`
  and `XDG_*` into the sandbox. A test outcome never depends on the machine it runs on.
- Upstreams are replaced by recording fakes; a test that reaches a real
  registry is `#[ignore]` and bounded by the client's own timeout.

## Builds

- ga42 cannot run Rust builds (chakrit, 2026-11-24: "ga42 CANT RUN RUST BUILDS"); every
  build and test runs through Dagu on a `big=yes` worker (chakrit, 2026-11-29: "just use
  dagu to help w the builds"), per `~/work/control/dagu/guide.md`.
- Release binaries cross-build for `{aarch64,x86_64}-apple-darwin`,
  and `{aarch64,x86_64}-unknown-linux-{gnu,musl}`, as ace's `build-all.sh` does
  without its Windows target; targets, scripts and steps are in [`release.md`](release.md).
  Release uses plain `cargo` and `git` with no release tooling.
