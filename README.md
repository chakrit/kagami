# kagami

Kagami (鏡, "mirror") is a small, local-first cache for public package registries. Point
your package manager at it and repeat installs come from your own disk, or from a shared
bucket in CI, instead of from the internet.

It is meant as a lightweight alternative to Sonatype Nexus for the one job of mirroring
public package registries: a single CLI that starts its own cache, with no image hosting.

**Status:** early. Cargo works end to end with memory and local disk cache layers:
`serve`, `start`, `stop`, `status`, `run`, `inject` and `layers`. Other ecosystems,
`env`, `init`, `prune` and the R2 layer are still planned.

## Install

```sh
brew install chakrit/tap/kagami
```

Or download a binary for macOS or Linux from the
[releases page](https://github.com/chakrit/kagami/releases), or build from source with
`cargo install --path .`. Changes per release are in [`CHANGELOG.md`](CHANGELOG.md).

## Usage

In CI, two commands with no config file:

```sh
kagami start              # start the cache in the background (disk cache by default)
kagami run cargo build    # run any command with the cache in front of the registry
```

`kagami run` puts a small `cargo` wrapper first on `PATH` that points cargo at the
cache; nothing in your own cargo config changes. `kagami inject` makes the change
permanent instead, in `~/.cargo/config.toml`. Each config gets the same port on every
run, so cargo's own download cache stays warm between runs. Without `kagami start`,
`kagami run` starts the cache in the background itself and leaves it running for later
runs; `kagami stop` stops it.

Other commands:

| Command         | What it does                                                              |
| --------------- | ------------------------------------------------------------------------- |
| `kagami serve`  | run the cache in the foreground (`--listen` to share it beyond localhost) |
| `kagami stop`   | stop the background cache                                                 |
| `kagami status` | list running caches, their addresses and sizes                            |
| `kagami env`    | print the environment variables that set each tool's mirror to the cache  |
| `kagami inject` | write the config files a tool needs, such as cargo's                      |
| `kagami init`   | create a `kagami.toml`                                                    |
| `kagami layers` | show the effective cache layers                                           |
| `kagami prune`  | remove stale cache entries; safe to run on a schedule                     |

## Features, built and planned

- **Ecosystems,** in build order: Rust (cargo, built), then npm, Python, Go, Ruby,
  Java and other popular ones. Container registries (Docker Hub and other OCI registries) too.
- **Cache layers,** tried in order: memory, local disk, Cloudflare R2 and other
  S3-compatible storage, and possibly databases. Each layer stays within a hard size
  limit (5GB on local disk by default). A miss in every layer is fetched from the public
  registry or the mirrors you list, in order.
- **One TOML file,** with `$VAR` substitution so secrets stay in the environment:

  ```toml
  layers = ["disk", "r2", "source"]

  [layer.disk]
  kind = "local"
  path = "/var/cache/kagami"

  [layer.r2]
  kind = "r2"
  key = "$KAGAMI_R2_KEY"
  ```

## Design

The design lives in [`docs/spec/`](docs/spec/README.md).

## License

MIT; see [`LICENSE`](LICENSE).
