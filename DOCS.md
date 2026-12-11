# Jalon — Complete Documentation

This document is the full reference for Jalon. For the short pitch and
quick start, see `README.md`.

## 1. What Jalon is

Jalon is a command-line tool in which coding agents and developers record
the state of a software project (tasks, decisions, processes) so that a
new session resumes from a short brief. It is one Rust executable,
`jalon`, with the Relate graph database embedded as a library. The state
lives in one file, `.jalon/graph.rl`. It targets Linux and macOS; only
Arch Linux (x86_64) has been run so far (section 13).

No server, no network access at all, no `relate` program required.

## 2. Architecture

```mermaid
flowchart LR
  subgraph CLI[jalon executable]
    cli[cli.rs]
    cmds[commands/*]
    brief[brief.rs]
    process[process/*]
  end
  subgraph Store[store/]
    lock[lock.rs]
    schema[schema.rs]
    query[query.rs]
    events[events.rs]
  end
  relate[(relate library)]
  file[(.jalon/graph.rl single file)]
  cli --> cmds
  cmds --> store
  store --> relate
  relate --> file
  process --> cmds
  brief --> store
```

- `src/cli.rs` parses every command and option (SPEC 9).
- `src/commands/*` implements commands; one command = one transaction.
- `src/store/*` opens the single file store, takes the lock, creates the
  schema, runs parameterized Cypher, writes events.
- `src/model/*` holds Rust types and the rules (transitions, computed
  states, ranking, cycle checks).
- `src/brief.rs` builds and renders the resume sheet.
- `src/process/*` reconciles recorded processes with the OS.
- `src/output.rs` is the only place that prints.

Relate is linked into the executable as a library. `relate serve`, Bolt,
HTTP and MCP are never used, and neither `jalon update` nor `install.sh`
reaches the network: updates are installed from source.

## 3. Installation

### From source

There are no release assets yet. Build this clone and install it:

```sh
./install.sh              # cargo build --release, install, add the completion
./install.sh --no-build   # install target/release/jalon as it is
./install.sh --uninstall
```

Or by hand:

```sh
rustup toolchain install stable   # Rust 1.99 minimum
cargo build --release
cp target/release/jalon ~/.local/bin/
```

`install.sh` adds the completion block to the `bash` or `zsh` profile, and writes the `fish` completion file.

## 4. Store and files

| File | Purpose |
| --- | --- |
| `.jalon/graph.rl` | The single-file store (Relate). |
| `.jalon/lock` | Advisory lock, taken by every command. |
| `.jalon/logs/` | Process output captured by `jalon run`. |
| `.jalon/graph.rl.bak` | Backup written by `jalon end`. |

Environment variables:

| Variable | Default | Meaning |
| --- | --- | --- |
| `JALON_STORE` | (auto-discover) | Path to a store file. |
| `JALON_SESSION` | (none) | Current session id. |
| `JALON_STALE_MINUTES` | 15 | Stale session threshold. |
| `JALON_LOCK_TIMEOUT_MS` | 10000 | Lock timeout. |

Discovery (SPEC 3.5): `.jalon/` in the current directory or any parent.
`--store PATH` and `JALON_STORE` override it.

Exit codes: 0 success, 1 refused, 2 usage, 3 store problem, 4 store busy.

### Inspecting the store without Jalon

The store is a plain Relate single-file bundle (`.rl`), so the official CLI
reads it directly. The version of the CLI and of the embedded library agree
when both are 1.6.

```sh
relate --database demo/graph.rl --read-only \
  "MATCH (t:Task)-[:DEPENDS_ON]->(d) RETURN t.id, d.id"
relate --database demo/graph.rl --read-only \
  "MATCH (n:Event) RETURN count(n) AS events"
```

Jalon does not add a private header or a sidecar index: the labels,
relationship types and property names of SPEC 4 are the whole schema. A
write from the CLI is possible on a closed store, but Jalon's constraints
and events are then not maintained; inspect with `--read-only`.

## 5. Data model (SPEC 4)

Nodes: `Task`, `Decision`, `Process`, `Session`, `File`, `Event`, `Meta`.

### Stored and computed

Only the properties of SPEC 4.3 are stored. Everything a user reads as a
state word is either one of them or derived:

| Word | Stored? | Where it comes from |
| --- | --- | --- |
| `todo`, `in_progress`, `done`, `cancelled` | yes, `Task.status` | transitions of SPEC 5.3 |
| `open`, `decided`, `rejected` | yes, `Decision.status` | transitions of SPEC 5.3 |
| `running`, `exited`, `killed`, `lost` | yes, `Process.status` | the wrapper, or `reconcile` for `lost` |
| `active`, `ended` | yes, `Session.status` | `start` and `end` |
| `ready`, `blocked` | no | computed from `status`, `archived` and `DEPENDS_ON` |
| `superseded` | no | computed from an incoming `SUPERSEDES` on a `decided` decision |
| `doubtful` | no | computed by following `BASED_ON` to a rejected or superseded decision |
| `orphan` | no | computed from `running`, the live PID, `detached` and the owning session's `interrupted` state |
| `interrupted` | no | computed from `active` and `last_activity` against `JALON_STALE_MINUTES` |

A write from the `relate` CLI can therefore change `ready` or `doubtful`
without any event: those are Jalon's reading of the graph, not columns.
The stored values keep the history, and the events record how they moved.

Relationships: `DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON`, `SUPERSEDES`,
`SERVES`, `TOUCHES`, `CREATED`.

Ids: `t-` Task, `d-` Decision, `p-` Process, `s-` Session, followed by 4
base-36 characters.

Task states: `todo`, `in_progress`, `done`, `cancelled`.
Decision states: `open`, `decided`, `rejected`.
Process states: `running`, `exited`, `killed`, `lost`.
Session states: `active`, `ended`.

Times are integers: milliseconds since epoch, UTC.

## 6. Commands

### Store commands

| Command | Options | Purpose |
| --- | --- | --- |
| `init` | `--from PATH`, `--agent-file PATH` | Create the store; optionally seed from a file; install the agent block. |
| `info` | `--json` | Store location, project id, schema version, counts. |
| `doctor` | `--agent-file PATH`, `--json` | Health checks, including agent rules detection. |
| `export` | `PATH` | Copy the store to PATH. |
| `restore` | | Replace the store with `.jalon/graph.rl.bak`; the replaced file is kept as `.jalon/graph.rl.corrupt`. |

### Session commands

| Command | Options | Purpose |
| --- | --- | --- |
| `start` | `--model`, `--agent`, `--small`, `--full`, `--json` | Create a session and print the brief; `--model` and `--agent` default to `unknown`; `--small` is the default. |
| `brief` | `--small`, `--full`, `--session ID`, `--json` | Print the brief. |
| `end` | `--kill`, `--detach`, `--session ID` | End a session. |
| `ping` | `--session ID` | Update last activity. |

### Write commands

| Command | Options | Purpose |
| --- | --- | --- |
| `add task TITLE` | `--body`, `--priority 1\|2\|3`, `--depends-on IDS`, `--parent ID`, `--based-on IDS`, `--files PATHS` | Create a task. |
| `add decision TITLE` | `--status open\|decided\|rejected`, `--reason`, `--body`, `--based-on IDS`, `--supersedes ID`, `--files PATHS` | Create a decision; `--reason` is required with `decided` and `rejected`. |
| `set ID` | `--title`, `--body`, `--priority`, `--note`, `--files PATH...` | Edit a node, or add its files. |
| `take ID` | | Claim a task (becomes in_progress). |
| `release ID` | `--note` | Release a claimed task. |
| `done ID` | `--note`, `--next ID` | Mark a task done. |
| `cancel ID` | `--reason` | Cancel a task. |
| `reopen ID` | `--note` | Reopen a closed task. |
| `decide ID` | `--reason` | Decide an open decision. |
| `reject ID` | `--reason` | Reject an open decision. |
| `supersede OLD TITLE` | `--reason`, `--body`, `--no-inherit` | Replace a decided decision. |
| `link FROM RELATIONSHIP TO` | | Add a relationship. |
| `unlink FROM RELATIONSHIP TO` | | Remove a relationship. |
| `archive [IDS]` | `--closed`, `--before WHEN` | Archive nodes; IDS or `--closed` is required. |
| `unarchive IDS` | | Unarchive nodes. |

### Process commands

| Command | Options | Purpose |
| --- | --- | --- |
| `run` | `--task ID`, `--detach`, `-- CMD...` | Run a command, tracked. |
| `reconcile` | | Reconcile recorded processes with the OS. |
| `kill ID` | | End a recorded process. |
| `adopt ID` | | Adopt an orphan process. |

### Reading commands

| Command | Options | Purpose |
| --- | --- | --- |
| `show ID` | `--json` | Full node detail, relations, last 10 events. |
| `list` | `--type`, `--status`, `--ready`, `--blocked`, `--doubtful`, `--archived`, `--all`, `--session ID`, `--limit N`, `--json` | List nodes. |
| `impact ID` | `--json` | Dependents through chains (up to 50). |
| `log` | `--limit N`, `--since WHEN`, `--session ID`, `--target ID`, `--kind KIND`, `--json` | Event log, newest first. |
| `file PATH` | `--all`, `--json` | Tasks/decisions touching a file. |

### Other

| Command | Purpose |
| --- | --- |
| `help [COMMAND...]` | Help. |
| `completions SHELL` | Completion script (bash/zsh/fish). |
| `update` | Print how to update from source. |

## 7. The brief

`jalon start` and `jalon brief` print a resume sheet with sections:
SESSION, PROCESS, DOING, READY, BLOCKED, DECIDED, OPEN, REJECTED, FILES.
Caps: small (default) and full (`--full`). Truncated sections print a
`+N more ...` line pointing to the right `list` command. A task with a
cancelled dependency is marked `[dep cancelled <id>]`. A task or decision
that rests on a rejected or superseded decision is marked
`[doubtful: rests on <id>]`.

## 8. Agent contract (SPEC 10)

`jalon init --agent-file PATH` writes a fixed block (SPEC 10.2) at the
top of PATH, between `<!-- jalon:begin -->` and `<!-- jalon:end -->`
markers. A second run replaces the block in place without touching the
rest of the file. It carries the ten rules of SPEC 10.1 as a seven-step
core loop, a decisions paragraph and a habits paragraph.

## 9. Making the routine stick (SPEC 10.3)

The block of SPEC 10.2 is a request. An agent that never opens `AGENTS.md`,
or that does not know its own model or harness, skips it. Hooks turn the
request into a rule: the host runs `jalon start` when the session opens, so
the brief is already in the context before the first prompt.

The loop the agent must keep:

```text
start -> brief -> (plan: add, --parent, --depends-on) -> take -> work
      -> done --note -> brief -> ... -> end --detach
```

- One task at a time, in the order of the `READY` lines.
- A task that needs more than a few files becomes a parent task; its parts
  are created with `--parent`.
- `jalon done <id> --next <id>` takes the next task in the same
  transaction.

### Claude Code

`SessionStart` plain stdout is added to the context; `SessionEnd` is a side
effect only. Commit `.claude/settings.json`, or put the same block in
`~/.claude/settings.json` for every project:

```json
{
  "hooks": {
    "SessionStart": [
      {
        "matcher": "startup|resume",
        "hooks": [
          {
            "type": "command",
            "command": "sh -c 'jalon end --detach >/dev/null 2>&1; jalon start'"
          }
        ]
      },
      {
        "matcher": "compact",
        "hooks": [{ "type": "command", "command": "jalon brief" }]
      }
    ],
    "SessionEnd": [
      { "hooks": [{ "type": "command", "command": "jalon end --detach" }] }
    ]
  }
}
```

`jalon end --detach` first closes a session left active by a previous
window, so `jalon start` never leaves two active sessions behind. At
compaction, `jalon brief` refreshes the state without creating a session.

### Cursor

Project hooks live in `.cursor/hooks.json` and run from the project root.
`sessionStart` receives JSON on stdin and answers JSON on stdout: the brief
goes in `additional_context`.

```json
{
  "version": 1,
  "hooks": {
    "sessionStart": [{ "command": ".cursor/hooks/jalon-start.sh" }],
    "sessionEnd": [{ "command": "jalon end --detach" }]
  }
}
```

`.cursor/hooks/jalon-start.sh`, made executable with `chmod +x` (needs
`jq`):

```sh
#!/bin/sh
# Runs jalon start and returns its brief as Cursor session context.
out=$(sh -c 'jalon end --detach >/dev/null 2>&1; jalon start' 2>&1) || true
jq -n --arg c "${out:-jalon start failed}" '{additional_context: $c}'
```

### Codex

Codex reads `.codex/hooks.json` in a trusted project, or
`$CODEX_HOME/hooks.json` (by default `~/.codex/hooks.json`).
`SessionStart` plain stdout is added as developer context; `SessionEnd`
runs synchronously and is limited to three seconds.

```json
{
  "hooks": {
    "SessionStart": [
      {
        "matcher": "startup|resume",
        "hooks": [
          {
            "type": "command",
            "command": "sh -c 'jalon end --detach >/dev/null 2>&1; jalon start'"
          }
        ]
      }
    ],
    "SessionEnd": [
      {
        "hooks": [
          { "type": "command", "command": "jalon end --detach", "timeout": 3 }
        ]
      }
    ]
  }
}
```

Codex asks you to review and trust a hook before it runs: open `/hooks` in
the CLI. A changed command is a new hook and needs a new review.

### If the host has no hooks

`jalon start` without an option always works, and a command that writes
without a session fails with `no_session` and the line
`fix: run `jalon start` first; it needs no option`. The error itself sends
the agent back to the brief.

### The commands that save a round trip

| Moment | Command |
| --- | --- |
| Before editing a file | `jalon file <path>` |
| Before changing what others rest on | `jalon impact <id>` |
| Before redoing something | `jalon show <id>` |
| When a task stalls | `jalon log --since 2h` |
| When the brief is capped | `jalon list --ready`, `--blocked`, `--doubtful` |

## 10. Sharing and migration (SPEC 3.8, 3.9)

`jalon export PATH` moves the store to another machine and
`jalon restore` (no argument) brings back `.jalon/graph.rl.bak`. Schema version is checked on open; migration scaffold lives in
`src/store/mod.rs`. `project_id` is stored in the `Meta` node.

## 11. Processes (SPEC 7)

`jalon run --task ID -- CMD` wraps a command and records it. `--detach`
leaves it running. `jalon reconcile` updates states from the OS.
`jalon kill ID` ends a recorded process. `jalon adopt ID` takes over an
orphan. `jalon end --kill` / `--detach` handles session-owned processes.

## 12. Reading state after a section ends

The brief summarizes; full detail is one command away:

```sh
jalon show d-xxxx            # body, reason, state, relations, events
jalon list --type decision   # all decisions (--status, --limit)
jalon impact t-xxxx          # dependents through chains
jalon log --limit 20         # recent events (--target, --kind, --since)
jalon file src/foo.rs        # everything touching a file
```

`jalon brief --full` raises the caps; `jalon list --all` includes
archived items.

## 13. Development

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Branches: `main` (released), `dev` (integration), `feat/*`, `fix/*`,
`test/*`, `docs/*`, `chore/*`. See `AGENTS.md` for the full workflow.

Status: verified on Arch Linux (x86_64) only; macOS and aarch64 are
untested. No CI workflow is configured, so the three commands above run
locally. Every criterion of SPEC 11 and every error code of SPEC 9.3 has a
test. B1 measures its 500 ms on an optimized binary, so run it with
`cargo test --release --test brief b1`: a debug build runs Relate
unoptimized and gets a 2000 ms budget instead.

## 14. License

MIT.
