#!/usr/bin/env bash
# Builds demo/graph.rl with `jalon` commands only (AGENTS.md M11).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
jalon="${JALON:-$(cd "$here/.." && pwd)/target/release/jalon}"
if [ ! -x "$jalon" ]; then
  jalon="$(cd "$here/.." && pwd)/target/debug/jalon"
fi
if [ ! -x "$jalon" ]; then
  echo "build jalon first: cargo build --release" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

"$jalon" init >/dev/null
"$jalon" start --model sonnet --agent claude-code >/dev/null

task() { "$jalon" add task "$@" | head -n 1 | awk '{print $3}'; }

schema=$(task "Model the store schema" --priority 1)
store=$(task "Open and close the single-file store" --priority 1 --depends-on "$schema")
rules=$(task "Transitions, cycles and archive rules" --priority 2 --depends-on "$store")
brief=$(task "The brief with its caps" --priority 2 --depends-on "$rules" --files src/brief.rs)
procs=$(task "The run wrapper and reconciliation" --priority 2 --depends-on "$rules")
docs=$(task "README and demo" --priority 3 --depends-on "$brief" --files README.md)
cancel=$(task "Try a directory store" --priority 3)

"$jalon" add decision "Use Relate as a library" --status decided --reason "one executable, no server" >/dev/null
relate=$( "$jalon" list --type decision | awk 'NR==1 {print $1}' )
"$jalon" add decision "Use a directory store" --status rejected --reason "the state must be one portable file" >/dev/null
"$jalon" add decision "Write our own storage engine" --status rejected --reason "the Relate WAL already survives a cut" >/dev/null
"$jalon" add task "Weigh a lighter JSON store" --based-on "$relate" >/dev/null

"$jalon" take "$schema" >/dev/null
"$jalon" done "$schema" --next "$store" >/dev/null
"$jalon" set "$store" --note "the file opens, writes and reopens" >/dev/null
"$jalon" cancel "$cancel" --reason "the specification forbids it" >/dev/null

"$jalon" supersede "$relate" "Use Relate through its Rust library" --reason "the CLI may not be installed" >/dev/null

"$jalon" end --kill >/dev/null
cp .jalon/graph.rl "$here/graph.rl"
echo "wrote $here/graph.rl"
