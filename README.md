# carrick-nt

The NT (Windows) personality for [Carrick](https://github.com/carrick-sh/carrick).
It runs unmodified Windows binaries on Carrick's shared guest kernel.

**Status: a trial.** Its plan is `docs/design/NT-TRIAL.md` in carrick. Our kept
programs run on Carrick's kernel, on x86-64 with KVM, beside Linux programs in
the same machine: their output and exit codes match what real Windows Server
2025 recorded for the exact same binaries (`tests/oracle/receipts/`). The kernel
knows two calls, to write and to end, and nothing else. A program from elsewhere
won't run.

**Returning from an entry point (`returns.exe`).** When a program's entry point
returns instead of calling `ExitProcess`, our `ntdll` ends the process
immediately with exit code `0`, discarding the returned value. On real Windows
Server 2025, returning `7` from the entry point did not end the process
immediately with `7`; it ended with `0` after up to two and a half minutes. We
have only one thread and a test must not wait minutes, so we end immediately
with `0`. What isn't known is why Windows waited before ending with `0`
(possibly only the thread ended and the process waited for threads that Windows
had started, which is unproven).

| Crate | What it is |
|---|---|
| `carrick-nt` | For an embedder: reads a program's file on the host, and makes a launch of it |
| `carrick-nt-payload` | What the host sends to the kernel: the program's memory, as a list of parts |
| `carrick-guest-nt` | The personality. It runs in the kernel |
| `carrick-kernel-both` | The kernel file that knows Linux and Windows programs |
| `carrick-pe-loader`, `carrick-nt-abi` | Program files, and Windows' numbers and records |
| `carrick-ntdll`, `carrick-kernel32` | Our own two libraries |
| `carrick-conformance-nt` | The programs, what real Windows did with them, and how to compare |

Before a push: `cargo test --workspace --locked`, `scripts/lint.sh`, and
`scripts/mistakes.sh`, which plants mistakes and wants the tests to notice.

- Dependencies point one way, NT -> Carrick. Nothing in `carrick` names this
  repository. Carrick keeps the neutral core, and each personality is a crate beside it.
- `programs/` holds our own Windows programs and our own `ntdll.dll` and
  `kernel32.dll`, as built. `cargo xtask programs` makes them, and a test says
  whether they are still what their sources make. No file of Microsoft's is here.
- First target: x86_64 guests and console programs.
- Experimental. Not production-ready. Not a security boundary.

Work is tracked on the org project board "Carrick shared kernel".

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.
