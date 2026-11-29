# CLI

Status: draft

## Server lifecycle

The proxy is a server process; the CLI either runs it in the foreground or starts it in
the background, and every other command finds it through a **run file**.

chakrit, 2026-11-29: "perhaps create `kagami serve` perhaps it writes a simple run file
and the cli just detect that. howabout also a `kagami start` where it start s in the
background for you."

| Command        | Behavior                                                                  |
| -------------- | ------------------------------------------------------------------------- |
| `kagami serve` | Run the proxy in the foreground. Write the run file on start, remove it on exit. |
| `kagami start` | Start `kagami serve` in the background, wait until it answers, then return. |

The minimal CI flow is two commands, with no config file (chakrit, 2026-11-29: "as
little as `kagami start` and `kagami run pnpm install` should be enough to get going
(default configuration of disk cache)"):

```sh
kagami start
kagami run pnpm install
```

### Run file (intended)

The run file is how the CLI detects a running server. Proposed shape, not yet agreed:

- Location: one per user, under the runtime directory (`$XDG_RUNTIME_DIR/kagami/`),
  falling back to the cache directory where no runtime directory exists (macOS).
- Contents: the server's address and port, its process ID, the config file it loaded,
  and its start time.
- Staleness: a run file whose process is gone, or whose address does not answer, counts
  as no server.

Open: whether `kagami run` with no running server fails, or starts a server for the
length of the command and stops it after. The analysis recommended the second, so that
`kagami run` alone also works.

Open: a `kagami stop` and a `kagami status` to pair with `start`.

## Environment commands

From the brief: kagami "must allow very easy to use local env injection".

| Command                 | Behavior                                                           |
| ----------------------- | ------------------------------------------------------------------ |
| `kagami env`            | Print the environment variables that point each tool at the server. |
| `kagami run <command…>` | Run the command with those variables set and the config injected, then restore, for example `kagami run pnpm install`. |
| `kagami inject`         | Write the tool config files a tool needs to use kagami.            |

`kagami inject` covers tools that environment variables cannot fully configure (chakrit,
2026-11-29: "i think kagami inject is supposed to do that: inject cargo config or
whatever config is needed"). Cargo is the first such case: its registry replacement may
need a config file ([`ecosystems.md`](ecosystems.md)).

`kagami run` injects only for the length of the command (chakrit, 2026-11-29: "for
kagami run it does a temporary inject and then restore").

Open: how restore survives interruption. A `kagami run` that is killed (a CI timeout,
`kill -9`) cannot restore in-process, and two runs at once could restore over each
other. Candidates: a backup of each original file plus a record of the inject that the
next kagami command finds and undoes, or injecting only where the tool reads a
per-invocation path (an env var naming a config file) so nothing needs restoring.

The variables per tool are in [`ecosystems.md`](ecosystems.md).

## Config commands

| Command         | Behavior                                         |
| --------------- | ------------------------------------------------ |
| `kagami init`   | Create the initial `kagami.toml`.                |
| `kagami layers` | Print the effective layer configuration.         |

More commands may follow; the brief leaves room ("whatever else").
