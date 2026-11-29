# kagami

Kagami is a CLI-first, local-first mirror and cache for public upstream package
registries (npm, Python, Ruby, Go, Rust and others), with configurable cache layers and
storage backends. The repo has no code yet.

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

| Folder | What it is                                       | Commands |
| ------ | ------------------------------------------------ | -------- |
| `.`    | kagami itself (github.com/chakrit/kagami, `gh`)  | none yet |

## Practices

- Language: Rust. ga42 cannot run Rust builds: run every build and test through Dagu
  on a `big=yes` worker, following `~/work/control/dagu/guide.md`. Keep the DAGs in
  `~/.config/dagu/dags/` as `chakrit-kagami-<job>.yaml`, never in this repo.
- Git: trunk-based on `main`, per the `git-trunk` skill.
- Docs: none yet. Scaffold with `ace-docs` before the first durable design doc;
  `kagami.md` is the product brief to build the first spec from.
