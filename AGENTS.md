# kagami

Kagami is a CLI-first, local-first mirror and cache for public package
registries (npm, Python, Ruby, Go, Rust and others), with configurable cache layers and
storage backends. One Rust binary crate; cargo is the first ecosystem built.

## Glossary

Use each word in this one sense, in docs, code and conversation (`docs/spec/overview.md`,
"Terms"):

| Term            | Means                                                                                                                                                                                                                                                   |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| registry        | any server that speaks an ecosystem's package protocol: a public registry, a mirror, or kagami as the tools see it                                                                                                                                      |
| public registry | the registry an ecosystem runs as its canonical home, which tools use out of the box: crates.io, registry.npmjs.org, PyPI, rubygems.org, Maven Central, Docker Hub                                                                                      |
| mirror          | a registry other than the public registry that serves the same protocol with a full or partial copy of it: a third-party public mirror (npmmirror.com, a university PyPI mirror) or one the operator runs (Verdaccio, devpi, Nexus, an internal server) |
| upstream        | a role, not a kind of server: wherever the `source` layer fetches a miss from; the public registry by default, or the mirrors the config lists                                                                                                          |
| package         | one named package in a registry: `serde`, `react`, `ace`                                                                                                                                                                                                |
| index           | a package's versions, tags and file hashes, as the registry lists them; never "metadata"                                                                                                                                                                |
| artifact        | one downloadable file of one version: a `.crate`, tarball, wheel                                                                                                                                                                                        |
| layer           | one cache store in the lookup chain: memory, disk, R2, `source`                                                                                                                                                                                         |

## ACE

This project's AI coding environment is managed by
[ACE](https://github.com/ace-rs/ace). Run `ace` to start a coding session.
Run `ace setup` if not yet configured.

Skills and conventions are provided by the **PRODIGY9 Coding School** school and
are symlinked into `.claude/skills/`. Skill edits go through
symlinks into the school clone — propose changes back to the school repo
when ready. Run `ace config` or `ace paths` to debug configuration issues.

## Control

Applies only inside a control setup: this folder is `~/work/chakrit/kagami` and the
org control's folder `~/work/chakrit/control` exists on this machine. If either is not
true, ignore this section; it belongs to another person's agent setup.

Inside the setup, you are `ga42:chakrit:kagami`, a project control under
`ga42:chakrit:control`. Your standing grant (this `## Control` section in full: session
start, rule entries, rulings, ports, processes) lives in engram project
`ga42-chakrit-kagami`, topic key `control/grant`. At session start and after a clear
or compaction, load it in full (`mem_search` the key, then `mem_get_observation` by ID)
and follow it before anything else.

## Repos

| Folder | What it is                                      | Commands                                                                                           |
| ------ | ----------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `.`    | kagami itself (github.com/chakrit/kagami, `gh`) | Dagu `chakrit-kagami-check` (fmt, clippy, test); `chakrit-kagami-dogfood` (ignored crates.io test) |

## Practices

- Language: Rust. ga42 cannot run Rust builds: run every build and test through Dagu
  on a `big=yes` worker, following `~/work/control/dagu/guide.md`. Keep the DAGs in
  `~/.config/dagu/dags/` as `chakrit-kagami-<job>.yaml`, never in this repo.
- Git: trunk-based on `main`, per the `git-trunk` skill.
- Rust conventions, crates and build targets: `docs/spec/rust.md`.
- `README.md` is for humans: what kagami is, how to install and use it, and where it
  stands. Keep it current in the same change as any user-facing change (chakrit,
  2026-11-29: "note to create and maintain a readme.md for humans as well"). Agent rules
  and design detail stay in this file and `docs/spec/`.
- `CHANGELOG.md`: add every user-facing change under `## [Unreleased]` in the same
  change. Releases follow `docs/spec/release.md`.
- `human.md` at the repo root, uncommitted, holds only blockers that need chakrit, kept
  brief: nothing informational, nothing the agent can decide (chakrit, 2026-11-29: "it's
  not a place for informing, it's only for human-needed blockers" and "Don't list stuff
  in human.md that i didn't need to decide. And keep it brief"). That includes a
  blocker that will need chakrit later, listed as soon as it is known; a decision the
  agent can make itself never goes in, now or later (chakrit, 2026-11-29: "A blocker
  that'd need a decision later is a blocker." and "Don't ask agents to put every single
  decision in there, agents will just invent shit for me to answer needlessly").

## Durable artifacts

`docs/` holds this project's durable record.

**`docs/spec/` is authoritative — read the relevant spec before working, and comply.**
It owes no justification: a rule that departs from mainstream practice, from what you
would have picked, or from what you expected is not grounds to escalate, annotate, or
re-open it. If a spec is wrong, raise it with the user and amend the spec.

**Everything settled is a `docs/spec/` amendment**, written as the user gave it — an
instruction you were given, an approach that was agreed, a library that was picked, a
convention or preference that was fixed. Record it with the steps in
`docs/spec/README.md`, "Recording a settled rule".

File new material by the gate, first match wins: our own design or surface → `spec/`.

**Before writing under `docs/`, read `docs/README.md`, then the destination folder's
`README.md`.** The root file defines the routing gate. The folder file defines its
filing test, filename format, and lifecycle rules. Both are binding.

**`docs/spec/README.md` indexes every spec file — keep it current.** Read the index
before adding a spec file, so you amend the existing doc on a subject instead of
writing a second one. Adding, renaming, or retiring a file updates its row in the same
change.
