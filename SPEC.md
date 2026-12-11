# Jalon — Specification

## 1. Purpose

Jalon is a command-line tool in which coding agents and developers record the state of a software project (tasks, decisions and background processes), so that any later work session, on any model, resumes from a short brief instead of a replayed conversation.

### 1.1 Problem

Three failures of agentic work compound each other.

- **Connection and power cuts** end a session at any moment.
- **Model switching.** Moving to a smaller model to save tokens means a new session with no context; keeping the old session means paying for a large input on every turn.
- **Orphan processes.** An interrupted session leaves background processes running, consuming CPU and RAM that nobody tracks.

### 1.2 Core idea

Session context is volatile; project state is not. The state lives in a durable graph that the agents write themselves. A session becomes disposable, and resuming is a query on the graph, not a replay of a transcript.

### 1.3 What Jalon does

- Records tasks, decisions and processes with typed relationships.
- Produces a brief small enough for a small model to read cheaply.
- Detects interrupted sessions and lost or orphan processes when a session starts.
- Lets several agents use the same store, one command at a time, without overwriting each other.
- Keeps a readable trace of every change (the event log).
- Keeps everything in one file that can be moved, committed and shared.

### 1.4 What Jalon does not do

- No web interface: Jalon is a terminal tool.
- No sprints, estimates or assignees: humans and agents have the same rights.
- No contradiction detection: coherence comes from showing the agent the active, rejected and superseded decisions.
- No server, daemon, accounts or cloud sync. The store and every command work offline; the only network access is `jalon update` and `install.sh`, which download a release.
- No merging of two stores.
- No deletion of data.
- No native Windows support: Jalon runs on Windows through WSL.

### 1.5 Vocabulary

| Term | Meaning |
| --- | --- |
| Store | The single file that holds the graph |
| Project root | The directory that contains `.jalon/` |
| Node | A record in the graph: Task, Decision, Process, Session, File, Event or Meta |
| Relationship | A typed link between two nodes |
| Session | One run of one agent or one human work period, from `start` to `end` |
| Brief | The short resume sheet printed by `start` and `brief` |
| Event | One line of the trace, written automatically at every change |

## 2. Principles

Every other section follows these seven principles.

1. **Store facts, compute the rest.** Anything derivable from the graph (blocked, ready, superseded, orphan) is never written. Stored derived values drift out of sync.
2. **Never delete, only archive.** A trace that can disappear is not a trace, and a mistaken agent must not be able to erase the history. Jalon has no command that deletes data.
3. **Minimize what the agent writes.** Every write costs tokens, and a model asked to remember ten things forgets half of them. The tool does the bookkeeping: timestamps, authorship, File nodes, events, activity refresh.
4. **The brief is the product.** The graph exists to produce a short, correct resume sheet. A feature that does not serve the brief, the reconciliation or the trace does not belong in Jalon.
5. **Few types, few relationships.** A small vocabulary is easier for a small model to use correctly. Adding a type or a relationship requires a change to this specification.
6. **One executable, no moving parts.** The database is embedded in the executable. There is no server, no daemon, no background process of Jalon's own and no configuration file.
7. **Every change leaves an event.** The event log is written by the tool in the same transaction as the change, so the trace never disagrees with the graph.

## 3. Architecture and storage

### 3.1 Embedded database

Jalon embeds the Relate graph database as a library, the Rust crate `relate`, linked into the `jalon` executable. Relate runs inside the Jalon process. Jalon:

- never starts, calls or depends on the `relate` command-line program, which does not have to be installed;
- never uses `relate serve`, Bolt, HTTP or MCP, and opens no network connection;
- reads and writes the store only through the Relate library interface, in Cypher, with every value passed as a bound parameter.

The store is the standard Relate single-file format. A Relate build of the same version (1.6) opens it read-only, without `jalon`, while no `jalon` command is running; `jalon` itself only opens it through the library, and writes no other file for the graph.

### 3.2 Executable and platform

Jalon is one executable named `jalon`. It runs on Linux and macOS, each on x86_64 and aarch64, and needs nothing beyond the standard libraries of the operating system. On Windows it runs under WSL. It has no runtime dependency on any other program.

### 3.3 Store file

The store is a single file, `.jalon/graph.rl`: the Relate single-file format, which holds the write-ahead log, the snapshot and the catalog in one file. Jalon never uses a directory store.

### 3.4 Project layout

| Path (relative to the project root) | Content |
| --- | --- |
| `.jalon/graph.rl` | The store |
| `.jalon/graph.rl.bak` | Copy of the store made at `jalon end` (section 3.7) |
| `.jalon/graph.rl.corrupt` | The previous store, kept by `jalon restore` |
| `.jalon/graph.rl.premigrate` | The store as it was before a schema migration (section 3.9) |
| `.jalon/lock` | Lock file (section 3.6) |
| `.jalon/logs/` | Process logs, one file per process (section 7) |

When `--store` or `JALON_STORE` names a store that is not under a `.jalon/` directory (section 3.5), that store's sidecar files sit next to it: `<store>.lock` (section 3.6), `<store>.bak` and `<store>.corrupt` (section 3.7), `<store>.premigrate` (section 3.9), and process logs in `logs/` next to it (section 7). The project root is then the current directory.

`jalon init` appends two lines to `.gitignore` when that file exists: `.jalon/*` and `!.jalon/graph.rl`. It appends them once: when they are already present it adds nothing. The store is therefore the only file under `.jalon/` that version control sees.

### 3.5 Project root and store discovery

The project root is the directory that contains `.jalon/`. Every command finds it by walking up from the current directory, the way Git finds `.git`. When `--store` or `JALON_STORE` names a store explicitly, the project root is the current directory. Paths stored in the graph are relative to the project root.

### 3.6 Concurrency

One process writes a Relate store at a time. Jalon serializes every command with an exclusive lock on `.jalon/lock`, or on `<store>.lock` when the store is named explicitly (section 3.4):

1. A command takes the lock, opens the store, does its work in one transaction, closes the store and releases the lock.
2. A command that finds the lock held retries every 50 milliseconds until `JALON_LOCK_TIMEOUT_MS` (default 10000) has elapsed, then fails with exit code 4.
3. A long-running process started with `jalon run` never holds the lock while it runs (section 7.1).
4. Reads take the same lock as writes. Commands are short, so waits are brief.

All changes made by one command commit together or not at all.

### 3.7 Durability and backup

- The write-ahead log uses Relate's `full` durability mode: a write is acknowledged only after it has been flushed to disk. Jalon never selects a weaker mode.
- `jalon end` copies the closed store to `.jalon/graph.rl.bak`, replacing the previous copy.
- `jalon restore` replaces the store with `.jalon/graph.rl.bak`, keeping the replaced store as `.jalon/graph.rl.corrupt`.

### 3.8 Sharing and portability

The store is one self-contained file. It can be committed, copied or sent as it is.

- `jalon export <file>` writes a clean copy for another machine. In the copy, every `running` process is `lost` and every `active` session is `ended`, because none of them exists elsewhere. Each of those changes writes its `status` event in the copy, with session `system`, so the copy is as traceable as the store it came from (section 4.6).
- `jalon init --from <file>` creates a project store from an exported file. The store keeps its `project_id` and its history.
- Every store carries a `project_id` created at `init`, so two files can be recognized as copies of the same project.
- Two copies evolve independently. Jalon does not merge stores.

### 3.9 Schema versioning

The store records `schema_version` in its Meta node. This specification defines version 1.

- A store with an older version is migrated in place by the migrations built into the executable, after the store has been copied to `.jalon/graph.rl.premigrate`.
- A store with a newer version is refused with exit code 3 and a message asking for a newer `jalon`.
- The version never changes silently: a migration prints what it did.

### 3.10 Environment variables

| Variable | Meaning | Default |
| --- | --- | --- |
| `JALON_STORE` | Path of the store; same as `--store` | Discovered from the current directory |
| `JALON_SESSION` | Id of the session a command belongs to; same as `--session` | None |
| `JALON_STALE_MINUTES` | Minutes without activity after which an `active` session is `interrupted` | 15 |
| `JALON_LOCK_TIMEOUT_MS` | Milliseconds a command waits for the lock | 10000 |

No other variable and no configuration file exist.

### 3.11 Time

All stored times are integers: milliseconds since the Unix epoch, UTC. Text output shows a relative age (`12m ago`) and, where a clock time is needed, UTC as `14:32Z`. JSON output carries the integers.

## 4. Data model

### 4.1 Node types

| Type | Purpose |
| --- | --- |
| Task | A unit of work |
| Decision | A design choice, an open question, or a rejected approach |
| Process | A background process started with `jalon run` |
| Session | One run of one agent or one human work period |
| File | A file of the project that a Task or Decision concerns |
| Event | One line of the trace, written by the tool |
| Meta | A single internal node holding store-level facts; never displayed |

There is no Note type. Findings go in the `body` of a Task or Decision.

### 4.2 Ids

Task, Decision, Process and Session nodes have an `id`: a prefix followed by 4 random base-36 characters (digits and lowercase letters). Prefixes: `t-` Task, `d-` Decision, `p-` Process, `s-` Session. Example: `t-4f2a`. Ids are short because UUIDs cost tokens and agents mistype them. On a collision the tool draws again, up to 5 times, then uses 5 characters. File nodes are identified by `path`; Event nodes by `seq`.

### 4.3 Properties

| Type | Property | Kind | Rule |
| --- | --- | --- | --- |
| Task | `id` | string | Section 4.2 |
| Task | `title` | string | One line, 1 to 120 characters |
| Task | `body` | string | Free text, empty by default; never shown in the brief |
| Task | `status` | string | `todo`, `in_progress`, `done`, `cancelled` |
| Task | `priority` | integer | 1 (high), 2 (normal, default), 3 (low) |
| Task | `progress_note` | string | One line, up to 200 characters, overwritten on each update: where work stopped |
| Task | `claimed_by` | string | Id of the Session that took the task; empty unless `in_progress` |
| Task | `archived` | boolean | Default false |
| Task | `created_at`, `updated_at` | integer | Section 3.11 |
| Decision | `id`, `title`, `body`, `archived`, `created_at`, `updated_at` | | As for Task |
| Decision | `status` | string | `open`, `decided`, `rejected` |
| Decision | `reason` | string | One line, up to 300 characters; required for `rejected` and for `decided` |
| Process | `id`, `archived`, `updated_at` | | As for Task |
| Process | `command` | string | The command line as launched |
| Process | `cwd` | string | Working directory, relative to the project root |
| Process | `status` | string | `running`, `exited`, `killed`, `lost` |
| Process | `pid` | integer | Operating-system process id |
| Process | `proc_start` | integer | Start time of the process in seconds since the epoch, as reported by the operating system |
| Process | `boot_time` | integer | Start time of the machine in seconds since the epoch, read when the process started |
| Process | `started_at`, `ended_at` | integer | `ended_at` is empty while `running` |
| Process | `exit_code` | integer | Set when the process exits on its own; empty otherwise |
| Process | `log_path` | string | `.jalon/logs/<id>.log`, relative to the project root; `logs/<id>.log` for a store named explicitly (section 3.4) |
| Process | `detached` | boolean | True when the owning session ended and left the process running on purpose |
| Session | `id` | string | Section 4.2 |
| Session | `model`, `agent` | string | Free text given to `start`; both default to `unknown` |
| Session | `status` | string | `active`, `ended` |
| Session | `started_at`, `ended_at`, `last_activity` | integer | `last_activity` is refreshed by every command that writes |
| File | `path` | string | Section 4.4 |
| Event | `seq` | integer | Strictly increasing, unique |
| Event | `at` | integer | Section 3.11 |
| Event | `kind` | string | Section 4.6 |
| Event | `target` | string | Id or path of the node the event concerns |
| Event | `session` | string | Id of the session that made the change, or `system` |
| Event | `detail` | string | One line, content depends on `kind` |
| Meta | `schema_version` | integer | 1 |
| Meta | `project_id` | string | `j-` plus 12 random base-36 characters, created at `init` |
| Meta | `created_at` | integer | Time of `init` |
| Meta | `next_seq` | integer | Next value of Event `seq` |

### 4.4 File nodes

A File node records that a Task or Decision concerns a file. The tool creates File nodes from the `--files` option; they are never created by hand. A path is stored relative to the project root, with forward slashes and no `.` or `..` segment. A path outside the project root is refused. The file does not have to exist: a planned or deleted file can be recorded.

### 4.5 Relationships

Seven relationship types exist. They carry no properties. Whatever is a condition of one node is a state (section 5); whatever is an event is written to the event log.

| Relationship | From → to | Meaning | Rules |
| --- | --- | --- | --- |
| `DEPENDS_ON` | Task → Task | The source cannot be done until the target is closed | No cycle |
| `SUBTASK_OF` | Task → Task | The source is a part of the target | At most one parent per task; no cycle; a parent cannot be done or cancelled while a child is open |
| `BASED_ON` | Task or Decision → Decision | The source rests on the target decision | No cycle |
| `SUPERSEDES` | Decision → Decision | The source replaces the target | The target is `decided`; no cycle; a decision is superseded at most once |
| `SERVES` | Process → Task | The process runs for the task | Created by `run --task`; at most one per process |
| `TOUCHES` | Task or Decision → File | The source concerns the file | Created from `--files` |
| `CREATED` | Session → Task, Decision or Process | The session created the node | Written by `add` and `run`, and by `adopt` for an existing process |

A cycle on any relationship is refused with the cycle named. Adding a relationship that already exists succeeds and changes nothing.

### 4.6 Event log

Every command that changes the graph writes its events in the same transaction. Events are never changed. Events of archived nodes stay in the log.

| `kind` | Written when | `detail` |
| --- | --- | --- |
| `created` | A Task, Decision, Process or Session is created | The title, the command, or the model |
| `status` | A status changes | `from -> to` |
| `edited` | Title, body, priority or progress note changes | The names of the changed properties |
| `linked` | A relationship is added | `RELATIONSHIP target` |
| `unlinked` | A relationship is removed | `RELATIONSHIP target` |
| `archived` | A node is archived | Empty |
| `unarchived` | A node is restored to view | Empty |
| `adopted` | An orphan process is adopted | The adopting session id |
| `migrated` | A schema migration runs | `from -> to` |

The `session` of an event written by reconciliation, by a migration, by `export` or by the `run` supervisor recording the start or the end of its process is `system`. The `pid` and `detached` properties have no state transition, so their change is an `edited` event naming them.

### 4.7 Graph mapping

The mapping to Relate is fixed, so that a store written by one build is read by every build of the same schema version.

| Item | Rule |
| --- | --- |
| Node labels | `Task`, `Decision`, `Process`, `Session`, `File`, `Event`, `Meta` |
| Property names | Exactly those of section 4.3 |
| Relationship types | Exactly those of section 4.5, in upper case |
| Uniqueness constraints | `id` on Task, Decision, Process and Session; `path` on File; `seq` on Event |
| Indexes | `status` on Task, Decision and Process; `target` and `session` on Event |
| Meta | Exactly one node, created by `init` |
| Initialization | `jalon init` creates the constraints, the indexes and the Meta node; running it again changes nothing |

## 5. States and rules

A state is either stored (written by a command) or computed (derived when read). Computed states are never written.

### 5.1 Stored states

| Type | States |
| --- | --- |
| Task | `todo`, `in_progress`, `done`, `cancelled` |
| Decision | `open`, `decided`, `rejected` |
| Process | `running`, `exited`, `killed`, `lost` |
| Session | `active`, `ended` |

A Task is **open** when it is `todo` or `in_progress`, and **closed** when it is `done` or `cancelled`. `archived` is a separate boolean on Task, Decision and Process: a closed item can stay visible for a while before it is archived.

### 5.2 Computed states

| State | Applies to | Definition |
| --- | --- | --- |
| `blocked` | Task | The task is open (`todo` or `in_progress`) and has a `DEPENDS_ON` target that is not closed |
| `ready` | Task | The task is `todo`, not archived, and not `blocked` |
| `superseded` | Decision | The decision is the target of `SUPERSEDES` from a `decided` decision |
| `doubtful` | Task, Decision | The node is open (Task) or `open` or `decided` and not superseded (Decision), and some decision reached by following `BASED_ON` any number of times is `rejected` or `superseded` |
| `orphan` | Process | The process is `running`, its operating-system process is alive, its owning session is `interrupted`, and `detached` is false |
| `interrupted` | Session | The session is `active` and its `last_activity` is older than `JALON_STALE_MINUTES` |

A `DEPENDS_ON` target that is `cancelled` does not block. The brief marks the dependent task with `dep cancelled <id>` so that the agent reviews it.

### 5.3 Transitions

Every transition is made by exactly one command. A command that is not valid for the current state is refused (exit code 1) and changes nothing.

| Type | From → to | Command | Condition |
| --- | --- | --- | --- |
| Task | `todo` → `in_progress` | `take` | The task is `ready` |
| Task | `in_progress` → `todo` | `release` | None |
| Task | `todo` or `in_progress` → `done` | `done` | The task is not `blocked` and has no open child |
| Task | `todo` or `in_progress` → `cancelled` | `cancel` | The task has no open child |
| Task | `done` or `cancelled` → `todo` | `reopen` | None; also clears `archived` |
| Decision | `open` → `decided` | `decide` | A reason is given |
| Decision | `open` → `rejected` | `reject` | A reason is given |
| Process | `running` → `exited` | The `run` wrapper | The command ended on its own |
| Process | `running` → `killed` | `kill`, `end --kill`, the signal forwarded by a foreground `run` | None |
| Process | `running` → `lost` | `reconcile`, `start` | Section 7.2 |
| Session | `active` → `ended` | `end` | Section 7.4 |

`add decision --status` creates a decision directly in any of its three states. A `decided` or `rejected` decision has no further transition: it is replaced with `supersede` (section 5.4).

### 5.4 Decision immutability

Once a decision is `decided` or `rejected`, its title, body and reason never change. To change course, `supersede` creates a new `decided` decision that replaces the old one. The history stays readable and the brief never shows two contradictory decisions in force. An `open` decision can still be edited with `set`.

A rejected decision is a decision like any other, with its mandatory reason. The brief lists recent rejected decisions so that an agent does not retry an approach that already failed.

### 5.5 Archiving

Archiving hides an item from the brief and from default listings. The item, its relationships and its events stay in the graph, and a closed dependency that is archived still counts as closed.

| Type | Can be archived when |
| --- | --- |
| Task | `done` or `cancelled` |
| Decision | `rejected` or `superseded` |
| Process | `exited`, `killed` or `lost` |

A decision in force (`decided` and not superseded) cannot be archived, so it cannot disappear from the brief. Archiving any other item is refused with an explanation.

### 5.6 Priority and ranking

Priority has three levels because agents rank poorly on a fine scale: 1 is high, 2 is normal, 3 is low.

In the brief and in lists, items are ordered as follows.

| List | Order |
| --- | --- |
| Tasks in progress | Priority, then creation time, oldest first |
| Ready tasks | Priority; then unblock count, highest first; then creation time, oldest first |
| Blocked tasks | Priority, then creation time, oldest first |
| Decisions in force | Creation time, oldest first |
| Open decisions | Creation time, newest first |
| Rejected decisions | Last update, newest first |

The **unblock count** of a task is the number of distinct open tasks that depend on it through `DEPENDS_ON`, directly or through other tasks, following chains up to 50 links long. It ranks first the work that frees the most other work.

## 6. Sessions

### 6.1 Lifecycle

- `jalon start` creates a Session with status `active`, runs reconciliation (section 7.2) and prints the brief.
- Every command that writes refreshes `last_activity` of its session. `jalon ping` refreshes it and changes nothing else.
- `jalon end` sets the session to `ended` (section 7.4).
- A session that is `active` and whose `last_activity` is older than `JALON_STALE_MINUTES` is `interrupted`. This is how a power cut is detected after the fact. The state is computed: an interrupted session stays `active` in the store.
- Several sessions can be `active` at the same time, for example a large and a small model working in parallel.

### 6.2 Which session a command belongs to

A command that writes needs a session. The tool resolves it in this order:

1. The `--session` option.
2. The `JALON_SESSION` environment variable.
3. The only session that is `active` and not `interrupted`.

When no session resolves, the command fails with the instruction to run `jalon start`. When several sessions are `active` and none is named, the command fails and lists them with their ids and models.

A session named by `--session` or `JALON_SESSION` is accepted whatever its state, including `ended` and `interrupted`: the tool then applies the rule of the command to that session. An `interrupted` session is still `active` in the store, so a command that writes with it resumes it, its `last_activity` being refreshed; `jalon end` closes it.

These commands need no session: `init`, `start`, `brief`, `list`, `show`, `impact`, `log`, `file`, `info`, `doctor`, `export`, `restore`, `reconcile`. Every other command needs one.

### 6.3 Previous session

The brief reports the session that started most recently before the current one: whether it ended cleanly or was interrupted, which model and agent it used, and when it was last active.

## 7. Processes

A Process node is only trustworthy if the operating system, not the agent's memory, is the source of truth. Two mechanisms provide that: the `jalon run` wrapper creates the node, and reconciliation checks it against the system. Process information (existence, start time, memory and CPU time) comes from the operating system.

### 7.1 The `run` wrapper

Agents start every long-running command with `jalon run`, never directly. The wrapper:

1. Creates the Process node in one short transaction (command, working directory, `SERVES` link when `--task` is given, `CREATED` link from the session) with status `running`.
2. Starts the command in its own session and process group, so that `kill` can end the whole tree.
3. Sends stdout and stderr to `.jalon/logs/<process id>.log`, or to `logs/<process id>.log` next to an explicitly named store (section 3.4).
4. Records `pid`, `proc_start` and `boot_time`.
5. Waits for the command. When it exits, the wrapper reopens the store for one short transaction, records `exit_code` and `ended_at`, and sets the status to `exited` (or `killed` when `jalon kill`, `end --kill` or a forwarded signal ended it). `exit_code` stays empty when the command did not exit on its own.
6. In the foreground, handles SIGINT and SIGTERM by forwarding them to the process group and continuing to wait, so that the interrupt the user sends reaches the command and its exit is still recorded. A detached supervisor is not reached by the terminal's signals.

The wrapper never keeps the store open or the lock held while the command runs (section 3.6), so a long-running process never blocks other `jalon` commands.

Without `--detach`, `jalon run` stays in the foreground until the command exits and returns the command's exit code. With `--detach`, it starts a detached supervisor, which is the same executable running in its own session and performing step 5, prints the process id and returns at once.

The wrapper can die in a power cut. That is expected: reconciliation covers it.

### 7.2 Reconciliation

Reconciliation runs at `jalon start` and on demand with `jalon reconcile`. For each Process with status `running`, the first matching row applies.

| # | Condition | Result |
| --- | --- | --- |
| 1 | The stored `boot_time` differs from the current boot time by more than 60 seconds (the machine restarted) | Status becomes `lost` |
| 2 | No process with that PID exists | Status becomes `lost`: it ended without an exit record, the signature of a cut |
| 3 | The PID exists but its start time differs from `proc_start` by 3 seconds or more | Status becomes `lost`: the PID was reused by another program |
| 4 | Alive and matching; the owning session is `active` | Unchanged |
| 5 | Alive and matching; `detached` is true | Unchanged |
| 6 | Alive and matching; the owning session is `interrupted`; `detached` is false | Unchanged in the store; the process is an `orphan` |

The owning session is the session with the latest `CREATED` link to the process. A status change made by reconciliation writes a `status` event whose session is `system`.

For each orphan the brief shows the resident memory in megabytes and the cumulative CPU time in seconds, as reported by the operating system. A single sample gives no CPU percentage, so none is shown. A value that cannot be read is left out.

### 7.3 Handling orphans

The brief offers two actions for each orphan.

- `jalon kill <id>` sends SIGTERM to the process group, waits 5 seconds, then sends SIGKILL if the group is still alive. The status becomes `killed`.
- `jalon adopt <id>` adds a `CREATED` link from the current session, so a live session owns the process and it is no longer an orphan.

Nothing is killed automatically.

### 7.4 Ending a session

`jalon end` lists the session's running processes and requires a choice when there are any: `--kill` ends them as in section 7.3, `--detach` sets `detached` to true and leaves them running. With neither option it is refused with `invalid_value`, exit code 1, and the session stays `active`. If a process cannot be ended, `end` fails, names it, and the session stays `active`. This is what separates a deliberate background process from an orphan.

Once the session is `ended`, the tool copies the closed store to `.jalon/graph.rl.bak` (section 3.7).

### 7.5 No monitoring

Processes are not polled and Jalon runs no daemon. The graph records facts when commands run, and the system is inspected only at reconciliation. Jalon therefore never uses background CPU or RAM, which is the problem it exists to solve.

## 8. The brief

The brief is the resume sheet. `jalon start` and `jalon brief` print it. It contains only what a session needs to continue, and its size is bounded by caps, not by the size of the store.

### 8.1 Sections and caps

Sections appear in this order. A section with no item is not printed, except `SESSION`, which is always printed. Archived items never appear.

| Label | Content | Cap with `--small` | Cap with `--full` |
| --- | --- | --- | --- |
| `SESSION` | The previous session (section 6.3) | 1 | 1 |
| `PROCESS` | Orphan processes first, then processes that became `lost` in the last 24 hours, then `running` processes; each group by `updated_at`, newest first | 5 | 15 |
| `DOING` | Tasks `in_progress`, with their progress note | 3 | 10 |
| `READY` | Tasks that are `ready`, with their unblock count | 5 | 15 |
| `BLOCKED` | Tasks that are `blocked`, with what they wait for | 3 | 10 |
| `DECIDED` | Decisions in force, with their reason | 8 | 25 |
| `OPEN` | Decisions that are `open` | 3 | 10 |
| `REJECTED` | Rejected decisions, with their reason | 3 | 10 |
| `FILES` | Files touched by the tasks in `DOING`, sorted by path | 5 | 15 |

`--small` is the default. It is meant for small models and cheap sessions. `--full` is meant for large models. Items are ordered as in section 5.6. When a section has more items than its cap, the brief prints one line after it: `+N more <LABEL>: <command>`, where the command lists the whole section. For `FILES` the count is added at the end of the line: `+N more`. The caps add up to 36 item lines with `--small` and 111 with `--full`; the seven sections other than `SESSION` and `FILES` can each add one `+N more` line (`SESSION` has a single item, `FILES` adds its count to its own line), so a brief has at most 43 lines with `--small` and 118 with `--full`. A task that is both `in_progress` and `blocked` appears in `DOING` and in `BLOCKED`.

### 8.2 Text format

Each line is a label padded to 8 characters, two spaces, then the content. Reference output:

```text
SESSION   previous s-91ab INTERRUPTED opus/claude-code, last active 14:30Z (12m ago)
PROCESS   p-22c1 ORPHAN pid 4821 "npm test --watch" 310 MB 42 s CPU -> jalon kill p-22c1 | jalon adopt p-22c1
PROCESS   p-7d0e LOST pid 4790 "vite dev" no exit record
PROCESS   p-31aa running pid 5120 "cargo watch" session s-4c10
DOING     t-4f2a P1 Add JWT refresh | note: token store done, wiring middleware
READY     t-81be P1 Write refresh tests (unblocks 3)
READY     t-0f13 P2 Rotate the signing key (unblocks 2)
READY     t-77c2 P2 Add the logout route (unblocks 1)
READY     t-0c9d P2 Update README
READY     t-2a90 P3 Rename the auth package
+2 more READY: jalon list --ready
BLOCKED   t-5e77 P2 Deploy to staging | waits for t-4f2a
DECIDED   d-91c0 Use SQLite, not Postgres | reason: one writer is enough
OPEN      d-3a18 Cookie or header for the token?
REJECTED  d-6b02 In-memory sessions | reason: lost on restart
FILES     src/auth/refresh.ts, src/middleware.ts
```

Rules of the format:

- A previous session has the state `ended`, `INTERRUPTED` or `active`. With no previous session the line is `SESSION   previous none`.
- A task or decision that is `doubtful` ends with `[doubtful: rests on <id>]`, naming one rejected or superseded decision it rests on. That decision can be one the brief does not list, when it is superseded; `jalon show <id>` reads it. When several decisions qualify, a rejected one is named first.
- A task with a cancelled dependency ends with `[dep cancelled <id>]`.
- Resource figures of an orphan are left out when they cannot be read.
- `jalon start` prints, before the brief, one line: `START    <session id> model <model> agent <agent>`.

### 8.3 JSON format

`--json` prints one object. Field names are the property names of section 4.3.

| Field | Content |
| --- | --- |
| `session` | `id`, `model`, `agent` of the new session; present only for `start` |
| `previous_session` | `id`, `status` (`ended`, `interrupted`, `active`), `model`, `agent`, `last_activity`; `null` when there is none |
| `processes` | List of `id`, `state` (`orphan`, `lost`, `running`), `pid`, `command`, `rss_mb`, `cpu_seconds`, `session` |
| `doing` | List of `id`, `priority`, `title`, `progress_note`, `doubtful` |
| `ready` | List of `id`, `priority`, `title`, `unblocks`, `doubtful` |
| `blocked` | List of `id`, `priority`, `title`, `waits_for` (list of ids) |
| `decided`, `open`, `rejected` | Lists of `id`, `title`, `reason`, `doubtful` |
| `files` | List of paths |
| `more` | Object giving, for each capped section, the number of items not shown |

## 9. Command reference

The interface is the `jalon` command line: `jalon <command> [arguments] [options]`. This section lists every command and every option.

### 9.1 Conventions

| Item | Rule |
| --- | --- |
| Options for every command | `--store PATH` (section 3.5), `--json`, `--help`, `--version` |
| Options of one command | Exactly the options of its row in sections 9.4 to 9.11. `--json` belongs to the first row of this table and is accepted before or after the command name |
| Session option | Every command that needs a session (section 6.2) accepts `--session ID`; `list` and `log` also accept it, as a filter |
| Ids | Comma-separated lists of ids have no spaces: `t-4f2a,t-81be` |
| Free text | Titles, bodies, reasons and notes are single arguments, quoted by the shell, and contain no control character; a value that carries one is refused with `invalid_value` |
| Paths | `--files` takes comma-separated paths, normalized as in section 4.4 |
| Output | Compact plain text, no progress output. Human-readable text is colored only when the stream is a terminal, `NO_COLOR` is not set and `--json` is not used; the palette and its rules are section 9.12, and the color changes no word, no line and no cap. With `--json`, one JSON object, or one array for lists, whose field names are the property names of section 4.3 |
| Confirmation | A command that changes the graph prints one line, `ok: <verb> <ids>`, for example `ok: added t-4f2a`. With `--json` it prints `{"ok":true,"action":"<verb>","ids":"<ids>"}` instead |
| `WHEN` values | A duration (`30m`, `2h`, `7d`), a UTC date (`2025-01-31`) or a UTC timestamp (`2025-01-31T14:30:00Z`) |
| Help | `jalon --help`, `jalon help [COMMAND...]` and `jalon <command> --help` print the synopsis and every option of the command |

### 9.2 Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Refused: a rule of this specification forbids the command, or an option value is invalid. Nothing changed. |
| 2 | Usage error: unknown command or option, or a missing argument |
| 3 | Store problem: no store, unreadable store, or unsupported schema version |
| 4 | Store busy: the lock was not obtained within `JALON_LOCK_TIMEOUT_MS` |

`jalon run` in the foreground returns the exit code of the command it ran, once that command has started. When the command was ended by a signal, the value is 128 plus the signal number. Its own failures before that point use the codes above.

### 9.3 Errors

An error prints two lines on standard error: `error: <what went wrong>` and `fix: <what to do>`. With `--json` it prints on standard output the object `{"error":{"code","message","fix","retryable"}}`. `retryable` is true only for `store_busy`. When an id is unknown, the message lists the closest existing ids with their titles.

| Code | Raised when |
| --- | --- |
| `store_missing` | No `.jalon/` directory is found |
| `schema_unsupported` | The store has a newer schema version |
| `store_busy` | The lock was not obtained in time |
| `no_session` | The command needs a session and none resolves |
| `several_sessions` | Several sessions are active and none is named |
| `unknown_id` | An id does not exist |
| `wrong_type` | An id has a type the command does not accept |
| `invalid_state` | The transition is not allowed from the current state |
| `blocked` | The task is blocked by an unfinished dependency |
| `open_child` | The task has an open child |
| `cycle` | The relationship would create a cycle |
| `immutable` | A decided or rejected decision would change |
| `not_archivable` | The item cannot be archived in its state |
| `invalid_value` | An option value or a title is invalid, or a required option or reason is missing (`end` with running processes and neither `--kill` nor `--detach`) |
| `outside_root` | A file path is outside the project root |
| `file_exists` | The target file or store already exists |
| `backup_missing` | `restore` finds no backup |
| `process_error` | A process could not be ended or adopted |
| `update_failed` | `jalon update` could not read the release or its installer |

### 9.4 Store commands

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon init` | `--from FILE`, `--agent-file PATH` | Creates `.jalon/` in the current directory with the store, the constraints, the indexes and the Meta node (schema version 1, a new `project_id`), and appends the two `.gitignore` lines, once, when that file exists and they are absent. With `--from`, the store is created from an exported file instead, keeping its `project_id` and migrating its schema if it is older (section 3.9). With `--agent-file`, the agent block of section 10.2 is written into PATH, which is created if missing; a block already there is replaced. On an existing project, `init` verifies the store, recreates missing constraints and indexes, applies `--agent-file`, and refuses `--from` with `file_exists`. |
| `jalon info` | `--json` | Prints the store path and size, the schema version, the `project_id`, the Relate version linked into the executable, the number of nodes of each type, the number of active and interrupted sessions, and the number of running processes. |
| `jalon doctor` | `--json`, `--agent-file PATH` | Checks and reports; changes nothing; exit code 1 when a check fails; with `--agent-file` (default `AGENTS.md`) it also reports whether the block of section 10.2 is present when that file exists. Checks: the store opens; the schema version is supported; the constraints and indexes exist; exactly one Meta node exists; no cycle exists on `DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON` or `SUPERSEDES`; every `in_progress` task names an existing session in `claimed_by`; every `running` process has `pid`, `proc_start`, `boot_time` and `log_path`; every relationship joins the node types of section 4.5. |
| `jalon export FILE` | | Writes a complete copy of the store to FILE, with every node, relationship and event, archived ones included, and applies the changes of section 3.8 to the copy. FILE ends in `.rl` and must not exist (`file_exists`). The source store is not changed. Each change of section 3.8 written to the copy comes with its `status` event, session `system`. |
| `jalon restore` | | Replaces the store with `.jalon/graph.rl.bak` and keeps the replaced store as `.jalon/graph.rl.corrupt`, replacing an earlier one. Fails with `backup_missing` when there is no backup. |

### 9.5 Session commands

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon start` | `--model NAME`, `--agent NAME`, `--small`, `--full`, `--json` | Creates a session (section 6.1), runs reconciliation, prints the `START` line and the brief. `--model` and `--agent` are optional and default to `unknown`, so an agent that does not know them starts without them. `--small` is the default. |
| `jalon brief` | `--small`, `--full`, `--session ID`, `--json` | Prints the brief (section 8) without creating a session. |
| `jalon end` | `--kill`, `--detach`, `--session ID` | Ends the session (section 7.4). One of the two options is required when the session has running processes. |
| `jalon ping` | `--session ID` | Refreshes the session's `last_activity` and changes nothing else. |

### 9.6 Task commands

Every command in this group needs a session, and every one of them also accepts `--session ID` (section 6.2). Transitions follow section 5.3.

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon add task TITLE` | `--body TEXT`, `--priority 1\|2\|3`, `--depends-on IDS`, `--parent ID`, `--based-on IDS`, `--files PATHS` | Creates a task with status `todo` and prints its id. `--depends-on` and `--parent` name tasks; `--based-on` names decisions. Relationships, File nodes, the `CREATED` link and the events are created with it. When the task has neither `--files` nor `--depends-on`, one `hint:` line suggests `jalon set <id> --files <path>`; the hint appears in text output only. |
| `jalon set ID` | `--title TEXT`, `--body TEXT`, `--priority 1\|2\|3`, `--note TEXT`, `--files PATHS` | At least one option. On a task, changes the given properties; `--note ""` clears the progress note; `--files` adds `TOUCHES` links and their `linked` events, normalizing each path (section 4.4) and skipping a path already linked. On a decision, accepts only `--title` and `--body`, and only while it is `open` (otherwise `immutable`); `--files` and the other task options are refused with `wrong_type`. Any other type is refused with `wrong_type`. |
| `jalon take ID` | | `todo` → `in_progress`; sets `claimed_by` to the current session. Refused with `blocked` when the task is blocked. |
| `jalon release ID` | `--note TEXT` | `in_progress` → `todo`; clears `claimed_by`; `--note` sets the progress note. |
| `jalon done ID` | `--note TEXT`, `--next ID` | `todo` or `in_progress` → `done`; `--note` sets the progress note. With `--next`, the named task is taken in the same transaction, under the rules of `take`; if it cannot be taken, nothing changes. Refused with `blocked` or `open_child`. |
| `jalon cancel ID` | `--reason TEXT` | `todo` or `in_progress` → `cancelled`; the reason is written in the event detail. Refused with `open_child`. |
| `jalon reopen ID` | `--note TEXT` | `done` or `cancelled` → `todo`; clears `claimed_by` and `archived`; `--note` sets the progress note. |

### 9.7 Decision commands

Every command in this group needs a session, and every one of them also accepts `--session ID` (section 6.2).

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon add decision TITLE` | `--status open\|decided\|rejected`, `--reason TEXT`, `--body TEXT`, `--based-on IDS`, `--supersedes ID`, `--files PATHS` | Creates a decision, `open` by default, and prints its id. `--reason` is required with `decided` and `rejected`. `--supersedes` requires `--status decided`; its target is `decided` and not yet superseded. |
| `jalon decide ID` | `--reason TEXT` (required) | `open` → `decided`. |
| `jalon reject ID` | `--reason TEXT` (required) | `open` → `rejected`. |
| `jalon supersede OLD TITLE` | `--reason TEXT` (required), `--body TEXT`, `--no-inherit` | Creates a new `decided` decision, links it to OLD with `SUPERSEDES`, and prints its id. Unless `--no-inherit` is given, it also receives the `BASED_ON` and `TOUCHES` links of OLD. Tasks and decisions that were based on OLD keep pointing at OLD and become `doubtful`. |

### 9.8 Relationship and archive commands

Every command in this group needs a session, and every one of them also accepts `--session ID` (section 6.2).

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon link FROM RELATIONSHIP TO` | | Adds a `DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON`, `SERVES` or `TOUCHES` relationship; for `TOUCHES`, TO is a file path. `CREATED` and `SUPERSEDES` are written by other commands and are refused here. Validates the node types and the rules of section 4.5. |
| `jalon unlink FROM RELATIONSHIP TO` | | Removes a `DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON`, `SERVES` or `TOUCHES` relationship. `CREATED` and `SUPERSEDES` are never removed. |
| `jalon archive [IDS]` | `--closed`, `--before WHEN` | Archives the given items (section 5.5). With `--closed`, archives every item that can be archived except rejected decisions: closed tasks, superseded decisions and finished processes; `--before` limits it to items last updated before WHEN and requires `--closed`. IDS or `--closed` is required. |
| `jalon unarchive IDS` | | Clears `archived`. |

### 9.9 Process commands

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon run -- COMMAND [ARGS...]` | `--task ID`, `--detach` | Starts the command under the wrapper of section 7.1. `--task` adds the `SERVES` link. Needs a session. |
| `jalon reconcile` | `--json` | Runs reconciliation (section 7.2) and prints each change and each orphan. Needs no session. |
| `jalon kill ID` | | Ends a `running` process as in section 7.3. Needs a session. |
| `jalon adopt ID` | | Adds the `CREATED` link from the current session to an orphan (section 7.3). Refused with `process_error` unless the process is `running`, alive and matching. Needs a session. |

### 9.10 Reading commands

None of these commands needs a session or changes the graph. By default archived items are left out.

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon show ID` | `--json` | Prints the properties of a Task, Decision, Process or Session, its computed states, its relationships in both directions with the id and title of each other end, and its last 10 events. |
| `jalon list` | `--type task\|decision\|process\|session\|file`, `--status STATUS`, `--ready`, `--blocked`, `--doubtful`, `--archived`, `--all`, `--session ID`, `--limit N`, `--json` | Lists nodes, one line each, in the order of section 5.6. `--type` defaults to `task`. `--status` takes a stored state of the type. `--ready` and `--blocked` apply to tasks; `--doubtful` applies to tasks and decisions. `--archived` lists only archived items and `--all` lists both. `--session` lists the nodes that session created. `--limit` defaults to 50 and is at most 1000. |
| `jalon impact ID` | `--json` | For a task, lists the open tasks that depend on it through `DEPENDS_ON`, directly or through other tasks, with their depth. For a decision, lists the tasks and decisions that rest on it through `BASED_ON`, directly or through other decisions, with their depth. Chains are followed up to 50 links. |
| `jalon log` | `--limit N`, `--since WHEN`, `--session ID`, `--target ID`, `--kind KIND`, `--json` | Prints events, newest first, one per line: date, UTC time, session, kind, target, detail. `--limit` defaults to 20. |
| `jalon file PATH` | `--all`, `--json` | Lists the tasks and decisions that touch the file, one line each. PATH is normalized as in section 4.4. `--all` includes archived items. |

The line of `list` is `<id> <state> P<priority> <title>` for tasks, `<id> <state> <title>` for decisions, `<id> <state> pid <pid> "<command>"` for processes, `<id> <state> <model>/<agent> <age>` for sessions and the path for files. The state of a task or decision line is its stored state, or `blocked`, `ready` or `superseded` when that computed state applies.

### 9.11 Help, completion, update and installation

These commands need no store and change no graph.

| Command | Options | Behavior |
| --- | --- | --- |
| `jalon help [COMMAND...]` | | Prints the general help, or the help of a command and its subcommands, and exits 0. `jalon <command> --help` prints the same text. |
| `jalon completions SHELL` | `--json` | Prints the completion script of `bash`, `zsh` or `fish` on standard output. Any other shell is refused with `invalid_value`. The script lists every command and every option of this specification. |
| `jalon update` | `--check`, `--json` | Downloads the official `install.sh` with `curl` and runs it with `--update`, so the script verifies the checksum and installs the newer release. `--check` only reads the latest release tag and reports whether it is newer; it changes nothing. The executable links no HTTP client. |

`install.sh` at the root of the repository installs a release without Rust: `sh install.sh [--version TAG] [--install-dir DIR] [--no-completion] [--update]`. It reads `uname` to choose the asset of the platform, downloads `jalon-<target>` and `jalon-<target>.sha256` from the release, refuses a checksum mismatch, installs the executable into `~/.local/bin` or `--install-dir`, and adds one completion block to the profile of `bash` or `zsh`, or the completion file of `fish`. Running it twice leaves one block.

The same script serves the local loop and the end of an installation. `--local` builds the clone with `cargo build --release` and installs that build without network or checksum; `--local --no-build` installs `target/release/jalon` as it is, which is the fast loop while developing. `--uninstall` removes the executable of `--install-dir` and the completion block and files of `bash`, `zsh` and `fish`, and touches no store. Environment variables: `JALON_REPO`, `JALON_INSTALL_DIR`, `JALON_SOURCE_DIR`, `JALON_DOWNLOAD_BASE`, `JALON_LATEST_URL`, `JALON_SHELL`, `JALON_RC_FILE`, `JALON_TARGET`.

### 9.12 Colors

Text output meant for a human reader is colored. The color is a style only: the same lines, the same words, the same columns and the same caps as the plain form. Columns are padded before the color is applied, so the alignment never depends on the presence of color. JSON, the files Jalon writes (process logs, `export`, backups) and the errors printed as JSON stay plain.

Color is on only when all three hold: the stream is a terminal (standard output for the normal text, standard error for the `error:` and `fix:` lines, tested separately), `NO_COLOR` is not set, and `--json` is not used. There is no option, no variable of Jalon's own and no configuration file to change this. All the color codes live in `src/output.rs`.

| Element | Style |
| --- | --- |
| Brief labels | Bold, one color per section: `SESSION` blue, `PROCESS` magenta, `DOING` green, `READY` cyan, `BLOCKED` yellow, `DECIDED` blue, `OPEN` cyan, `REJECTED` red, `FILES` white, `START` green |
| `ORPHAN` | Bold red |
| `LOST` | Red |
| `[doubtful: ...]`, `[dep cancelled ...]` | Yellow |
| `P1` | Red; `P3` dim; `P2` unstyled |
| Ids of the form `<prefix>-<chars>` | Cyan |
| Relative ages | Dim |
| `unblocks N` | Green |
| Event kind in `log` | `created` green, `status` cyan, `edited` yellow, `archived` dim |
| Session `system` | Dim |
| `ok:` | Green |
| `error:` | Red |
| `fix:` | Yellow |

## 10. Agent contract

An agent uses Jalon correctly when it follows ten rules. `jalon init --agent-file` installs them as a block of text at the top of the agent instruction file, for example `AGENTS.md`.

### 10.1 Rules

| # | Rule | Reason |
| --- | --- | --- |
| 1 | Run `jalon start` before any other action and read the brief | The brief replaces transcript replay |
| 2 | Write only at milestones: beginning a task (`add`, then `take`), finishing a task, making a decision, rejecting an approach, launching a process. Work the `READY` list of the brief one task at a time, and split a task that is too large into subtasks with `--parent` | Every write costs tokens; milestones keep the trace useful; `take` is what puts the task in `DOING`; one task at a time is what makes the trace resumable |
| 3 | Prefer combined forms: `done --next`, `supersede`, `add` with relationships and `--files`, `set --files` when the files are known later | Fewer calls, fewer forgotten links |
| 4 | Start every long-running command with `jalon run` | The wrapper is what makes processes trackable |
| 5 | Never contradict a decision listed as `DECIDED`; replace it with `supersede` and a reason | Keeps the decisions in force consistent |
| 6 | Do not retry an approach listed as `REJECTED`; record each new failed approach as a rejected decision with its reason | Prevents retrying failed paths |
| 7 | Never delete; archive only when asked | Preserves the trace |
| 8 | Keep titles to one line; put detail in `--body` | The brief shows titles only |
| 9 | Update the progress note with `set <id> --note` before a long operation and before stopping | It is the line that says where work stopped |
| 10 | Finish with `jalon end --kill` or `jalon end --detach` | Separates deliberate background work from orphans |

### 10.2 Installed text

`jalon init --agent-file PATH` writes exactly this block at the top of PATH, above what the file already holds, and creates PATH when it is missing. The markers let a later `init` replace the block in place without touching the rest of the file. Its seven steps of the core loop, its decisions paragraph and its habits paragraph carry the ten rules of section 10.1.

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

### 10.3 Enforcing the first rule

Three layers make an agent read the brief before acting.

1. **The instruction file.** The block above asks for `jalon start` first.
2. **A session-start hook.** In a host that supports one, the hook runs `jalon start --model NAME --agent NAME` and injects its output into the agent's context, so the behavior does not depend on the agent obeying the file.
3. **The session requirement.** Commands that write fail without a session (section 6.2). An agent that skipped rule 1 is sent back to `jalon start` by the error message.

## 11. Acceptance criteria

A build conforms to this specification when every criterion below holds on each supported platform (section 3.2). Each one is a behavior that can be checked by running the executable, and by inspecting the store and the binary with the tools of the platform. Integration tests run the executable; where a criterion needs a second writer, such as C3, the test may take the lock through the library's `store::lock` interface instead of a second program.

| ID | Area | Criterion |
| --- | --- | --- |
| E1 | Embedding | Every command works with no `relate` executable on the `PATH` and with no network access |
| E2 | Embedding | The executable depends only on the C library and the runtime libraries every Rust program uses (`libm`, `libgcc_s`, the loader); no other shared library, in particular no shared database engine |
| E3 | Embedding | After `init`, `.jalon/graph.rl` is one regular file, no command creates a directory store, and a later command reopens that same file and finds every change acknowledged before |
| S1 | Sharing | `export` followed by `init --from` in an empty directory reproduces every node, relationship and event; in the copy no process is `running` and no session is `active` |
| S2 | Sharing | A store whose `schema_version` is greater than 1 is refused with exit code 3 and `schema_unsupported`, and is not modified |
| C1 | Concurrency | 50 `add task` commands started at the same time all succeed and create 50 tasks with distinct ids |
| C2 | Concurrency | Two `take` commands started at the same time on the same ready task: exactly one succeeds and the other fails with `invalid_state` |
| C3 | Concurrency | A command that does not obtain the lock within `JALON_LOCK_TIMEOUT_MS` exits with code 4 and `retryable` true |
| C4 | Durability | A command killed with SIGKILL at a random moment leaves a store that opens; the graph holds all or none of that command's changes and every change acknowledged earlier. The test repeats 200 times |
| C5 | Concurrency | While a process started with `run --detach` is running, other commands complete in under one second |
| R1 | Rules | A link that would create a cycle on `DEPENDS_ON`, `SUBTASK_OF`, `BASED_ON` or `SUPERSEDES` is refused with `cycle` |
| R2 | Rules | `set` on a `decided` or `rejected` decision is refused with `immutable` |
| R3 | Rules | `take` on a blocked task is refused with `blocked`; `done --next` with a next task that cannot be taken changes nothing |
| R4 | Rules | Every command that changes the graph writes its events in the same transaction; after any command the events agree with the changes |
| R5 | Rules | No command removes a node or an event; `unlink` removes only the relationship types listed in section 9.8 |
| P1 | Processes | Reconciliation gives the result of each of the six rows of section 7.2, checked with real processes: a dead PID, a reused PID, a different boot time, a live process with an `active` session, a `detached` process, and a live process with an `interrupted` session |
| P2 | Processes | `kill` ends the process and all its descendants |
| P3 | Processes | `end` without `--kill` or `--detach` while processes run exits with code 1; with `--kill` every process is ended; with `--detach` every process is marked `detached` and keeps running |
| B1 | Brief | For a store of 1 000 tasks, 200 decisions and 10 000 events, the brief respects the caps and line limits of section 8.1 and completes in under 500 milliseconds |
| B2 | Brief | The brief lists a `doubtful` task or decision with its marker after a decision it rests on is rejected or superseded |
| O1 | Output | Every error prints `error:` and `fix:` lines; an unknown id lists the closest ids |
| O2 | Output | Every command that accepts `--json` prints valid JSON, and every exit code is the one of section 9.2 |
| O3 | Output | In a pipe, with `--json`, or with `NO_COLOR` set, the text output of `brief`, `log`, `list`, `show` and the errors contains no escape byte (`0x1b`); on a terminal only the style changes, never a word, a line or a cap |

## 12. Implementation requirements

| Item | Requirement |
| --- | --- |
| Language | Rust, stable toolchain, minimum version 1.99, the minimum of the `relate` crate (1.6). `rust-toolchain.toml` pins the `stable` channel; CI uses the current stable |
| Platforms | Linux and macOS, each on x86_64 and aarch64. On Windows, Jalon runs under WSL |
| Database | The `relate` crate from crates.io, version 1.6, used through its library interface only (section 3.1). The exact version is pinned in `Cargo.lock` |
| Queries | Cypher, with every value passed as a bound parameter. No value is ever concatenated into query text |
| Dependencies | `relate`, `clap` (command-line parsing and `--help`), `serde_json` (JSON output), `rand` (ids), `libc` (locking, sessions, process groups, signals) and `sysinfo` (process existence, start time, memory, CPU time and machine boot time). No other dependency |
| Execution model | Synchronous code. No async runtime and no network library: `jalon update` runs the system `curl` on the official install script, and nothing else reaches the network |
| Installation | `install.sh` downloads the release asset of the platform, verifies its sha256 checksum and installs it, with the shell completion; `--local` installs the build of a clone instead, and `--uninstall` removes both |
| Crate and executable | Both named `jalon`. Each target is built with `cargo build --release` on a machine of that target, without cross-compilation |
| Tests | Every criterion of section 11 is an automated integration test run by `cargo test` on each target |
| License | MIT |
