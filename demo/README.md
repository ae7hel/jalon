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

Because the demo store is used read-only, `jalon` writes `demo/graph.rl.lock` next
to it; that file is git-ignored. Regenerate the store with:

```bash
./demo/seed.sh
```
