# CLI

Status: draft

## Server lifecycle

The proxy is a server process; the CLI either runs it in the foreground or starts it in
the background, and every other command finds it through a **run file**.

chakrit, 2026-11-29: "perhaps create `kagami serve` perhaps it writes a simple run file
and the cli just detect that. howabout also a `kagami start` where it start s in the
background for you." `kagami stop` and `kagami status` pair with `start` (chakrit,
2026-11-29: "A)", choosing both).

| Command         | Behavior                                                                                   |
| --------------- | ------------------------------------------------------------------------------------------ |
| `kagami serve`  | Run the proxy in the foreground. Write the run file on start, remove it on exit.           |
| `kagami start`  | Start `kagami serve` in the background, wait until it answers, then return.                |
| `kagami stop`   | Stop the server for the current config.                                                    |
| `kagami status` | List running servers with their config, address, and cache sizes, read from the run files. |

The server listens on loopback unless `--listen <addr:port>` says otherwise
([`server.md`](server.md), "Listening address").

The minimal CI flow is two commands, with no config file (chakrit, 2026-11-29: "as
little as `kagami start` and `kagami run pnpm install` should be enough to get going
(default configuration of disk cache)"):

```sh
kagami start
kagami run pnpm install
```

### Run file

The run file is how the CLI detects a running server. Intended, the agent's call when
building `serve` (ledger, 2026-11-29):

- One run file per config, keyed by the path the config search finds
  ([`config.md`](config.md), "Finding the config"), or the fixed key `defaults`, so
  servers for different configs can run side by side and each command finds its own.
  The file is named after a hash of that key.
- Port: the same for a given config on every run, derived from a hash of the key into
  20000–29999, below the ephemeral port ranges of Linux and macOS; `--listen` overrides
  it. Cargo names its local registry directories (`~/.cargo/registry/{index,cache,src}`)
  `<host>-<hash>`, where the hash covers the replacement registry's whole URL, port
  included, so a new port would start new directories (checked 2026-11-29 in cargo's
  source: `src/sources/registry/mod.rs`, `short_name`; `src/sources/config.rs`, the
  replacement's `SourceId`). A port another program holds fails `serve` with a hint to
  pass `--listen`.
- Location: under the runtime directory (`$XDG_RUNTIME_DIR/kagami/`), falling back to
  `run/` under the cache directory where no runtime directory exists (macOS). A
  background server's log sits beside its run file.
- Contents: the server's address and port, its process ID, the config key, its start
  time, and its kagami version.
- One server per config: a starting server first claims the config by holding an
  exclusive lock on a lock file beside the run file, for its whole life, and only then
  binds and writes the run file (chakrit, 2026-11-29: "the race should be done via the
  regular pid/run file thingie?!"). A server that cannot claim waits for the holder's
  run file to answer, then exits with an error naming it. The operating system drops the
  lock when its process ends, so a crashed server never blocks the next one.
- Staleness: a run file whose process is gone, or whose address does not answer
  `/_kagami/status` with that process ID, counts as no server. A stopping server
  removes its run file only while the file is still its own.

## Environment commands

From the brief: kagami "must allow very easy to use local env injection".

Kagami attaches to a tool only through that tool's own mirror or proxy facility, never by
replacing its default registry or index ([`ecosystems.md`](ecosystems.md), "Attaching
to tools"). The commands below set that facility, by environment where the tool reads it
from the environment and by a config file where it does not.

| Command                 | Behavior                                                                                                                         |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `kagami env`            | Print the environment variables that set each tool's mirror facility to the server, for tools that read it from the environment. |
| `kagami run <command…>` | Run the command with each tool's mirror facility set to the server for its length only, for example `kagami run cargo build`.    |
| `kagami inject`         | Write each tool's mirror facility into the tool's own config files, to stay set.                                                 |

`kagami inject` covers tools whose mirror facility lives in a config file (chakrit,
2026-11-29: "i think kagami inject is supposed to do that: inject cargo config or
whatever config is needed"). Cargo is the first such case: its source replacement is set
only in a config file ([`ecosystems.md`](ecosystems.md)).

### Which server `kagami run` uses

`kagami run` uses a running server when one matches (chakrit, 2026-11-29: "A) but it
must also detect existing running server (as per kagami.toml if set)"), and otherwise
starts one in the background exactly as `kagami start` does and leaves it running: there
is one server mode (chakrit, 2026-11-29: "i'm more thinking if kagami run would just
start persistent servers and we'll only have that one mode"). A matching server is one
running with the same `kagami.toml` the command would use, or with the defaults when no
`kagami.toml` is set. Two commands that start a server at once end up on the one server
that wins the claim ("Run file").

`kagami run` and `kagami start` refuse a matching server of another kagami version with
`version mismatch: server v<server>, client v<client>` (chakrit, 2026-11-29: "don't
bother w the upgrade flow right now. perhaps only check for version mismatch is all" and
"just say `version mistmatch, server vxxx client vxxx` or some such"); `kagami stop`
clears it.

Servers for different configs share the layers' storage when their layers point at the
same place, which must therefore tolerate concurrent writers.

### How `kagami run` injects

`kagami run` injects only for the length of the command (chakrit, 2026-11-29: "for
kagami run it does a temporary inject and then restore"). It does this without touching
the user's files, so there is nothing to restore: a killed run cannot leave a tool
pointed at a dead server, and parallel runs cannot overwrite each other.

- A tool whose mirror facility is read from the environment gets the variable on the
  child process.
- A tool whose facility lives only in a config file gets a **PATH shim** (chakrit,
  2026-11-29: "path shim seems good"): a directory prepended to `PATH` holding a wrapper
  named after the tool, which calls the real tool with kagami's settings. Cargo is the
  first case: its source replacement is set only by a config file or
  `cargo --config <file>`, so the shim adds `--config` with a temp file in kagami's run
  directory.
- `kagami inject` on its own is the persistent form, for users who want the settings to
  stick.

The shim also sets any variable a tool uses to pass its own path to children, pointing
it at the shim (chakrit, 2026-11-29: "set CARGO inside the shim"). For cargo this is
`CARGO`: the cargo docs say that if `CARGO` is set, "Cargo will forward this value
instead of setting it to its own auto-detected path when it builds crates and when it
executes build scripts and external subcommands". So build scripts, `cargo run` and
`cargo test` binaries, and xtask-style tools that call `$CARGO` all go through the shim.

Shim requirements (intended): find the real tool by searching `PATH` with the shim's own
directory removed, so it never calls itself; add kagami's settings once even when nested
shims stack.

Each tool's facility, and how it is set, is in [`ecosystems.md`](ecosystems.md).

### Nested calls and gaps

Nested calls inherit both, since child processes inherit environment and `PATH`: a
package script such as `"dev": "pnpm ci && pnpm serve"` reaches kagami at every level.
Known gaps, where a nested call bypasses kagami and fetches from the public registry
directly (slower, not broken):

- A tool that calls the real binary by an absolute path it did not get from kagami.
- Containers (`docker build`, `docker run`): they inherit neither, and `127.0.0.1` inside
  a container is not the host. Kagami does not reach into containers from outside
  (chakrit, 2026-11-29: "no, no docker support from outside. the assumption, if user
  want to use in docker, is to ask them to place kagami inside docker themselves. I
  believe this is only one or two commands tops: mounting kagami config, then running a
  downloaded kagami relaes or something"). Inside the container, `kagami start` and
  `kagami run` work as anywhere else. The static Linux (musl) release binaries in
  [`rust.md`](rust.md) serve this; a disk layer keeps its cache across builds only when
  its directory is mounted too, or the config uses a remote layer such as R2.
- Hermetic build systems (Bazel, Buck2, Pants, Nix) and scripts that run tools under
  `env -i` clear the environment for each step, so `kagami run` cannot reach inside
  them. They are treated like containers: kagami goes inside, configured through the
  build system's own registry or mirror settings, not wrapped around it from outside
  (chakrit, 2026-11-29: "i think `kagami run bazel build` needed to be treated like
  `kagami run docker run` i.e. kagami should be inside, not outside").

Not a gap: `sudo`. People run `sudo kagami run cargo build`, which keeps kagami's
environment, not `kagami run sudo cargo build` (chakrit, 2026-11-29: "are you
suggesting people would sudo inside kagami?"). Do not list it as a gap or design around
it.

## Cache and config commands

| Command         | Behavior                                                  |
| --------------- | --------------------------------------------------------- |
| `kagami init`   | Create the initial `kagami.toml`.                         |
| `kagami layers` | Print the effective layer configuration.                  |
| `kagami prune`  | Remove stale cache entries, for ops to run on a schedule. |

chakrit, 2026-11-29: "We need a `kagami prune` command also. so ops could run these on a
schedule to prune stale stuff."

`kagami prune` applies each layer's own cache policy and has no policy of its own
(chakrit, 2026-11-29: "we configure the cache policy at the layer level and the prune
just respect that"). Policies are in [`caching.md`](caching.md).

More commands may follow; the brief leaves room ("whatever else").
