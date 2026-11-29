# Configuration

Status: draft

Kagami reads a local TOML file, `kagami.toml`, created by `kagami init`
([`cli.md`](cli.md)).

## Finding the config

Every command uses the first of these that exists (chakrit, 2026-11-29: "that list is
fine"):

1. `--config <path>`
2. `kagami.toml` in the current directory or the nearest parent directory
3. `$XDG_CONFIG_HOME/kagami/kagami.toml`
4. the defaults below

`kagami init` writes `kagami.toml` to the current directory.

## Defaults

With no config file, kagami runs with a disk cache in front of the public registries
(chakrit, 2026-11-29: "default configuration of disk cache"). Proposed: the disk layer
lives in the user cache directory (`$XDG_CACHE_HOME/kagami`, else the platform's cache
directory), so a CI job caches that one directory between runs.

## Shape

The shape comes from the brief, with each layer's table named in the singular,
`[layer.<name>]` (chakrit, 2026-11-29: "do the singular thing"). The brief's own
`[layers.<name>]` cannot sit beside the `layers = [...]` list: TOML rejects a key that
is both an array and a table (checked 2026-11-29: Python's `tomllib` fails with "Cannot
declare ('layers', 'disk') twice").

```toml
layers = [
  "disk", # hit disk cache first, then r2
  "r2",
  "source", # special source layer
]

[layer.source]
kind = "source" # source (meta) layer

[layer.disk]
kind = "local"
path = "/abc/def"

[layer.r2]
kind = "r2"
region = "singapore" # closer to thailand, for slow mirrors
key = "$KAGAMI_R2_KEY" # support env replace

[sources.npm]
mirrors = [] # allow customizing custom mirrors

[mirrors.my-npm]
kind = "npm"
urls = []
```

- `layers` lists layer names in lookup order; `[layer.<name>]` configures each one by
  `kind`. Kinds are in [`caching.md`](caching.md), "Layer kinds". A `source` layer comes
  last, and an empty list keeps the default chain with the file's own upstreams.
- A layer the file defines but the list leaves out is unused, kept for later the way
  code is commented out (chakrit, 2026-11-29: "a layer defined but left out of order is
  just code that we comment out for use later?", stated as the rule, when the list was
  briefly named `order`). Nothing in it is substituted or checked; `kagami layers` lists
  it as unused.
- `[layer.<name>.cache]` sets the layer's cache policy ([`caching.md`](caching.md),
  "Policy block").
- Values of the form `$VAR` are replaced from the environment, so secrets stay out of the
  file. Intended: a `$VAR` value is replaced whole, and an unset variable fails config
  loading.
- `[sources.<ecosystem>]` and `[mirrors.<name>]` choose where a miss is fetched from.

## Upstreams

The brief's shape stands: the `source` layer is an explicit entry in `layers`, with
`[sources.<ecosystem>]` and `[mirrors.<name>]` choosing what it fetches from. chakrit,
2026-11-29, choosing this over a split into cache layers and separate upstreams:
"`source` have to be explicit because we might want cases where people don't want
anything else but their source/mirror to be userd".

The upstream is the public registry unless the config lists mirrors, and the config
must allow both a custom mirror list and a mirror the operator runs themselves
(chakrit, 2026-11-29: "upstream is upstream but we miust allow: - specifying custom
mirror list - support cases where operator ran their own mirror").
`[sources.<ecosystem>] mirrors` is that ecosystem's custom list; a `[mirrors.<name>]`
entry defines one mirror, third-party or operator-run. Terms are in
[`overview.md`](overview.md), "Terms".

With mirrors listed, the `source` layer tries them in the listed order and moves to the
next one on a 404 or an error. The public registry is used only when the list names it,
under the built-in name `public` (chakrit, 2026-11-29: "1)", choosing this over adding
the public registry last with a `fallback = false` opt-out):

```toml
[sources.npm]
mirrors = ["my-npm", "public"] # leave out "public" to use only my-npm
```

Credentials for upstreams that need them live here, as `$VAR` references; the kagami
server itself takes none ([`server.md`](server.md)).
