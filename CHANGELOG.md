# Changelog

All notable changes to kagami, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/); while kagami is in v0, any release may
break things.

## [Unreleased]

### Changed

- `kagami run` with no cache running starts one in the background, as `kagami start`
  does, and leaves it running for later runs; `kagami stop` stops it.

### Fixed

- Two `kagami run`s at once no longer break each other: before, the second could fail
  to start, or lose its cache when the first one finished.
- Only one cache server runs per config, even when two start at the same moment.

### Added

- `kagami run` and `kagami start` refuse a running cache of another kagami version:
  `version mismatch: server v<server>, client v<client>`.

## [0.1.0] - 2026-11-29

First release. kagami caches crates.io for cargo.

### Added

- Cargo support: cargo fetches crates and the crates.io index through kagami, through
  cargo's own source replacement, with every artifact checked against its index hash.
- Memory and local disk cache layers, each within a hard size limit (5GB on local disk
  by default), in front of the public registry or the mirrors you list.
- `kagami.toml` configuration: `layers = [...]` picks the layers in lookup order, and
  `[layer.<name>]` configures each one, with `$VAR` substitution.
- Commands: `serve`, `start`, `stop`, `status`, `run`, `inject` and `layers`.
  `kagami run <command>` runs any command with the cache in front of the registry;
  `kagami inject` writes the cargo config permanently instead.
