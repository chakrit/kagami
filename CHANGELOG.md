# Changelog

All notable changes to kagami, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/); while kagami is in v0, any release may
break things.

## [Unreleased]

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
