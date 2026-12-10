# DEPENDENCIES.md

The register of the dependencies of Jalon. It lists what is accepted, what is rejected and what is proposed, with the reason for each.

## 1. Rules

1. The `[dependencies]` section of `Cargo.toml` equals the "Accepted" table below. `tests/dependencies.rs` fails on any difference. `[dev-dependencies]` and `[build-dependencies]` do not exist.
2. The default answer to a new dependency is no. The standard library comes first.
3. A dependency is added only after a proposal is accepted (section 5). Nobody runs `cargo add` before that.
4. Transitive dependencies are not listed here.
5. The exact versions are pinned by `Cargo.lock`, which is committed.

## 2. Criteria

A dependency is accepted only if all of these hold:

- It does something that the standard library and the accepted dependencies cannot do, and writing it by hand would be longer, riskier or both.
- Its license is MIT, Apache-2.0, BSD or similar, so that Jalon can be released under MIT.
- It builds on Linux and macOS, on x86_64 and aarch64, without a system library and without cross-compilation.
- It uses no network and no async runtime.
- It is maintained: recent releases, open issues answered.
- Its effect on compile time and executable size is small for what it brings.
- Where it contains `unsafe` code that Jalon would otherwise have to write itself, that is a point in its favor, not against.

## 3. Accepted

| Crate | License | Features | Purpose | Used in |
| --- | --- | --- | --- | --- |
| `relate` | Apache-2.0 | Default | The embedded graph database. Used only through its library interface, never through the `relate` program | `src/store/` |
| `clap` | MIT or Apache-2.0 | `derive` | Command-line parsing and generated `--help` for every command and option of SPEC 9 | `src/cli.rs` |
| `serde_json` | MIT or Apache-2.0 | Default | JSON output of `--json` and of errors | `src/output.rs`, `src/error.rs` |
| `rand` | MIT or Apache-2.0 | Default | Random characters of ids and of `project_id` | `src/model/ids.rs` |
| `libc` | MIT or Apache-2.0 | Default | The lock file (SPEC 3.6), new sessions and process groups, signals | `src/store/lock.rs`, `src/process/os.rs` |
| `sysinfo` | MIT | Default | Process existence, start time, memory, CPU time and machine boot time, the same way on Linux and macOS | `src/process/os.rs` |

`relate` is pinned at 1.6, the current release. Its minimum Rust version, 1.99, is the minimum of the project (SPEC 12): upgrading `relate` to a release with a higher minimum moves that minimum with it, and the upgrade needs the owner's approval (AGENTS.md section 8).

## 4. Rejected

These were considered and are not used. A proposal to add one of them again must answer the reason given here.

| Crate or kind | Reason |
| --- | --- |
| `tokio`, `async-std`, any async runtime | Jalon is synchronous (SPEC 12). Commands are short and run one at a time |
| `reqwest`, `hyper`, any network library | Jalon opens no network connection (SPEC 3.1) |
| `anyhow`, `thiserror` | Errors map to the codes of SPEC 9.3 and are written by hand in `src/error.rs`, which keeps the code easy to read |
| `chrono`, `time` | Times are integers and relative ages are computed by hand (SPEC 3.11) |
| `uuid` | Ids are short on purpose (SPEC 4.2) and come from `rand` |
| `nix`, `fs2`, `fd-lock` | `libc` already covers locking, sessions, process groups and signals, in two files |
| `tempfile`, `assert_cmd`, `predicates` | There are no dev-dependencies. Tests use the standard library and the built executable |
| `colored`, `indicatif`, `console` | The few escape sequences of SPEC 9.12 are written by hand in `src/output.rs`; a crate would add weight for them, and output has no progress display |
| `serde` with derive | `serde_json` is enough for the values Jalon prints; structs are built by hand |

## 5. Proposals

### 5.1 How to propose

1. Open a pull request `docs/dep-<name>` that adds a proposal to section 5.3, using the template below. Do not touch `Cargo.toml` or any code in that pull request.
2. The owner discusses it in the pull request and decides.
3. If accepted, the proposal moves to the "Accepted" table. If refused, it moves to the "Rejected" table with the reason.
4. Only after acceptance, a second pull request adds the crate to `Cargo.toml` and uses it.

### 5.2 Template

```markdown
#### <crate name>

- **Need:** what Jalon cannot do without it, tied to a SPEC section.
- **Standard library or accepted crates:** why they do not cover it.
- **Alternatives:** other crates, or writing it by hand, and why not.
- **License:**
- **Platforms:** Linux and macOS, x86_64 and aarch64, no system library, no cross-compilation.
- **Maintenance:** last release, activity.
- **Cost:** effect on compile time and executable size.
- **Used in:** the files that would use it.
- **Transitive dependencies:** the notable ones.
- **Decision:** pending | accepted | rejected (by the owner, with the reason).
```

### 5.3 Open proposals

None.
