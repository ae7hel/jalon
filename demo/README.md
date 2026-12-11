# The demo store

`demo/graph.rl` is a small project state committed as one file. It was built by
`demo/seed.sh` with `jalon` commands only: one store, one session, eight tasks,
four decisions (one superseded) and a cancelled task.

```bash
cargo build --release
./target/release/jalon --store demo/graph.rl brief
./target/release/jalon --store demo/graph.rl list --all
./target/release/jalon --store demo/graph.rl log --limit 10
```

`jalon --store demo/graph.rl brief` prints, from the real store:

```text
SESSION   previous s-dfer ended sonnet/claude-code, last active 23:32Z (3h ago)
DOING     t-99yc P1 Open and close the single-file store | note: the file opens, writes and reopens
READY     t-x8s0 P2 Weigh a lighter JSON store [doubtful: rests on d-1xok]
BLOCKED   t-98iy P2 Transitions, cycles and archive rules | waits for t-99yc
BLOCKED   t-hy0e P2 The brief with its caps | waits for t-98iy
BLOCKED   t-pptr P2 The run wrapper and reconciliation | waits for t-98iy
+1 more BLOCKED: jalon list --blocked
DECIDED   d-gj82 Use Relate through its Rust library | reason: the CLI may not be installed
REJECTED  d-yd51 Write our own storage engine | reason: the Relate WAL already survives a cut
REJECTED  d-yjnn Use a directory store | reason: the state must be one portable file
```

The brief shows a task in progress with its progress note, ready tasks ranked by
their unblock count, blocked tasks with what they wait for, a ready task marked
`doubtful` because it rests on a superseded decision, the decision in force and
the rejected approaches. The relative age of the previous session changes with
the clock; every other line is stable.

## A two-minute demo

From a fresh clone, with the release binary built:

```bash
./target/release/jalon --store demo/graph.rl brief
./target/release/jalon --store demo/graph.rl list --ready
./target/release/jalon --store demo/graph.rl show t-99yc
./target/release/jalon --store demo/graph.rl impact t-4wkw
```

Then show that the store is a plain Relate file, not a Jalon format:

```bash
relate --database demo/graph.rl --read-only \
  "MATCH (t:Task) RETURN count(t) AS tasks"
```

That is the whole pitch in four commands: a resumable state, the next work,
the detail of one item, what a change would unblock, and the same graph read
by Relate alone.

Because the demo store is used read-only, `jalon` writes `demo/graph.rl.lock` next
to it; that file is git-ignored. Regenerate the store with:

```bash
./demo/seed.sh
```
