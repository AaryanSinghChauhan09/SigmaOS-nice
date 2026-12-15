# SigmaOS-nice

`SigmaOS-nice` is a byte-faithful Rust port of the `nice(1)` command:
it runs a command with an adjusted scheduling priority (niceness), or
prints the current niceness when invoked without a command.

## What it does

`nice [OPTION] [COMMAND [ARG]...]` adjusts the niceness by `N` (default
10) before executing COMMAND.

Supported surface:

- **Options** — `-n`/`--adjustment=N` (unique-prefix long options,
  `getopt_long("+n:")` with no permutation), `--help`, `--version`.
- **`-N` digit shortcut** — `nice -5 cmd` is `nice -n 5 cmd`;
  `-+N`/`--N` forms also recognized, matching nice.c's pre-getopt scan.
- **Adjustment parsing** — xstrtol base-10 semantics: overflow clamps
  silently, invalid input reports `invalid adjustment ‘x’` (rc 125),
  result clamped to [-39, 39] like setpriority.
- **No command** — prints `getpriority(PRIO_PROCESS, 0)`; an adjustment
  without a command is an error (`a command must be given with an
  adjustment`, rc 125).
- **nice() failure** — EACCES/EPERM warns and continues to exec;
  other errnos exit 125.
- **exec semantics** — ENOENT exits 127, other spawn failures 126,
  child's exit status (or 128+signal) propagates.
- **Diagnostics** — getopt_long error messages, `Try '… --help'`
  hints, argv[0]-verbatim program name, locale quoting.

## Build & test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## See Also

- [SigmaOS-nohup](https://github.com/AaryanSinghChauhan09/SigmaOS-nohup) —
  sibling process launcher
- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet
  connector and registry
