# Overview

Status: draft

## What kagami is

Kagami (鏡, "mirror") is a simple, minimal mirror and cache for public upstream package
registries. It is CLI-first and local-first: it installs and runs on a developer's
machine, and it drops into a CI/CD pipeline with almost no setup. It is a lightweight,
purpose-built alternative to Sonatype Nexus, without Nexus's image hosting and other
repository-manager features.

Mechanically, kagami is a **pull-through caching HTTP proxy** that speaks each
registry's protocol, plus a CLI that starts the proxy and points package managers at it.
A request that misses every cache layer is fetched from upstream, served, and stored on
the way back.

## Terms

The spec uses these words in one sense each (chakrit, 2026-11-29, asking for "index"
over "metadata" and for "package" never to mean a whole ecosystem: "that's also
confusing").

| Term     | Means                                                                                    |
| -------- | ---------------------------------------------------------------------------------------- |
| registry | one ecosystem's package server: crates.io, npm, PyPI, or a mirror                        |
| package  | one named package in a registry: `serde`, `react`, `ace`                                 |
| index    | a package's versions, tags and file hashes, as the registry lists them; never "metadata" |
| artifact | one downloadable file of one version: a `.crate`, tarball, wheel                         |
| layer    | one cache store in the lookup chain: memory, disk, R2, `source`                          |

Examples of an index: an npm packument, a cargo index file, a PyPI project page, Go's
`@v/list`.

"The brief", quoted across these files, is chakrit's first draft of kagami (2026-11-29).
It has been folded into this spec and removed; its quotes stand as his words.

## Goals

- **Painless CI.** chakrit, 2026-11-29: "i want the ci integration story to be as
  painless as possible for example as little as `kagami start` and `kagami run pnpm
  install` should be enough to get going (default configuration of disk cache)". See
  [`cli.md`](cli.md) and [`config.md`](config.md).
- **Configurable cache layers** tried in order, each on its own storage backend, each
  with its own cache mode. See [`caching.md`](caching.md).
- **Easy environment injection,** so existing tools use kagami without per-tool setup.
  See [`cli.md`](cli.md) and [`ecosystems.md`](ecosystems.md).
- **Popular ecosystems:** Rust, npm, Python, Go, Ruby, Java, and others that are
  popular, built in that order. See [`ecosystems.md`](ecosystems.md).

## Non-goals

- Hosting or publishing your own packages or images, or acting as a general repository
  manager. Caching upstream container registries is in scope
  ([`ecosystems.md`](ecosystems.md)).
- Reaching into containers from outside ([`cli.md`](cli.md)).

## Prior art

Verdaccio (npm), devpi (Python), Athens (Go), Panamax (crates mirror), Nexus and
Artifactory (multi-format, server-first), and sccache (a layered compiler cache with S3,
a useful model for a local-plus-remote chain). Kagami's niche is the combination:
several ecosystems, CLI and local first, layered storage, cheap to run per CI job.

## Spec files

The index of every spec file is [`README.md`](README.md).
