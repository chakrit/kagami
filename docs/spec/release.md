# Releases

Status: implemented

kagami's release process follows `github.com/ace-rs/ace` (`release.sh`, `build-all.sh`,
`docs/guides/release.md`), without its website (chakrit, 2026-11-29: "ingest lreease
process from ace-rs/ace first (but since we don't have website, skip that part, or just
do a changelog update step somehow)"). So there is no `latest` file, no `install.sh` or
`install.ps1`, and no upgrade check; `CHANGELOG.md` carries what the website handoff
carried.

## Versions

- Semver tags, `v<version>`, matching `Cargo.toml`. While kagami is in v0, any release
  may break things, as in ace.
- The first release is v0.1.0, and each added ecosystem bumps the version (chakrit,
  2026-11-29: "do a v0.1.0 release first then we'll bump versions after for each added
  support"): a minor bump per ecosystem, a patch bump for fixes.
- The version changes only with `cargo set-version` ([`rust.md`](rust.md)).

## Changelog

`CHANGELOG.md` at the repo root, in Keep a Changelog format, newest first. Every
user-facing change adds its line under `## [Unreleased]` in the same change. A release
renames that section to `## [<version>] - <date>` and opens a new empty
`## [Unreleased]` above it, in a commit before the build. The section's text is the
GitHub release's notes.

## Assets

Every GitHub release carries the seven binaries, named `kagami-<triple>`
(`kagami-<triple>.exe` for Windows), and a `SHA256SUMS` file covering them:

| Triple                       | Build                   |
| ---------------------------- | ----------------------- |
| `aarch64-apple-darwin`       | `cargo build`, on macOS |
| `x86_64-apple-darwin`        | `cargo build`, on macOS |
| `aarch64-unknown-linux-gnu`  | `cargo zigbuild`        |
| `x86_64-unknown-linux-gnu`   | `cargo zigbuild`        |
| `aarch64-unknown-linux-musl` | `cargo zigbuild`        |
| `x86_64-unknown-linux-musl`  | `cargo zigbuild`        |
| `x86_64-pc-windows-gnu`      | `cargo zigbuild`        |

## Steps

`build-all.sh` builds the assets into `target/dist/` on a macOS host with
cargo-zigbuild and zig 0.14.x or 0.15.2. `release.sh <version>` publishes them. On any
Mac with those tools:

```sh
cargo set-version <version>
./build-all.sh
./release.sh <version>
```

On ga42, which cannot run Rust builds, the Dagu job `chakrit-kagami-release` runs the
first two lines on a `big=yes` worker, with fmt, clippy and the tests in between, and
pushes `Cargo.toml`, `Cargo.lock` and `target/dist/` back to ga42:

```sh
dagu enqueue --run-id <id> chakrit-kagami-release -- VERSION=<version>
./release.sh <version>
```

`release.sh` refuses to run off `main`, with any change besides the version bump, with
`Cargo.toml` at another version, with no changelog section for the version, or when
`target/dist/` does not match its `SHA256SUMS`. Then, following the `git-trunk` skill's
"Cut a release":

1. Commits the version bump, if any, on `main` as `release: v<version>`.
2. Branches `release/v<version>` and tags it `v<version>` (annotated).
3. Pushes `main`, the branch and the tag to `gh`.
4. Creates the GitHub release with the changelog section as its notes and every asset.
5. Downloads every published asset again and checks it against `SHA256SUMS`.
6. Prints the Homebrew formula values.

A version bump is made before the build but committed after it, so a binary embeds the
hash of the commit before its release commit, as in ace. When `Cargo.toml` is
already at the version, nothing is committed, and the binary embeds the tagged commit's
hash.

## Homebrew

kagami is in chakrit's tap (chakrit, 2026-11-29: "add kagami to my homebrew-taps"):
`Formula/kagami.rb` in `github.com/chakrit/homebrew-tap`, installed with
`brew install chakrit/tap/kagami`. The tap has its own owner, the agent for
`~/work/chakrit/tools`; this repo never writes to it. After each release, hand the tap's
owner the values `release.sh` prints: the version, and a URL and sha256 for macOS
arm64 and x86_64 and Linux arm64 and x86_64. The Linux values are the `-musl` builds,
which link statically and run on any Linux.
