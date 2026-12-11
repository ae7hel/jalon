# Changelog

All notable changes to Jalon are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Versioning policy

- A version is `MAJOR.MINOR.PATCH`, released as an annotated Git tag
  `vMAJOR.MINOR.PATCH` on `main`, from a merge commit of `dev`.
- While `MAJOR` is `0`, the public interface is not yet frozen: a `MINOR`
  bump may break a store or a documented interface, and a `PATCH` bump is
  a fix only. Once `MAJOR` is `1` or higher, the rules below apply.
- **MAJOR** (>= 1) — a change that breaks an existing store or a
  documented interface: the schema version, a command name, an option, an
  output format, an error code or an exit code.
- **MINOR** (>= 1) — new behavior that stays compatible: a command, an
  option, a relationship use, a new section of the brief.
- **PATCH** — a fix with no change to a documented interface.
- `1.0.0` is reached only when all of these hold: SPEC 1 to 12 implemented,
  the checks green on the four targets (Linux x86_64, Linux aarch64,
  macOS aarch64, macOS x86_64), the demo store rebuilt and verified, and
  at least one full session run on a second platform by someone other than
  the author.
- Every release updates `Cargo.toml`, adds a section here, and moves the
  schema version only with a migration (SPEC 3.9). `jalon --version`
  prints the crate version. There are no release assets yet: `install.sh`
  builds a local clone, and `jalon update` only prints how to update from
  source.

## [0.3.0] - 2026-12-11

Development build. Not yet 1.0: the core is usable and the brief, the agent
block and the process wrapper are in place, but I have tested it only on
Arch Linux (x86_64), so the multi-platform and long-run guarantees of
SPEC 11 are not yet verified elsewhere.

### Added

- One Relate single-file store, `.jalon/graph.rl`, with a lock, a backup,
  migration scaffold, export and restore.
- Sessions with the brief, and commands for tasks, decisions, processes,
  relationships, archiving and reading (`show`, `list`, `impact`, `log`,
  `file`).
- The agent block installed by `jalon init --agent-file`, at the top of the
  file, idempotent, with the seven-step loop and the decisions/habits rules.
- `jalon set --files`, used when a file is discovered after the task was
  created; `jalon add task --parent` for subtasks; a `hint:` line on
  `add task` when nothing is linked.
- `jalon start` with no option: `--model` and `--agent` default to
  `unknown`, so an agent that does not know its harness still starts.
- Session hooks for Claude Code, Cursor and Codex in `DOCS.md` §9.
- Text output colored on a terminal, `--json` on every command, and
  `NO_COLOR`.
- The committed demo store `demo/graph.rl`, built by `demo/seed.sh`, and the
  documented use of the `relate` CLI to inspect it without Jalon.

### Fixed

- A closed pipe (`jalon list | head`) no longer panics; output ends quietly.
- The agent block is written at the top of the file, and a block left at the
  bottom is moved there.

### Changed

- The README follows the five-section hackathon template, then documents the
  name, the agent routine, processes, sharing and the architecture.

## [0.2.0] - 2026-12-10

First tagged development build: the store layer, the model and rules, the
store commands, sessions and write commands, reading commands, the brief
and the process wrapper, plus `DOCS.md`. Earlier bootstrap commits have no
tag; their history is in Git.
