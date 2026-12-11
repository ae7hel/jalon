# AGENTS.md

Instructions for every coding agent that works in this repository. Read this file, `SPEC.md` and `DEPENDENCIES.md` completely before changing anything.

## 0. Precedence and first steps

1. `SPEC.md` is the single source of truth for what Jalon does. This file says how to work on it. `DEPENDENCIES.md` is the register of the dependencies.
2. Order of authority: `SPEC.md`, then this file, then `DEPENDENCIES.md`, then the comments in the code. When two disagree, the higher one wins.
3. At the start of every session, read `SPEC.md` in full. Before each task, read again the sections listed for it in section 3.
4. If the specification is silent, ambiguous or contradicts itself, or if the Relate library cannot do what the specification requires, stop and report it (section 13). Do not guess and do not work around it.
5. Do not edit `SPEC.md`. Only the owner changes it.
6. You write and maintain `README.md` as the project evolves (section 9). It is part of every change, not a last step.

## 1. What this repository is

Jalon is a command-line tool in which coding agents and developers record the state of a software project (tasks, decisions, processes), so that a new session resumes from a short brief. It is one Rust executable, `jalon`, with the Relate graph database embedded as a library. The state lives in one file, `.jalon/graph.rl`. It runs on Linux and macOS.

## 2. Hard rules

These rules have no exception. A change that breaks one is rejected.

### Embedding

- **H1.** Jalon uses Relate only as the Rust library `relate`, linked into the executable. Never start the `relate` program, never use `relate serve`, Bolt, HTTP or MCP. The store never reaches the network: `jalon update` only prints, and `install.sh` builds a local clone. No HTTP client is linked and nothing calls `curl`. No code path may run `Command::new("relate")`.
- **H2.** The store is one file, `.jalon/graph.rl`. Never use a directory store.
- **H3.** Every command takes the lock on `.jalon/lock`, or on `<store>.lock` for a store named by `--store` or `JALON_STORE` (SPEC 3.4), before it opens the store and releases it after it closes the store (SPEC 3.6). `jalon run` never holds the lock while its child process runs (SPEC 7.1).

### Data and queries

- **H4.** All Cypher uses bound parameters. Never build query text from user, agent or file input. Labels, relationship types and property names are constants defined once, in `src/store/schema.rs`.
- **H5.** Labels, relationship types and property names are exactly those of SPEC 4. Changing one breaks every existing store.
- **H6.** One command is one transaction. All changes of a command, with their events, commit together or not at all (SPEC 3.6, 4.6).
- **H7.** Every change to the graph writes its events in the same transaction. A change without its event is a defect.
- **H8.** Never delete a node or an event. There is no delete command and no delete path in the code. Only relationships of the types listed in SPEC 9.8 can be removed, and only by `unlink`.
- **H9.** Ids, states, transitions, error codes, exit codes and output formats are exactly those of SPEC 4, 5, 8 and 9. Never add or rename a command, option, state, property, relationship, event kind or error code. If one seems missing, stop and report it.

### Code

- **H10.** Rust stable, minimum version 1.99, the minimum of the pinned `relate` 1.6 (`rust-toolchain.toml` pins the `stable` channel). Synchronous code only: no `async`, no `tokio`.
- **H11.** The only dependencies are those in the "Accepted" table of `DEPENDENCIES.md`, which are those of SPEC 12. Never run `cargo add` and never edit the dependency sections of `Cargo.toml` without an approved proposal (section 8). There are no dev-dependencies: tests use only the standard library and the built executable.
- **H12.** `unsafe` is allowed only in `src/store/lock.rs` and `src/process/os.rs`, for `libc` calls, and every `unsafe` block has a `// SAFETY:` comment. Code specific to one operating system (`#[cfg(target_os = ...)]`) lives only in those two files.
- **H13.** No `unwrap()`, `expect()` or `panic!` in non-test code, except on an invariant that is proven in a comment. Every failure maps to an error code of SPEC 9.3 and an exit code of SPEC 9.2.
- **H14.** Output is produced only in `src/output.rs`. No colors, no progress output, no debug output. Errors go to standard error as the `error:` and `fix:` lines of SPEC 9.3, or with `--json` to standard output as the JSON error object of the same section.
- **H15.** `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass. A `#[allow]` needs a comment that justifies it.
- **H16.** Keep the code simple: the owner is learning Rust. Small functions; explicit types in function signatures; plain `match` and `?`; no macros of your own; no trait objects or generics unless the code cannot work without them; structs own their data and carry no lifetimes. Comments explain why. A one-line comment marks any non-obvious Rust construct.

### Behavior

- **H17.** Linux and macOS behave the same. Any difference between them stays inside `src/process/os.rs` and `src/store/lock.rs`, behind functions that return the same types on both.
- **H18.** Stored times are integers: milliseconds since the epoch, UTC. Process start time and boot time are whole seconds since the epoch. Text output shows relative ages and UTC clock times only (SPEC 3.11).
- **H19.** Jalon reads the existence, start time, memory and CPU time of the processes it recorded, and ends only processes it recorded, only on `kill`, on `end --kill`, or by forwarding to its own process group the SIGINT or SIGTERM the user sends to a foreground `run` (SPEC 7.1, 7.3). Nothing is ended automatically.
- **H20.** Jalon writes only these files: those of SPEC 3.4, the file named by `init --agent-file`, the lines that `init` appends to `.gitignore`, and the file named by `export`.

### Tests

- **H21.** Every criterion of SPEC 11 has an automated integration test in `tests/`, whose function name starts with the criterion id (for example `c2_concurrent_take_one_winner`). A change of behavior comes with its tests in the same commit.
- **H22.** All pure logic has unit tests next to the code (section 7): every row of the transition table, every relationship rule, every error code, every boundary of the reconciliation tolerances, id generation, path normalization, `WHEN` parsing, ranking and the brief format.
- **H23.** For rules and transitions, write the failing test first, see it fail, then write the code.
- **H24.** Never delete, skip, weaken or `#[ignore]` a test to make a change pass. Never retry a flaky test: find and fix the cause. If a test seems wrong, report it.
- **H25.** Integration tests run the real executable (`env!("CARGO_BIN_EXE_jalon")`) in a fresh temporary project directory created under `std::env::temp_dir()`. Tests never touch this repository's own `.jalon/`, never need the network or the `relate` program, and never leave a process running. A criterion that needs a second writer (C3) takes the lock through the library's `store::lock` instead of a second program (SPEC 11).

### README

- **H26.** You own `README.md`. Any change that alters what a user sees or does (a command or option, an output, setup or build steps, platforms, the store, what the graph models) updates the README in the same pull request. A change is not done while the README is wrong or silent about it.
- **H27.** The README follows the hackathon template exactly (section 9): the five headings, in that order, with `Mode: single file` answered. Extra sections go after the five, never before or between them.
- **H28.** The README describes only what exists on the branch it is on. Every command in "Setup and run" has been run, in a clean temporary directory, before the pull request is opened. Never write "coming soon", never document a command that is not implemented, never claim a result you did not see.
- **H29.** The README is in English, short and concrete. No marketing language, no claim that the code does not back.

### Git

- **H30.** Never commit directly to `main` or `dev`. All work happens on a branch created from `dev` (section 6).
- **H31.** Every change enters `dev` through a pull request whose checks pass. Agents open pull requests; a human merges them. Only the owner merges `dev` into `main`.
- **H32.** One logical change per commit. The message is in the imperative and cites the SPEC sections it implements, for example `Implement take and release (SPEC 5.3, 9.6)`. Never commit secrets, build output or large binaries (the only binary store is `demo/graph.rl`).
- **H33.** Rebase your branch on `origin/dev` before you open a pull request. Never rebase, reset or force-push `dev` or `main`. Force-pushing your own feature branch is allowed only with `--force-with-lease`.

### Working style

- **H34.** Work in small steps: one command, one module or one criterion at a time. Do not rewrite files you do not need to touch. Do not refactor code unrelated to the task. Two agents never edit the same file at the same time: one agent per milestone slice.
- **H35.** A question from the owner is not a request to write code. Answer questions and requests for help by explaining the reasoning and the algorithm first. Write code when the task is an implementation task or when asked.
- **H36.** End every task with the report of section 13. Never state that a test passes without having run it.

## 3. Which part of the specification to read

| Task | Read in `SPEC.md` |
| --- | --- |
| Any task | 1, 2, 3.1, 3.6, 9.1 to 9.3 |
| Store, lock, schema, backup | 3, 4.7 |
| Types, relationships, states, rules | 4, 5 |
| Sessions | 6, 9.5 |
| Task, decision, relationship and archive commands | 4.5, 5, 9.6 to 9.8 |
| Reading commands and the event log | 4.6, 5.6, 9.10 |
| The brief | 5.6, 8 |
| Processes | 7, 9.9 |
| Help, completion, update, installation | 9.1, 9.11, 12 |
| Sharing and schema versions | 3.8, 3.9, 9.4 |
| Agent contract | 10 |
| Tests | 11 |
| Dependencies and build | 12 |
| Writing the README | 1, 3.1, 3.3, 4, 5 |

## 4. Repository structure

```text
jalon/
├── AGENTS.md                  This file
├── SPEC.md                    The specification (owner only)
├── DEPENDENCIES.md            Register of dependencies and proposals (section 8)
├── README.md                  Public documentation, owned by the agents (section 9)
├── DOCS.md                    Deeper guide: architecture, commands, hooks
├── CHANGELOG.md               One section per released version, SemVer
├── LICENSE                    MIT
├── install.sh                 Installer: local build, `--no-build`, `--uninstall`, completion injection
├── Cargo.toml                 Crate `jalon` (library and binary); the dependencies of DEPENDENCIES.md
├── Cargo.lock                 Committed; pins the `relate` version
├── rust-toolchain.toml        Stable channel, minimum Rust 1.99 (the minimum of `relate` 1.6)
├── .gitignore                 Includes `.jalon/`, `target/` and `*.rl.lock` (the lock of a store named with `--store`, SPEC 3.4)
├── src/
│   ├── main.rs                Thin entry point: calls the library, maps errors to exit codes
│   ├── lib.rs                 Declares the modules below
│   ├── cli.rs                 clap definitions of every command and option (SPEC 9)
│   ├── error.rs               Error codes, `error:` and `fix:` lines, JSON error (SPEC 9.3)
│   ├── output.rs              Text and JSON rendering, relative ages (SPEC 3.11, 9.1)
│   ├── session.rs             Session resolution (SPEC 6.2)
│   ├── brief.rs               Brief building and rendering (SPEC 8)
│   ├── completions.rs         bash, zsh and fish completion scripts (SPEC 9.11)
│   ├── update.rs              `jalon update`, print only (SPEC 9.11)
│   ├── agent_block.rs         The text installed by `init --agent-file` (SPEC 10.2)
│   ├── store/
│   │   ├── mod.rs             Discovery, open and close, backup, restore, export, migration
│   │   ├── lock.rs            Lock on `.jalon/lock` with retry and timeout (SPEC 3.6)
│   │   ├── schema.rs          Constants for labels, types, properties; constraints, indexes, Meta
│   │   ├── query.rs           Parameterized Cypher helpers
│   │   └── events.rs          Event writer (SPEC 4.6)
│   ├── model/
│   │   ├── mod.rs             Rust types for Task, Decision, Process, Session, File, Event
│   │   ├── ids.rs             Id generation (SPEC 4.2)
│   │   └── rules.rs           Transitions, cycle checks, computed states, ranking (SPEC 5)
│   ├── process/
│   │   ├── mod.rs             Reconciliation (SPEC 7.2)
│   │   ├── run.rs             The `run` wrapper and the detached supervisor (SPEC 7.1)
│   │   └── os.rs              Process existence, start time, memory, CPU, boot time, group kill
│   └── commands/
│       ├── mod.rs             Dispatch
│       ├── store_cmds.rs      init, info, doctor, export, restore
│       ├── session_cmds.rs    start, brief, end, ping
│       ├── task_cmds.rs       add task, set, take, release, done, cancel, reopen
│       ├── decision_cmds.rs   add decision, decide, reject, supersede
│       ├── link_cmds.rs       link, unlink, archive, unarchive
│       ├── process_cmds.rs    run, reconcile, kill, adopt
│       └── read_cmds.rs       show, list, impact, log, file
├── tests/
│   ├── common/mod.rs          Temporary projects, running the executable, process guards
│   ├── embedding.rs           E1 to E3
│   ├── sharing.rs             S1, S2
│   ├── concurrency.rs         C1 to C5
│   ├── rules.rs               R1 to R5
│   ├── processes.rs           P1 to P3
│   ├── brief.rs               B1, B2
│   ├── output.rs              O1, O2
│   ├── cli.rs                 Every command of SPEC 9 runs at least once
│   ├── json.rs                Global `--json` on every command
│   ├── security.rs            Query injection, paths, invalid values
│   ├── install.rs             install.sh on a local checkout and `jalon update`
│   ├── readme.rs              README follows the template (section 9)
│   └── dependencies.rs        Cargo.toml matches DEPENDENCIES.md (section 8)
└── demo/
    ├── seed.sh                Builds the demo store with `jalon` commands only
    ├── graph.rl               The committed demo store
    └── README.md              Walk-through of the demo
```

This repository's own `.jalon/` is ignored by Git. The only store that is committed is `demo/graph.rl`.

## 5. Quick reference

This section repeats key facts for speed. If it differs from `SPEC.md`, `SPEC.md` wins.

| Item | Value |
| --- | --- |
| Executable and crate | `jalon` |
| Store, lock, logs, backup | `.jalon/graph.rl`, `.jalon/lock`, `.jalon/logs/`, `.jalon/graph.rl.bak` |
| Environment | `JALON_STORE`, `JALON_SESSION`, `JALON_STALE_MINUTES` (15), `JALON_LOCK_TIMEOUT_MS` (10000) |
| Exit codes | 0 success, 1 refused, 2 usage, 3 store problem, 4 store busy |
| Node labels | `Task`, `Decision`, `Process`, `Session`, `File`, `Event`, `Meta` |
| Relationships | `DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON`, `SUPERSEDES`, `SERVES`, `TOUCHES`, `CREATED` |
| Id prefixes | `t-` Task, `d-` Decision, `p-` Process, `s-` Session, followed by 4 base-36 characters |
| Task states | `todo`, `in_progress`, `done`, `cancelled` |
| Decision states | `open`, `decided`, `rejected` |
| Process states | `running`, `exited`, `killed`, `lost` |
| Session states | `active`, `ended` |

Every command and option is listed in SPEC 9. The commands are:

```text
init info doctor export restore
start brief end ping
add task | set | take | release | done | cancel | reopen
add decision | decide | reject | supersede
link unlink archive unarchive
run reconcile kill adopt
show list impact log file
help completions update
```

## 6. Git workflow

### 6.1 Branches

| Branch | Purpose | How it changes |
| --- | --- | --- |
| `main` | What judges and users see. Always builds, always passes every test, always has a correct README | Only by a pull request from `dev`, merged by the owner with a merge commit. Tagged for releases |
| `dev` | Integration of finished work | Only by pull requests from work branches, squash-merged by a human |
| `feat/<milestone>-<name>` | New behavior, for example `feat/m5-take-release` | Created from `dev`, deleted after merge |
| `fix/<milestone>-<name>` | Bug fix, for example `fix/m3-cycle-message` | Created from `dev`, deleted after merge |
| `test/<milestone>-<name>` | Tests only, for example `test/m8-reconcile-rows` | Created from `dev`, deleted after merge |
| `docs/<name>` | README and documentation only, for example `docs/readme-setup` | Created from `dev`, deleted after merge |
| `chore/<name>` | Tooling, CI, dependency upgrades, for example `chore/deps-sysinfo` | Created from `dev`, deleted after merge |

`main` and `dev` are never edited directly, not even for a typo.

### 6.2 Daily flow

```bash
git switch dev && git pull --ff-only             # start from the latest dev
git switch -c feat/m5-take-release               # one branch per task
# write the test, see it fail, write the code, update the README (H26)
git add -p && git commit -m "Implement take and release (SPEC 5.3, 9.6)"
git fetch origin && git rebase origin/dev        # H33
cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test
git push -u origin feat/m5-take-release          # then open the pull request into dev
```

### 6.3 Pull requests

- The base is `dev`. One pull request covers one milestone slice or less.
- The title is in the imperative and cites SPEC sections. The description follows this checklist:

```markdown
## What
One or two sentences.

## SPEC sections
For example 5.3, 9.6.

## Tests
Commands run and their result.

## README
- [ ] The README is updated for this change, or the change has no user-visible effect
- [ ] The commands of "Setup and run" were re-run in a clean directory

## Dependencies
- [ ] No dependency added or changed, or the approval of the proposal is linked

## Blocked or ambiguous
None, or the quoted SPEC lines.
```

- The local checks of section 7.4 must pass before a human merges. A pull request that touches a hard rule of section 2 is closed.
- If your branch conflicts with `dev` outside the files of your task, stop and report it instead of resolving it.

### 6.4 Releases and fixes

- When the milestones to ship are merged and the checks are green on `dev`, the owner opens a pull request `dev` into `main`, merges it with a merge commit, and tags `main` with an annotated `vMAJOR.MINOR.PATCH`. The number follows section 6.6; `Cargo.toml`, `CHANGELOG.md` and the tag always agree. No release workflow is configured at the moment: a tag carries no assets.
- A defect found on `main` is fixed on `fix/<name>` created from `main`, merged into `main` by the owner, then merged into `dev` by a pull request.

### 6.5 Repository settings (done by a human)

- `main` and `dev` are protected: a pull request is required, the checks on the four targets are required when CI is configured, force-push and deletion are forbidden.
- `dev` accepts squash merges only; `main` accepts merge commits only.
- Merged branches are deleted automatically.

### 6.6 Versioning

Semantic Versioning, in `Cargo.toml`, in `CHANGELOG.md` and in the tag.

| Change | Number |
| --- | --- |
| A store that no longer opens, a renamed or removed command, option, output format, error code or exit code | MAJOR |
| A new command, option, relationship use, brief section, always compatible | MINOR |
| A fix with no change to a documented interface | PATCH |

- A release is one commit that bumps the version and adds its `CHANGELOG.md` section, merged `dev` into `main` with a merge commit, then tagged on `main`.
- The tag is annotated and unique: `git tag -a v0.3.0 -m "Jalon 0.3.0"`. Never move or delete a published tag.
- While `MAJOR` is `0`, a `MINOR` bump may break a store or a documented interface; a `PATCH` bump is a fix only. `1.0.0` is reached only when SPEC 1 to 12 are implemented, the checks are green on the four targets, the demo store is rebuilt and verified, and at least one full session has run on a second platform by someone other than the author.
- The schema version of SPEC 3.9 is not the crate version and moves only with a migration.
- `jalon --version` prints the crate version; `install.sh` installs the build of the clone it sits in, and `jalon update` only prints how to update from source.

## 7. Tests

### 7.1 Layers

| Layer | Where | What it checks | Command |
| --- | --- | --- | --- |
| Unit | `#[cfg(test)] mod tests` at the bottom of each file in `src/` | Pure logic with no store and no process: ids, path normalization, `WHEN` parsing, relative ages, transitions, cycle detection, computed states, ranking, brief and error rendering, the agent block text | `cargo test --lib` |
| Integration | `tests/*.rs` | The criteria of SPEC 11 that have a test (section 7.4 lists the gaps), with the real executable and a real store | `cargo test --test <file>` |
| Repository | `tests/readme.rs`, `tests/dependencies.rs` | The README follows the template; `Cargo.toml` matches `DEPENDENCIES.md` | `cargo test --test readme --test dependencies` |
| Platform | Not configured | Nothing: only Linux x86_64 has been run, by the author | — |

### 7.2 What the unit tests cover

- **Transitions.** For each row of SPEC 5.3, one test that the transition is accepted and one test per invalid starting state that it is refused.
- **Computed states.** Each row of SPEC 5.2, including a `blocked` task that is already `in_progress`, and the boundary of `interrupted` at `JALON_STALE_MINUTES`.
- **Relationships.** For each rule of SPEC 4.5, one accepting and one refusing case, including cycles of length 1, 2 and 3.
- **Errors.** Each error code of SPEC 9.3 that has a test is checked with its `error:` and `fix:` lines and its JSON form. Several codes have no test yet; section 7.4 lists them.
- **Boundaries.** Reconciliation tolerances: boot time at 59, 60 and 61 seconds; start time at 2, 3 and 4 seconds. Brief caps at the cap and at the cap plus one. `--limit` at 1 and 1000.
- **Parsing and formatting.** `WHEN` values in every accepted form and every rejected form; titles of 0, 1, 120 and 121 characters; relative ages; path normalization with `.`, `..`, absolute paths and paths outside the root.
- **Ranking.** Every tie-breaker of SPEC 5.6.

### 7.3 Rules for integration tests

- Name each test after its criterion: `c4_sigkill_leaves_a_valid_store`.
- A test creates its project directory under `std::env::temp_dir()` with a unique name and removes it at the end.
- A test that starts processes uses a guard type in `tests/common/mod.rs` that ends them when it is dropped, even if the test fails. Use `sleep` or a small shell script as the process.
- Tests depend on no wall-clock time except through `JALON_STALE_MINUTES`, and on no network, no `relate` program and no order of execution.
- Tests use a real store. Never replace Relate with a fake.
- Keep the suite fast: small stores, no fixed sleeps longer than needed, polling with a timeout instead.

### 7.4 Continuous integration

No CI workflow is configured in this repository at the moment: the checks run locally on the machine of the author. Before a pull request, run `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`. When a workflow is added again, it must run those three commands on the four targets: Linux x86_64, Linux aarch64, macOS aarch64 and macOS x86_64.

Coverage gaps at the moment: S2 and B1 have no test, P1 covers one of its six rows, and C4 repeats 40 SIGKILL iterations where SPEC 11 asks for 200. Several error codes of SPEC 9.3 have no direct test either (`schema_unsupported`, `store_busy`, `no_session`, `several_sessions`, `wrong_type`, `open_child`, `not_archivable`, `outside_root`, `process_error`). No platform other than Linux x86_64 has been run.

## 8. Dependencies

`DEPENDENCIES.md` is the only place where dependencies are listed, justified and discussed.

- The `[dependencies]` section of `Cargo.toml` equals the "Accepted" table of `DEPENDENCIES.md`. `tests/dependencies.rs` fails on any difference and on any `[dev-dependencies]` or `[build-dependencies]` section.
- The default answer to a new dependency is no. Use the standard library first.
- To propose a dependency, open a pull request `docs/dep-<name>` that adds a proposal to the "Proposals" section of `DEPENDENCIES.md`, using its template. That pull request does not touch `Cargo.toml` or any code.
- The owner decides. An accepted proposal is moved to the "Accepted" table; a refused one is moved to "Rejected" with its reason.
- Only after acceptance does a second pull request add the crate to `Cargo.toml` and use it. Agents never run `cargo add`.
- Upgrading a crate is a pull request `chore/deps-<name>` that runs   `cargo update -p <name>`, states the reason, and passes the checks of section 7.4. Upgrading `relate` also needs the owner's approval.
- Transitive dependencies are not listed.

## 9. README

### 9.1 Ownership

You write and maintain `README.md`. It is the first thing a judge or a user reads, and it must be true at every commit. The hackathon rules shape it: it must answer one question directly, how Jalon uses Relate and why, and a judge must be able to clone the repository, follow it and see the demo graph without asking anything.

### 9.2 Template

The README starts with these five sections, with these headings, in this order. This is the official template of the hackathon:

```markdown
# Project name
One-line pitch.

## Use case
What problem it solves and which relationships matter.

## How it uses Relate
- Mode: in memory | directory | single file
- Why this mode:
- What the graph models:

## Setup and run
Prerequisites, install steps, and the commands to reach a first result.

## Where the data lives
Path to the persistent store in this repo.
```

The hackathon wording to satisfy: "Your README must answer one question directly: how are you using Relate, and why? Relate can run in memory, as a directory, or as a single file, so tell us which mode you chose and why."

### 9.3 What each section contains

| Heading | Content |
| --- | --- |
| `# Jalon` and the pitch | The heading is `# Jalon`. The pitch is one line, for example: "Jalon keeps the state of your agents' work in one graph file, so a new session resumes in seconds after a cut." |
| `## Use case` | The three problems (power and connection cuts, model switching, orphan processes) in a few lines. Then the relationships that matter and what each one gives: `DEPENDS_ON` gives blocked and ready tasks and the unblock count; `BASED_ON` and `SUPERSEDES` give the decisions in force and the doubtful items; `SERVES` and `CREATED` give the owner of each process and so the orphans; `TOUCHES` links work to files; `SUBTASK_OF` gives the breakdown of a task |
| `## How it uses Relate` | `- Mode: single file`. `- Why this mode:` one file `.jalon/graph.rl` is portable (committed, copied or shared with `jalon export`), survives a cut (fsync'd write-ahead log), can be inspected by anyone, and needs no server; a directory spreads the state over many files; memory loses it at exit. `- What the graph models:` the node types and relationships of SPEC 4, and the questions the graph answers. A sentence states that Relate is embedded in the `jalon` executable as a library and that the `relate` program is not needed |
| `## Setup and run` | Prerequisites (Linux or macOS; the development machines are Arch Linux, so that is the only platform the README claims as tested). The build from source (`rustup`, `cargo build --release`, `./install.sh`), the completion, and `jalon update`, which only prints how to update from source. The commands to a first result: `jalon init`, `jalon start`, `jalon add task`, `jalon take`, `jalon done`, `jalon brief`. The command that shows the demo: `jalon --store demo/graph.rl brief` |
| `## Where the data lives` | `demo/graph.rl`, the committed demo store, and `.jalon/graph.rl` in any project after `jalon init`. How to inspect it |

### 9.4 Extra sections

After the five sections, the README may continue with short sections: `## Commands` (every implemented command, one line each), `## Development` (build, test, branches, pointing to `AGENTS.md`), `## License`. Extra sections never come before or between the five.

### 9.5 When to update it

| Change | Update in the README |
| --- | --- |
| A command or option is added or changed | `Commands`, and `Setup and run` if the first-result commands change |
| A node type, relationship or state changes | `How it uses Relate` (what the graph models) and `Use case` (the relationships that matter) |
| The store location or mode changes | `Mode`, `Why this mode`, `Where the data lives` |
| Install or build steps, platforms or dependencies change | `Setup and run` |
| The demo store changes | `Setup and run` and `Where the data lives` |
| A milestone is merged | Read the whole README again and correct whatever is now false |
| The install, completion or update changes | `Setup and run` and `Commands` |

### 9.6 Before every pull request

1. In a clean temporary directory, run every command of `Setup and run`, in order. The output must match what the README says.
2. Run `cargo test --test readme`. It checks that the five headings exist in order and that the line `- Mode: single file` is present.
3. Tick the README lines of the pull request template.

## 10. Work plan

Do the milestones in order. A milestone is finished only when its "Done when" line holds, and every milestone includes the README changes of section 9.5. Milestones that share a dependency can be done in parallel by different agents, one agent per milestone slice, on separate branches (section 6).

| # | Milestone | Depends on |
| --- | --- | --- |
| M0 | Bootstrap | none |
| M1 | Embedding spike | M0 |
| M2 | Store layer | M1 |
| M3 | Model and rules | M2 |
| M4 | Store commands | M3 |
| M5 | Sessions and write commands | M3 |
| M6 | Reading commands | M5 |
| M7 | Brief | M5 |
| M8 | Processes | M5 |
| M9 | Agent contract | M4 |
| M10 | Conformance and release | M4 to M9 |
| M11 | Delivery | M10 |

### M0. Bootstrap

- Create the crate `jalon` as a library with a thin binary, `rust-toolchain.toml`, `Cargo.toml` with exactly the dependencies of `DEPENDENCIES.md`, `LICENSE` (MIT), `.gitignore`, `install.sh` and the repository tests. No CI workflow is configured at the moment.
- Create `README.md` with the five template sections, each already true for an empty project, and `tests/readme.rs` and `tests/dependencies.rs`.
- Create the branches `main` and `dev`.
- The checks of section 7.4 run locally: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.
- Done when those checks pass on an empty `main`, and the two repository tests pass.

### M1. Embedding spike (SPEC 3.1 to 3.3)

- In `src/store/`, create or open `.jalon/graph.rl` through the `relate` library, run a parameterized write and a read, close, reopen, and read the data back.
- Verify that the store opens and keeps every acknowledged write after the process was killed with SIGKILL during a write loop.
- Done when tests E3 and a first version of C4 pass.

### M2. Store layer (SPEC 3, 4.2, 4.3, 4.6, 4.7)

- Store discovery (SPEC 3.5), lock with retry and timeout giving exit code 4, open and close, schema creation (constraints, indexes, Meta node with `project_id` and `schema_version`), schema version check with the migration scaffold (SPEC 3.9), backup and restore copies, the parameterized query helper, the event writer using `Meta.next_seq`, id generation, and file path normalization (SPEC 4.4).
- Done when each of these has unit tests and S2 and C3 pass.

### M3. Model and rules (SPEC 4, 5)

- Rust types for each node kind, relationship validation (node types, no cycle, at most one parent, at most one supersession), the transitions of SPEC 5.3, the computed states of SPEC 5.2, archiving rules, and the ranking queries of SPEC 5.6, including the unblock count with chains of at most 50 links.
- Done when the unit tests of section 7.2 for these rules pass and R1, R2, R3 and R5 pass.

### M4. Store commands (SPEC 3.4, 3.8, 3.9, 9.4)

- `init` (with `--from`; `--agent-file` is left to M9), `info`, `doctor`, `export`, `restore`, and the `.gitignore` lines.
- Done when S1, S2 and E3 pass.

### M5. Sessions and write commands (SPEC 6, 9.5 to 9.8)

- `start` (creates the session and prints the `START` line; the brief arrives in M7), `end` without processes, `ping`, session resolution, then `add task`, `add decision`, `set`, `take`, `release`, `done`, `cancel`, `reopen`, `decide`, `reject`, `supersede`, `link`, `unlink`, `archive`, `unarchive`.
- Done when C1, C2, R1 to R5 and O1 pass for these commands.

### M6. Reading commands (SPEC 4.6, 5.6, 9.10)

- `show`, `list`, `impact`, `log`, `file`, with text and `--json` output.
- Done when O2 passes for these commands and each has a test of its lines and its order.

### M7. Brief (SPEC 5.6, 8)

- Build the brief with its sections, caps, ordering and markers (`doubtful`, cancelled dependency), render it as text and as JSON, and print it from `start` and `brief`.
- Done when B1 and B2 pass.

### M8. Processes (SPEC 7, 9.9)

- `src/process/os.rs` for Linux and macOS: existence, start time, memory, CPU time, boot time, ending a process group.
- `run` (foreground, `--detach`, the supervisor), `reconcile`, `kill`, `adopt`, and `end` with `--kill` and `--detach`.
- Done when P1, P2, P3 and C5 pass on Linux and on macOS.

### M9. Agent contract (SPEC 10)

- `init --agent-file`: write the exact block of SPEC 10.2 between its markers, creating the file if missing and replacing a previous block.
- Done when a test compares the written block with the text of SPEC 10.2 and checks that a second `init` changes nothing.

### M10. Conformance and release (SPEC 11, 12)

- Every criterion of SPEC 11 has its test and passes on the four targets.
- Done when the tests are green on the four targets. No release assets are published: `install.sh` builds a local clone.

### M11. Delivery

- Final review of `README.md` against the template, `demo/seed.sh`, the committed `demo/graph.rl` and `demo/README.md`.
- Done when a fresh clone, following only the README, reaches the demo brief in under five minutes.

## 11. Definition of done for any change

A change is done when all of these hold:

1. `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass on your machine.
2. The new or changed behavior has unit and integration tests, and each test fails without the change.
3. No hard rule of section 2 is broken, and no dependency was added or changed without an approved proposal.
4. The README is correct for this change, and the commands of "Setup and run" were re-run in a clean directory.
5. No `TODO` remains without a reference to a milestone of section 10.
6. The commit messages cite the SPEC sections implemented, and the work is on a branch of section 6.1.
7. The pull request follows the template and the report of section 13 is written.

## 12. Commands

```bash
cargo build --release                        # build target/release/jalon
cargo test                                   # all tests
cargo test --lib                             # unit tests
cargo test --test concurrency                # one integration test file
cargo test --test readme --test dependencies # repository checks
cargo test --test cli --test json --test security --test install # commands, JSON, hardening, installer
./install.sh                               # build this clone, install it and its completion
./install.sh --uninstall                     # remove the executable and the completion
sh -n install.sh                             # installer syntax
cargo fmt --all                              # format
cargo clippy --all-targets -- -D warnings    # lint
```

## 13. Reporting and stopping

### Report at the end of every task

1. Files changed.
2. SPEC sections implemented.
3. Tests added, the commands run and their result.
4. README changes made, or why none were needed.
5. How the owner can verify the change.
6. Anything blocked or ambiguous, quoting the SPEC lines involved. Write "None" if there is nothing.

### Stop and ask the owner when

- The specification is silent, ambiguous or contradicts itself.
- The Relate library cannot do what the specification requires.
- A test cannot pass without changing the specification.
- A new dependency, command, option, property or state seems necessary.
- A hard rule of section 2 seems to conflict with the task.
- A branch conflicts with `dev` outside the files of your task.
