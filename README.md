# Jalon

Jalon keeps the state of your agents' work in one graph file, so a new session resumes in seconds after a cut.

## Use case

Agent work fails in three ways. A connection or power cut ends a session at any moment. Moving to a smaller model means a new session with no context. And an interrupted session leaves background processes running that nobody tracks.

Jalon answers with a durable graph that the agents write themselves: tasks, decisions and processes, with typed relationships. A session becomes disposable, and resuming is a query, not a replayed transcript.

The relationships that matter:

- `DEPENDS_ON` gives blocked and ready tasks, and the unblock count that ranks what frees the most work.
- `BASED_ON` and `SUPERSEDES` give the decisions in force, and mark as `doubtful` the work that rests on a rejected or replaced decision.
- `SERVES` and `CREATED` give the owner of each process, and so the orphans left by an interrupted session.
- `TOUCHES` links work to the files it concerns.
- `SUBTASK_OF` gives the breakdown of a task.

### Stored and computed

The store holds facts only: task `status` (`todo`, `in_progress`, `done`, `cancelled`), decision `status` (`open`, `decided`, `rejected`), process `status` (`running`, `exited`, `killed`, `lost` — `lost` is written by `reconcile` when a process disappeared without an exit record), `claimed_by`, `archived`, the notes and the events.

The words `ready`, `blocked`, `doubtful`, `superseded`, `orphan` and `interrupted` are computed from the graph each time a command runs. Nothing writes them to a node, so they cannot go stale and there is no maintenance pass to run. A query with the `relate` CLI sees the stored facts; the computed labels appear only through Jalon.

## How it uses Relate

Jalon stores its state in a plain Relate database: there is no Jalon-specific file format and no DSL of its own. Every node and relationship can be read or queried directly with the `relate` CLI; Jalon only adds commands, computed labels (`ready`, `blocked`, `doubtful`, `orphan`, ...) and the event log on top.

- Mode: single file
- Why this mode: the whole project state is one file, `.jalon/graph.rl`, so it can be committed, copied or shared with `jalon export`, and it survives a cut because writes go through Relate's fsync'd write-ahead log in `full` durability mode. A directory store would spread the state over many files; an in-memory store would lose it at exit. No server is needed: Relate is linked into the `jalon` executable as the Rust library `relate`, and the `relate` program is never started.
- What the graph models: seven node labels (`Task`, `Decision`, `Process`, `Session`, `File`, `Event`, `Meta`) and seven relationship types (`DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON`, `SUPERSEDES`, `SERVES`, `TOUCHES`, `CREATED`). The graph answers the questions a new session has: what is in progress, what is ready, what is blocked and by what, which decisions hold, which were rejected, which process is an orphan, and what happened, in the event log.

## Setup and run

I have tested Jalon on **Arch Linux (x86_64)** only. macOS and other Linux distributions are supported by the design, but I have not run them: report what you find on another system.

Jalon is built from source: there are no prebuilt release assets. The only requirements are Rust 1.99 or newer (the minimum of `relate` 1.6) and a C library; installing Rust with `rustup` also needs `curl`. On Arch Linux:

```bash
sudo pacman -S --needed base-devel curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
git clone https://github.com/ae7hel/jalon && cd jalon
./install.sh                  # cargo build --release, install it, add the completion
jalon --version
```

`./install.sh` builds this clone, installs `target/release/jalon` into `~/.local/bin` and adds the completion of your shell, so `jalon` answers in every new shell of the machine. `--no-build` installs the build already in `target/release/` without recompiling, which is the fast loop while you work on the code.

The manual steps do the same on any Linux or macOS machine with a stable toolchain:

```bash
cargo build --release
install -Dm755 target/release/jalon "$HOME/.local/bin/jalon"
jalon completions bash > "$HOME/.local/share/bash-completion/completions/jalon"
```

Nothing is compiled for another platform: build on the machine that runs Jalon.

### Uninstall

```bash
./install.sh --uninstall                                                          # from the clone
```

It removes `~/.local/bin/jalon` and the `jalon` completion block from `~/.bashrc` or `~/.zshrc`, or the completion file of `fish`, and nothing else. No store is touched: `.jalon/graph.rl` stays in each project and `demo/graph.rl` stays in this repository. Pass `--install-dir DIR` when Jalon was installed elsewhere, and delete a project's `.jalon/` by hand when its state is not wanted any more.

### First result

```bash
mkdir my-project && cd my-project
jalon init --agent-file AGENTS.md      # creates .jalon/graph.rl and installs the agent rules
jalon start                             # no option needed; add --model/--agent if known
jalon add task "Write the refresh tests" --priority 1 --files src/refresh.rs
jalon take t-xxxx                       # the id printed by `add task`
jalon done t-xxxx --note "green"
jalon brief
```

Commands that write need an active session; `jalon start` creates one. `jalon end --kill` (or `--detach`) closes it and writes `.jalon/graph.rl.bak`. The last tagged build is [`v0.3.1`](https://github.com/ae7hel/jalon/tree/v0.3.1); `git clone --branch v0.3.1 https://github.com/ae7hel/jalon` gets exactly that code. To make your agent run this without being asked, see [Make the agent use it](#make-the-agent-use-it).

### Agent file

`jalon init --agent-file AGENTS.md` writes the rules an agent follows between two HTML comment markers, `jalon:begin` and `jalon:end`, at the top of the file, creating it when it is missing and replacing a previous block in place. Agents that read `AGENTS.md` (or `CLAUDE.md`, `.cursorrules`) apply it on their own; `jalon doctor` reports `agent rules` as `fail` when the markers are absent. If you prefer to paste the block by hand, it is:

```markdown
<!-- jalon:begin -->
## Project state (jalon)

This project keeps its working state in a local graph. `jalon help` lists every command.

Core loop:
1. Open: `jalon start`. It needs no option: add `--model <model> --agent <agent>` only when you know them. Read the brief it prints; do not ask the user what was going on.
2. Plan: if the work is not in the brief yet, add one task per step: `jalon add task "<title>" --files <paths> --depends-on <ids> --parent <id>`. One task is one outcome and a few files; when a task is too large, make it a parent and add the parts with `--parent`. Then `jalon brief` again.
3. Work the list one task at a time: take the first `READY` line of the brief, `jalon take <id>`, do it, `jalon done <id> --note "<where it stands>"`, and start the next `READY`. `done --next <id>` takes the next task in the same call.
4. Before editing a file: `jalon file <path>` shows the tasks and decisions that concern it; add a file found later with `jalon set <id> --files <path>`.
5. Long command: `jalon run --task <id> -- <command>`. Never start a background process directly.
6. Commit, then keep the hash with the task: `jalon set <id> --note "commit <sha>"`.
7. Stop: always `jalon end --kill`, or `jalon end --detach` to keep processes running.

Decisions: `jalon add decision "<title>" --status decided --reason "..."`; a failed approach with `--status rejected --reason "..."`. Never contradict a DECIDED item: `jalon supersede <id> "<new title>" --reason "..."`. Do not retry a REJECTED approach.

Habits: one-line titles, detail in `--body`. Before a long operation and before stopping: `jalon set <id> --note "..."`. Nothing is deleted; archive only when asked.
<!-- jalon:end -->
```

### Help, completion and update

```bash
jalon help                  # every command
jalon help add task         # the options of a command
jalon add task --help       # the same text
jalon completions fish > ~/.config/fish/completions/jalon.fish
jalon update --check        # print the installed version and the update path
jalon update                # print how to update from source
```

Every command accepts `--json`, before or after the command name.

The committed demo graph, built with `jalon` commands by `demo/seed.sh`:

```bash
jalon --store demo/graph.rl brief
jalon --store demo/graph.rl list --all
```

## Where the data lives

The persistent store of a project is `.jalon/graph.rl`, created by `jalon init`. It is a standard Relate single-file store: the write-ahead log, the snapshot and the catalog in one file. Its siblings are `.jalon/graph.rl.bak` (written by `jalon end`), `.jalon/graph.rl.corrupt` (kept by `jalon restore`), `.jalon/lock` and `.jalon/logs/`.

The store committed in this repository is `demo/graph.rl`, used by the demo commands above.

The file is a standard Relate single-file store, not a Jalon format. The official `relate` CLI opens it, so a judge can inspect the graph without Jalon at all. Install it once with `curl -sSfL https://relatedb.ai/install.sh | bash`, then:

```bash
relate --database demo/graph.rl --read-only "MATCH (t:Task) RETURN count(t) AS tasks"
relate --database demo/graph.rl --read-only "MATCH (d:Decision) RETURN d.id, d.title, d.status ORDER BY d.id"
``` With `--store` or `JALON_STORE`, Jalon writes the lock, the backup and the logs next to that store instead.

## Make the agent use it

`jalon init --agent-file AGENTS.md` writes the rules, but an agent that never opens the file, or that does not know its model, skips them. Two more layers make the routine hold: a session hook that runs `jalon start` and puts the brief in the agent's context, and the refusal of every write outside a session, whose error says `run jalon start first`.

```mermaid
flowchart LR
  hook["SessionStart hook"] --> start["jalon start"]
  start --> brief["brief"]
  brief --> ready{"READY line?"}
  ready -->|yes| take["jalon take"] --> work["work"] --> done["jalon done --note"] --> brief
  ready -->|no| end["jalon end --detach"]
  end --> hook2["SessionEnd hook"]
```

The loop: one task at a time, in `READY` order; a task that needs more than a few files becomes a parent, and its parts are added with `--parent`; `done --next <id>` takes the next task in the same call.

The commands that save a round trip:

| Moment | Command |
| --- | --- |
| Before editing a file | `jalon file <path>` |
| Before changing what others rest on | `jalon impact <id>` |
| Before redoing something | `jalon show <id>` |
| When a task stalls | `jalon log --since 2h` |
| When the brief is capped | `jalon list --ready`, `--blocked`, `--doubtful` |

Ready-to-paste hooks for Claude Code, Cursor and Codex are in [`DOCS.md`](DOCS.md#9-making-the-routine-stick-spec-103), with the exact `settings.json` and `hooks.json` files and the one-line script Cursor needs.

## Why the name Jalon

`jalon` is the French word for a marker stake: the pole planted in the ground to mark a boundary, a level or a step. By extension it is a milestone. The tool plants those markers in a project — tasks, decisions, processes, events — so that the next session, or another model, knows where the work stands. The name is not an acronym.

## Commands

```text
init info doctor export restore
start brief end ping
add task | set | take | release | done | cancel | reopen
add decision | decide | reject | supersede
link unlink archive unarchive
run reconcile kill adopt
show list impact log file
help [COMMAND...] completions bash|zsh|fish update [--check]
```

`jalon info` prints the store path, its size, the schema version, the project id, the linked Relate version and node counts; `jalon doctor` checks the store and prints one line per check. Text output is colored when the stream is a terminal; set `NO_COLOR` to keep it plain.

## Architecture

```mermaid
flowchart LR
  cli[jalon CLI] --> cmds[commands]
  cmds --> store[store: lock + schema + query + events]
  store --> relate[(relate library)]
  relate --> file[(.jalon/graph.rl single file)]
  cmds --> brief[brief]
  cmds --> process[process reconcile/run/kill]
```

Jalon is one Rust executable. Relate is embedded as a library; the store is
a single file; every command takes the lock, runs in one transaction, and
writes its events alongside the change.

## Reading state

The brief summarizes; the full detail is one command away:

```bash
jalon show d-xxxx           # a decision or task: body, reason, state, relations, events
jalon list --type decision   # all decisions (add --status decided|open|rejected, --limit N)
jalon impact t-xxxx          # what depends on this task or decision
jalon log --limit 20         # recent events, --target, --kind, --since to filter
jalon file src/foo.rs        # everything that touches a file
```

`jalon brief --full` raises the caps; `jalon list --all` includes archived items.

## Processes

`jalon run --task <id> -- <command>` runs a command, records it as a `Process` served by the session, and writes its output to `.jalon/logs/`. `--detach` leaves it running after the session ends. `jalon reconcile` compares the recorded pids with the operating system and marks a process `exited`, `killed` or `lost`; the brief lists `ORPHAN` processes (running, owned by an interrupted session) and `LOST` ones. `jalon kill <id>` ends one, `jalon adopt <id>` gives an orphan to the current session, and `jalon end --kill` ends the session's processes while `--detach` leaves them.

## Sharing a store

`jalon export PATH` writes a clean copy of the store. `jalon init --from PATH` creates a project from it and keeps its `project_id`; an older schema is migrated on open. `jalon restore` replaces the store with its backup and keeps the previous file as `.jalon/graph.rl.corrupt`.

## Status

- The released version is `0.3.1`, tagged [`v0.3.1`](https://github.com/ae7hel/jalon/tree/v0.3.1). The tag carries no binary: Jalon is installed from source, and there are no release assets.
- Jalon is **not 1.0.0**. The checks have not run on the four targets, and no second person has run a full session on another platform.
- `./demo/seed.sh` was replayed on Linux x86_64 and produces the committed demo counts (8 tasks, 4 decisions, 28 events). The committed file is not rebuilt on every run.
- Verified on **Arch Linux (x86_64)** only. macOS and aarch64 are untested, so the SPEC 11 criteria are claims for those platforms, not results.
- No CI workflow is configured: the GitHub account cannot start one, and the checks run locally with the commands below.
- Automated coverage of SPEC 11 is partial: 21 of the 23 criteria have a test; S2 and B1 have none; P1 covers one of its six rows; C4 repeats 40 SIGKILL iterations where the criterion asks for 200. Several error codes of SPEC 9.3 have no direct test either; `AGENTS.md` section 7.4 lists the gaps.

## Development

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --test cli --test json --test security --test install
```

The layout, the milestones, the hard rules and the git workflow are in `AGENTS.md`; the behaviour is specified in `SPEC.md`; the dependencies are listed in `DEPENDENCIES.md`.

Releases use Semantic Versioning: `CHANGELOG.md` records each version, `Cargo.toml` carries it, and an annotated `vMAJOR.MINOR.PATCH` tag marks it on `main`.

To keep an agent from forgetting the rules, a repository that runs CI can fail a check when `AGENTS.md` (or the file passed to `--agent-file`) no longer contains the `<!-- jalon:begin -->` and `<!-- jalon:end -->` markers; Jalon has no CI of its own, and `jalon doctor` reports the same check as `agent rules`.

## License

MIT, see `LICENSE`.
