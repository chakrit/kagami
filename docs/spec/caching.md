# Caching

Status: draft

## Layer chain

Layers are tried in the configured order (the brief's "hall of mirrors"). A request
falls through the layers until one has the object; the last stop is the upstream: the
public registry or a configured mirror. On a hit in a lower layer, the object is copied
into the faster layers above it. Layer order is set in [`config.md`](config.md).

## Two cache classes

Every registry serves two kinds of response, and they need different rules:

| Class     | Examples                                                            | Changes?             | Rule                              |
| --------- | ------------------------------------------------------------------- | -------------------- | --------------------------------- |
| Artifacts | npm tarballs, wheels, sdists, `.gem`, `.crate`, Go module `.zip`    | never under one hash | keep, or evict per the cache mode |
| Index     | npm packuments, PyPI project pages, cargo index files, Go `@v/list` | yes                  | fetched once per server process   |

A package's index (its versions, tags and file hashes; see [`overview.md`](overview.md),
"Terms") is fetched from upstream on its first request in a server process and reused
for the rest of that process; it is never stored in a persistent layer, and there is no
time setting for it (chakrit, 2026-11-29: "if metadata_ttl is 0, why have that key at
all to start with. i think just cache on first run process-global-wide"). A new server
process sees what upstream has published since. The cache modes below govern artifacts.

Artifacts and indexes pass through byte for byte wherever they can. Kagami edits what
upstream returns only where a tool has no other way to fetch through kagami, as with
pnpm ([`ecosystems.md`](ecosystems.md), "Attaching to tools"). chakrit, 2026-12-13, on
rewriting `dist.tarball` in npm packuments for pnpm: "rewrite the ruling and go with
this approach. the principle still stays tho but instead of hard ban it is still
applied where it can be applied as much as possible". This replaces the earlier hard ban
(chakrit, 2026-11-29, on rewriting download URLs in npm packuments: "why? that's still
reafching into tools'internals").

Every tool checks hashes (npm `integrity`, lockfile hashes, cargo index checksums, Go's
checksum database). Downloads reach kagami through each tool's own mirror or proxy
facility ([`ecosystems.md`](ecosystems.md), "Attaching to tools").

## Content addressing

Kagami tells artifacts from indexes by each protocol's URL routes, but it never assumes
the file behind an artifact URL stays the same: some registries allow re-publishing
(Maven SNAPSHOTs, moving Docker tags), and self-hosted mirrors may allow overwrites.

- Every artifact is keyed by the content hash its index gives (npm `integrity`, PyPI
  sha256, the cargo index checksum, Go's checksum database, OCI digests, RubyGems
  compact-index checksums), not by its URL. A re-published file has a new hash, which
  the index reports in the next server process; that is a new key and a fresh
  download, and the old copy ages out under the layer's policy.
- An artifact whose index carries no hash (such as a Maven SNAPSHOT) is treated as
  changeable and fetched once per server process, like an index.
- Two writers storing the same object cannot conflict, so several CI runners can share
  one remote layer.

chakrit, 2026-11-29, accepting this design: "yep".

A layer stores an artifact only after its bytes match the index's hash, so a cut-off
download never enters a layer. Intended: concurrent requests for one artifact in a
server process share a single upstream fetch.

## Cache modes

Each layer carries its own cache policy, and `kagami prune` enforces it (chakrit,
2026-11-29: "we configure the cache policy at the layer level and the prune just respect
that"); each layer also holds its `max_size` as it writes ("Size limit" below). From
the brief, every layer can be configured with a cache mode:

| Mode | Behavior                                                  |
| ---- | --------------------------------------------------------- |
| Full | cache everything                                          |
| LRU  | bound storage by evicting the least recently used entries |

MRU is dropped (chakrit, 2026-11-29: "drop mru"). More modes may follow ("whatever
else?").

### Policy block

A layer's policy is one `[layer.<name>.cache]` table, with no separate tables for
artifacts and indexes, no top-level defaults, and no per-ecosystem overrides (chakrit,
2026-11-29: "that's too much, don't sepsarate artifacts and metadata, that's too much
configuration" and "[layers.disk.cache] suffice").

```toml
[layer.disk]
kind = "local"
path = "/var/cache/kagami"

[layer.disk.cache]
mode = "lru"        # "full" keeps everything; "lru" evicts least-recently-used
max_size = "20GB"   # lru: evict down to this size
max_age = "30d"     # optional: drop artifacts unused this long
```

Defaults for a layer with no `cache` table are `mode = "lru"` and no `max_age`
(chakrit, 2026-11-29: "defaults use mode lru" and "age unset"), with a `max_size` per
layer kind (chakrit, 2026-11-29: "actually can we have sepasrate defaults for all
layers?" and "probably don't make sense to cap something lkie r2 to 5gb", then "ok." to
these values):

| Kind                      | Default `max_size` |
| ------------------------- | ------------------ |
| Memory                    | 512MB              |
| Local                     | 5GB                |
| S3-compat, PostgreSQL, D1 | none               |

The 5GB for local layers is chakrit's earlier figure ("reduce that default size to 5GB
plz"). A layer with no `max_size` grows until `kagami prune` ages entries out by
`max_age`.

No per-ecosystem settings (chakrit, 2026-11-29: "do we want per-ecosystem tho i feel
like that's a bit much"). Adding an optional per-ecosystem table later would not break
existing configs.

### Size limit

`max_size` is a hard limit. chakrit, 2026-11-29: "we treat the max size as hard limit
and write code such that it's impossible to go over that limit by construction or by
order of the run i.e. we size first, make space, then download etc." Each layer enforces
its own limit as it writes, not only at `kagami prune` ("each layer").

The order for each write:

1. Take the artifact's size from the upstream response's `Content-Length` before any
   body is written.
2. Reserve that space in the layer, evicting least recently used entries first to make
   room.
3. Download into the reserved space. Without a `Content-Length`, reserve chunk by
   chunk; when a reservation cannot grow, drop the layer's copy and keep streaming to
   the tool.

An artifact larger than `max_size` is passed through and not stored.

Cargo artifacts are small, so kagami downloads each one whole and checks its checksum
before step 2; its size is then exact, and the reservation is made once. Streaming into
reserved space, chunk by chunk, comes with the first ecosystem whose artifacts are large.
A hit is checked against its checksum too; a copy that no longer matches is deleted and
counts as a miss.

Reservations use git-style locks (chakrit, 2026-11-29: "for locks can we do something
like what git does with its locks?", then "good"):

- A local layer changes its usage record only under `usage.lock`, created exclusively,
  written, then renamed over the record, so every process sharing the directory sees
  one consistent total.
- Artifacts are written to a temp file and renamed into their content-hash path when
  complete.
- A lock records its holder's process ID and start time; a process breaks a lock whose
  holder is gone.
- A remote layer such as R2 uses a lock object created with a conditional write
  (`If-None-Match: *`) and an expiry. Whether R2 supports conditional writes is
  unverified; check before building it. Until then, a `max_size` set on a shared remote
  layer is enforced by `kagami prune`.

## Layer kinds

Kinds from the brief; the notes are the agent's and unverified.

| Kind       | Use                                                                  | Notes                                                 |
| ---------- | -------------------------------------------------------------------- | ----------------------------------------------------- |
| Memory     | small LRU, e.g. one build where several images fetch the same things | per process                                           |
| Local      | disk                                                                 | the default layer; also NFS and other mounted storage |
| S3-compat  | store the cache on S3 or R2                                          |                                                       |
| PostgreSQL | cache binaries in a database                                         | slow for large blobs; better for key-to-hash lookups  |
| D1         | cache binaries in D1                                                 | small row limit, API access only; better for lookups  |
| Source     | the upstream: the public registry, or the mirrors configured for it  | a meta layer, the end of the chain                    |

A mirror is a registry, not a layer kind: the `source` layer fetches from it when the
config lists it as upstream ([`config.md`](config.md), "Upstreams"). Rsync fits as a way
to seed or sync a local layer rather than as a layer kind. Other kinds may follow
("Whatever else that make sense").

### Layer internals

The memory layer is its own layer kind, used wherever a config lists it (chakrit,
2026-11-29: "yes use memory layer"). How it is implemented is a separate decision, made
for performance: "how memory layer is written, it can still use mmap if that's the
optimal way". The implementation is picked by measurement when the layer is built.

Built 2026-11-29 as `kind = "memory"`: artifacts held on the heap in one server process,
recency kept per read, least recently used evicted first under the same `max_size` and
`mode` rules as a local layer, and a hit in a lower layer copied into it. It takes no
`path`. An mmap-backed variant is not measured yet: mapping memory in Rust needs
`unsafe` (memmap2's `Mmap::map` is an `unsafe fn`), which the code rules require the
user to approve first.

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
http call and if http return cache, that's http's problem"). A layer that talks HTTP to
its backend, such as R2, follows standard HTTP caching headers as part of its own
machinery.

## Build order

Layers are built in this order (chakrit, 2026-11-29):

1. In-memory: "in-memory (maybe not fully in-memory but a mmap thing?)"
2. Disk
3. R2
4. "the rest"

The agent orders the work inside that list (chakrit, 2026-11-29, on building the disk
layer before memory for cargo: "you handle the planning order"). Disk came first, since
the defaults need it.
