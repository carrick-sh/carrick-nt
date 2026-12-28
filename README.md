# carrick-nt

The NT (Windows) personality for [Carrick](https://github.com/carrick-sh/carrick).
It runs unmodified Windows binaries on Carrick's shared guest kernel.
[CHARTER.md](CHARTER.md) says what it's for and where it's going, and
[AGENTS.md](AGENTS.md) has the rules for working on it.

**Status: a trial.** Its plan is `docs/design/NT-TRIAL.md` in carrick. Our
kept programs run on Carrick's kernel, except those that the list below names, on x86-64 with KVM, beside Linux programs in the same machine: their output
and exit codes match what real Windows Server 2025 recorded for the exact same
binaries (`tests/oracle/receipts/`). The kernel knows calls to read and write,
to end, for threads and events, and for timers. After a failed instruction it tells our `ntdll` what has happened, and
it lets a program go on with other registers. Our `ntdll` asks the program's own
handlers, and a frame can take an exception. A program from elsewhere won't run.

- **`write_to_pipes.exe`** does not run on Carrick yet because `CreatePipe` is
  not implemented in our `kernel32`. Another test (`a_write_to_a_closed_pipe_is_refused`
  in `crates/carrick-nt/tests/calls.rs`) covers what Windows recorded for a pipe
  that nobody reads.
- **`write_partial.exe`** does not run on Carrick yet because `CreatePipe` is
  not implemented in our `kernel32`. Another test
  (`a_partially_mapped_buffer_writes_nothing` in `crates/carrick-nt/tests/calls.rs`)
  covers what Windows recorded when only the first part of a buffer is mapped.
- **`exceptions.exe fastfail`** ends with another code. The core under us doesn't
  say which interrupt an instruction asked for.
- **`tls_rules.exe returns`** prints the same and ends with 0. Windows said 5 in
  all of its 20 runs. Another program that ends in this way got 0 there in 19 of
  20 runs, and 5 in one.
- **`exceptions_stack.exe`, `image_rules.exe`, `memory_rules.exe`,
  `waits_many.exe`, `thread_control.exe`, `file_rules.exe`,
  `pipes_and_words.exe`, `pipe_rules.exe`, `address_waits.exe`,
  `rust_asks.exe`, `rust_names.exe`, `what_follows.exe` and
  `completion_port_threads.exe`** each ask real Windows about one subject, and it
  has answered. No test runs them on Carrick yet, and our `kernel32` doesn't have
  all of the functions that most of them call.
- **`returns.exe` and `thread_rules.exe alone`** differ in timing. If a program's
  last thread ends, also by returning from the entry point, the process ends with
  `0` on real Windows Server 2025, whatever the thread's own code is, and only
  after up to two and a half minutes. Here it ends with `0` at once. Why Windows
  waits is unproven. It may have threads of its own there that end last.

| Crate | What it is |
|---|---|
| `carrick-nt` | For an embedder: reads a program's file on the host, and makes a launch of it |
| `carrick-nt-payload` | What the host sends to the kernel: the program's memory, as a list of parts. Their bytes are in a file that comes along |
| `carrick-guest-nt` | The personality. It runs in the kernel |
| `carrick-kernel-both` | The kernel file that knows Linux and Windows programs |
| `carrick-pe-loader`, `carrick-nt-abi` | Program files, and Windows' numbers and records |
| `carrick-ntdll`, `carrick-kernel32`, `carrick-kernelbase`, `carrick-bcryptprimitives` | Our own libraries |
| `carrick-nt-user` | What those know that needs no kernel, tested on Linux. So far: who is asked about an exception, what a failed instruction was, which slots for thread-local data a program has, where a thread's own data lies, how a library and a function are found by their names, and the words for an error |
| `carrick-conformance-nt` | The programs, what real Windows did with them, and how to compare |

Before a push: `cargo test --workspace --locked --no-fail-fast`, `scripts/lint.sh`, and
`scripts/mistakes.sh`, which plants mistakes and wants the tests to notice.

- Dependencies point one way, NT -> Carrick. Nothing in `carrick` names this
  repository. Carrick keeps the neutral core, and each personality is a crate beside it.
- `programs/` holds our own Windows programs and our own `ntdll.dll`,
  `kernel32.dll`, `kernelbase.dll` and `bcryptprimitives.dll`, as built. `cargo xtask programs` makes them, and a test says
  whether they are still what their sources make. No file of Microsoft's is here.
  `go_prints_a_line.exe` is a Go program of ours. `scripts/build-go-programs.sh`
  builds it with one version of Go, and says whether it's still the same. It
  doesn't run on Carrick yet.
- **Our libraries export only what real Windows has been asked about.** A recorded
  program has to call each function (`every_export_has_its_question`). A program that
  wants another one doesn't start, and the error has its name. What begins with
  `carrick_` is our own.
- First target: x86_64 guests and console programs.
- Experimental. Not production-ready. Not a security boundary.

Work is tracked on the org project board "Carrick shared kernel".

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.

`programs/go_prints_a_line.exe` has a part from outside in it: Go's runtime and library, copyright
The Go Authors, under the BSD license in `programs/LICENSE-go`.

`programs/rust_panics.exe` has a part from outside in it: Rust's standard library, copyright The Rust Project
Contributors, under the Apache License, Version 2.0 or the MIT license, as this repository itself.
