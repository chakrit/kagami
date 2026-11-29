# Ecosystems

Status: draft

From the brief: npm, Python, Ruby, Go, Rust, "Whatever else that's popular".

For each ecosystem kagami serves the registry's own protocol, rewrites download URLs in
indexes to point back at itself, and tells `kagami env` which variables point the tools
at it. The protocol and variable names below come from memory and are **unverified**:
check each against the tool's current docs before implementing it.

| Ecosystem | Protocol kagami serves                                                | Pointing the tool at kagami                                                       | URL rewriting                   |
| --------- | --------------------------------------------------------------------- | --------------------------------------------------------------------------------- | ------------------------------- |
| Go        | GOPROXY protocol; `@v/<ver>.info/.mod/.zip` immutable                 | `GOPROXY`; the checksum database can stay direct or be proxied                    | none                            |
| npm       | registry JSON (packuments) and tarballs                               | `npm_config_registry` (npm, pnpm); `YARN_NPM_REGISTRY_SERVER` (Yarn Berry)        | `dist.tarball` in packuments    |
| Python    | PEP 503 simple HTML and PEP 691 JSON; files served from a second host | `PIP_INDEX_URL`; `UV_DEFAULT_INDEX` (uv)                                          | file links in index pages       |
| Ruby      | compact index (`/versions`, `/info/<gem>`) and `/gems/*.gem`          | Bundler mirror setting (`BUNDLE_MIRROR__…`)                                       | none expected                   |
| Rust      | sparse index and crate downloads                                      | source replacement, not settable by env; `kagami inject` or the shim's `--config` | `dl` in the index `config.json` |

Cargo's docs mark every `source.*` key "Environment: not supported", so cargo needs a
config file or `cargo --config <file>` ([`cli.md`](cli.md), "How `kagami run`
injects").

Open: whether each tool accepts plain `http://127.0.0.1` without extra trust flags (pip
and cargo especially). This decides whether `kagami run` stays zero-config.

## Build order

Ecosystems are built in this order (chakrit, 2026-11-29):

1. Rust (cargo): "cargo first to basically self-dogfood"
2. npm
3. Python
4. Go
5. Ruby
6. Java
7. "everything else"

Java has no protocol notes yet; they are added here before it is built.

## Container registries

Kagami also caches container registries (chakrit, 2026-11-29: "docker support we still
should support docker registry caches tho, but not the `kagami run` use case."). It is
built last, after everything else (chakrit, 2026-11-29: "after, last even").

- Protocol: the OCI distribution API (`/v2/…` manifests and blobs). Blobs are addressed
  by digest, which fits the content-addressed artifact store ([`caching.md`](caching.md));
  manifests fetched by tag are an index, fetched once per server process.
- Pointing the tool at kagami is the operator's job in the container daemon's own
  config (Docker's `registry-mirrors`, containerd's registry hosts config), not
  `kagami run` or `kagami inject`. Docker's `registry-mirrors` applies only to Docker
  Hub *(unverified)*.
