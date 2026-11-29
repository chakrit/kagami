# Configuration

Status: draft

Kagami reads a local TOML file, `kagami.toml`, created by `kagami init`
([`cli.md`](cli.md)).

## Defaults

With no config file, kagami runs with a disk cache in front of the public registries
(chakrit, 2026-11-29: "default configuration of disk cache"). Proposed: the disk layer
lives in the user cache directory (`$XDG_CACHE_HOME/kagami`, else the platform's cache
directory), so a CI job caches that one directory between runs.

## Shape from the brief

```toml
layers = [
  "disk", # hit disk cache first, then r2
  "r2",
  "source", # special source layer
]

[layers.source]
kind = "source" # source (meta) layer

[layers.disk]
kind = "local"
path = "/abc/def"

[layers.r2]
kind = "r2"
region = "singapore" # closer to thailand, for slow mirrors
key = "$KAGAMI_R2_KEY" # support env replace

[sources.npm]
mirrors = [] # allow customizing custom mirrors

[mirrors.my-npm]
kind = "npm"
urls = []
```

- `layers` lists layer names in lookup order; `[layers.<name>]` configures each one by
  `kind`. Kinds are in [`caching.md`](caching.md).
- Values of the form `$VAR` are replaced from the environment, so secrets stay out of the
  file.
- `[sources.<ecosystem>]` and `[mirrors.<name>]` choose where a miss is fetched from.

## Open: upstreams

The brief has three overlapping ways to say where packages come from: the `source` meta
layer, `[sources.<ecosystem>] mirrors`, and `[mirrors.<name>]`. The analysis proposed one
split instead:

- `layers`: caches only, tried in order.
- per-ecosystem upstreams: where a miss is fetched from; the public registry by default,
  or a list of mirrors tried in order.

Not yet decided.
