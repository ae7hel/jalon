# The demo store

`demo/graph.rl` is a small project state committed as one file. It was built by
`demo/seed.sh` with `jalon` commands only: one store, one session, six tasks,
three decisions and a supersede.

```bash
cargo build --release
./target/release/jalon --store demo/graph.rl brief
./target/release/jalon --store demo/graph.rl list --all
./target/release/jalon --store demo/graph.rl log --limit 10
```

The brief shows a task in progress with its progress note, ready tasks ranked by
their unblock count, a blocked task with what it waits for, the decision in force,
the open question that is now `doubtful` because it rests on a superseded
decision, and the rejected approaches.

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
