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

## How it uses Relate

- Mode: single file
- Why this mode: the whole project state is one file, `.jalon/graph.rl`, so it can be committed, copied or shared with `jalon export`, and it survives a cut because writes go through Relate's fsync'd write-ahead log in `full` durability mode. A directory store would spread the state over many files; an in-memory store would lose it at exit. No server is needed: Relate is linked into the `jalon` executable as the Rust library `relate`, and the `relate` program is never started.
- What the graph models: seven node labels (`Task`, `Decision`, `Process`, `Session`, `File`, `Event`, `Meta`) and seven relationship types (`DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON`, `SUPERSEDES`, `SERVES`, `TOUCHES`, `CREATED`). The graph answers the questions a new session has: what is in progress, what is ready, what is blocked and by what, which decisions hold, which were rejected, which process is an orphan, and what happened, in the event log.

## Setup and run

Prerequisites: Linux or macOS, and Rust 1.99 or newer (the minimum of `relate` 1.6) with `cargo`; the only other requirement is a C library, which every system has.

```bash
cargo build --release
export PATH="$PWD/target/release:$PATH"

mkdir my-project && cd my-project
jalon init --agent-file AGENTS.md      # creates .jalon/graph.rl and installs the agent rules
jalon start --model sonnet --agent claude-code
jalon add task "Write the refresh tests" --priority 1
jalon take t-xxxx                       # the id printed by `add task`
jalon done t-xxxx --note "green"
jalon brief
```

Commands that write need an active session; `jalon start` creates one. `jalon end --kill` (or `--detach`) closes it and writes `.jalon/graph.rl.bak`.

The committed demo graph, built with the commands above by `demo/seed.sh`:

```bash
jalon --store demo/graph.rl brief
jalon --store demo/graph.rl list --all
```

## Where the data lives

The persistent store of a project is `.jalon/graph.rl`, created by `jalon init`. It is a standard Relate single-file store: the write-ahead log, the snapshot and the catalog in one file. Its siblings are `.jalon/graph.rl.bak` (written by `jalon end`), `.jalon/graph.rl.corrupt` (kept by `jalon restore`), `.jalon/lock` and `.jalon/logs/`.

The store committed in this repository is `demo/graph.rl`, used by the demo commands above. With `--store` or `JALON_STORE`, Jalon writes the lock, the backup and the logs next to that store instead.

## Commands

```text
init info doctor export restore
start brief end ping
add task | set | take | release | done | cancel | reopen
add decision | decide | reject | supersede
link unlink archive unarchive
run reconcile kill adopt
show list impact log file
```

Every command accepts `--help`. `jalon info` prints the store path, its size, the schema version, the project id, the linked Relate version and node counts; `jalon doctor` checks the store and prints one line per check.

## Development

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --test concurrency      # one integration test file
```

The layout, the milestones, the hard rules and the git workflow are in `AGENTS.md`; the behaviour is specified in `SPEC.md`; the dependencies are listed in `DEPENDENCIES.md`.

## License

MIT, see `LICENSE`.
