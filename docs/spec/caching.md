# Caching

Status: draft

## Layer chain

Layers are tried in the configured order (the brief's "hall of mirrors"). A request
falls through the layers until one has the object; the last stop is upstream, the
registry or a mirror. On a hit in a lower layer, the object is copied into the faster
layers above it. Layer order is set in [`config.md`](config.md).

## Two cache classes (proposed)

Every registry serves two kinds of response, and they need different rules:

| Class     | Examples                                                                         | Changes?             | Rule                                     |
| --------- | -------------------------------------------------------------------------------- | -------------------- | ---------------------------------------- |
| Artifacts | npm tarballs, wheels, sdists, `.gem`, `.crate`, Go module `.zip`                 | never under one hash | keep, or evict per the cache mode        |
| Metadata  | npm packuments, PyPI index, compact index, cargo sparse index, Go `@v/list`      | yes                  | fetched once per server process          |

Metadata (each package's own list of versions, tags and file hashes) is fetched from
upstream on its first request in a server process and reused for the rest of that
process; it is never stored in a persistent layer, and there is no time setting for it
(chakrit, 2026-11-29: "if metadata_ttl is 0, why have that key at all to start with. i
think just cache on first run process-global-wide"). A new server process sees what
upstream has published since. The cache modes below govern artifacts.

Artifacts pass through byte for byte: every tool checks hashes (npm `integrity`, pip and
lockfile hashes, cargo index checksums, Go's checksum database). Metadata that embeds
absolute download URLs is rewritten to point back at kagami; see
[`ecosystems.md`](ecosystems.md).

## Content addressing

Kagami tells artifacts from metadata by each protocol's URL routes, but it never assumes
the file behind an artifact URL stays the same: some registries allow re-publishing
(Maven SNAPSHOTs, moving Docker tags), and self-hosted mirrors may allow overwrites.

- Every artifact is keyed by the content hash its metadata gives (npm `integrity`, PyPI
  sha256, the cargo index checksum, Go's checksum database, OCI digests, RubyGems
  compact-index checksums), not by its URL. A re-published file has a new hash, which
  the metadata reports in the next server process; that is a new key and a fresh
  download, and the old copy ages out under the layer's policy.
- An artifact whose metadata carries no hash (such as a Maven SNAPSHOT) is treated as
  changeable and fetched once per server process, like metadata.
- Two writers storing the same object cannot conflict, so several CI runners can share
  one remote layer.

chakrit, 2026-11-29, accepting this design: "yep".

## Cache modes

Each layer carries its own cache policy, and `kagami prune` enforces it (chakrit,
2026-11-29: "we configure the cache policy at the layer level and the prune just respect
that"). From the brief, every layer can be configured with a cache mode:

| Mode    | Behavior                         |
| ------- | -------------------------------- |
| Full    | cache everything                 |
| LRU     | bound storage by evicting the least recently used entries |

MRU is dropped (chakrit, 2026-11-29: "drop mru"). More modes may follow ("whatever
else?").

### Policy block

A layer's policy is one `[layers.<name>.cache]` table, with no separate tables for
artifacts and metadata, no top-level defaults, and no per-ecosystem overrides (chakrit,
2026-11-29: "that's too much, don't sepsarate artifacts and metadata, that's too much
configuration" and "[layers.disk.cache] suffice").

```toml
[layers.disk]
kind = "local"
path = "/var/cache/kagami"

[layers.disk.cache]
mode = "lru"        # "full" keeps everything; "lru" evicts least-recently-used
max_size = "20GB"   # lru: evict down to this size
max_age = "30d"     # optional: drop artifacts unused this long
```

Defaults for a layer with no `cache` table (chakrit, 2026-11-29: "defaults use mode lru"
and "size/age i think just give default size of 10gb and age unset."): `mode = "lru"`,
`max_size = "5GB"` (chakrit, 2026-11-29: "reduce that default size to 5GB plz"), no
`max_age`.

No per-ecosystem settings (chakrit, 2026-11-29: "do we want per-ecosystem tho i feel
like that's a bit much"). Adding an optional per-ecosystem table later would not break
existing configs.

## Layer kinds

From the brief, with notes from the analysis:

| Kind        | Use                                                                  | Notes                                                                 |
| ----------- | -------------------------------------------------------------------- | --------------------------------------------------------------------- |
| Memory      | small LRU, e.g. one build where several images fetch the same things | per process                                                       |
| Local       | disk                                                                 | the default layer; also covers NFS and other mounted network storage |
| S3-compat   | store mirrors on S3 or R2                                            |                                                                       |
| PostgreSQL  | cache binaries in a database                                         | large blobs in Postgres are slow and bloat backups; better as the index |
| D1          | cache binaries in D1                                                 | D1 has a small per-row size limit and is reached over Cloudflare's API; better as the index |
| Source      | the package manager's upstream                                       | a meta layer, the end of the chain                                    |
| Mirror      | custom mirror settings                                               | an alternative upstream                                               |

Rsync fits as a way to seed or sync a local layer rather than as a layer kind. Other
kinds may follow ("Whatever else that make sense").

## Build order

Layers are built in this order (chakrit, 2026-11-29):

1. In-memory: "in-memory (maybe not fully in-memory but a mmap thing?)"
2. Disk
3. R2
4. "the rest"

The memory layer is its own layer kind, used wherever a config lists it (chakrit,
2026-11-29: "yes use memory layer"). How it is implemented is a separate decision, made
for performance: "how memory layer is written, it can still use mmap if that's the
optimal way". The implementation is picked by measurement when the layer is built.

The same holds for every layer: which layers a config lists is the user's choice, and
each layer's implementation may use whatever internal caching suits its backend,
independent of the configured policy (chakrit, 2026-11-29: "layers may have their own
internal cache machinery that make sense, for example r2 we probably enable some basic
http caching and such (because that's already the way http works, regardless of how we
configure anything"). No config setting exposes this machinery.

Kagami's caching and HTTP caching do not compete; they sit at different levels. When
kagami already holds the answer, it makes no HTTP call at all. When it does make the
call, whether HTTP answers from its own cache is HTTP's business (chakrit, 2026-11-29,
on an earlier time-window design: "the 5m is like = no http call at all but after 5m =
http call and if http return cache, that's http's problem"). A layer that talks HTTP to its backend, such as
R2, follows standard HTTP caching headers as part of its own machinery.
