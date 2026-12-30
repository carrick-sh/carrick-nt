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
handlers, and a frame can take an exception. Programs that Go's compiler makes run too, and so do their own tests
(`go test -c`), as long as they need nothing that is missing here,
such as the network, another program or a file that changes. Any other program from elsewhere won't run.

- **`write_to_pipes.exe`** does not run on Carrick yet because `CreatePipe` is
  not implemented in our `kernel32`. Another test (`a_write_to_a_closed_pipe_is_refused`
  in `crates/carrick-nt/tests/calls.rs`) covers what Windows recorded for a pipe
  that nobody reads.
- **`write_partial.exe`** does not run on Carrick yet because `CreatePipe` is
  not implemented in our `kernel32`. Another test
  (`a_partially_mapped_buffer_writes_nothing` in `crates/carrick-nt/tests/calls.rs`)
  covers what Windows recorded when only the first part of a buffer is mapped.
- **`exceptions_stack.exe`, `image_rules.exe`, `memory_rules.exe`,
  `waits_many.exe`, `thread_control.exe`, `file_rules.exe`,
  `pipes_and_words.exe`, `pipe_rules.exe`, `address_waits.exe`,
  `address_rules.exe`,
  `machine_says.exe`, `last_one.exe`, `pipe_edges.exe`, `pipe_handles.exe`,
  `pipe_and_end.exe` and `completion_port_threads.exe`** each ask real Windows about one subject, and it
  has answered. No test runs them on Carrick yet, and our `kernel32` doesn't have
  all of the functions that most of them call.
- **`returns.exe` and `thread_rules.exe alone` and `last`** end with 0 on real Windows Server
  2025, after up to two and a half minutes, and here at once with the code of their
  last thread. Windows does the same for a program that first waits until it has only
  one thread (`last_one.json`).

| Crate | What it is |
|---|---|
| `carrick-nt` | For an embedder: reads a program's file on the host, and makes a launch of it |
| `carrick-nt-payload` | What the host sends to the kernel: the program's memory, as a list of parts. Their bytes are in a file that comes along |
| `carrick-guest-nt` | The personality. It runs in the kernel |
| `carrick-kernel-both` | The kernel file that knows Linux and Windows programs |
| `carrick-pe-loader`, `carrick-nt-abi` | Program files, and Windows' numbers and records |
| `carrick-ntdll`, `carrick-kernel32`, `carrick-kernelbase`, `carrick-bcryptprimitives`, `carrick-ws2-32`, `carrick-user32`, `carrick-advapi32`, `carrick-winmm` | Our own libraries |
| `carrick-nt-user` | What those know that needs no kernel, tested on Linux. So far: who is asked about an exception, what a failed instruction was, which slots for thread-local data a program has, where a thread's own data lies, how a library and a function are found by their names, and the words for an error |
| `carrick-conformance-nt` | The programs, what real Windows did with them, and how to compare |

Before a push: `cargo test --workspace --locked --no-fail-fast`, `scripts/lint.sh`, and
`scripts/mistakes.sh`, which plants mistakes and wants the tests to notice.

- Dependencies point one way, NT -> Carrick. Nothing in `carrick` names this
  repository. Carrick keeps the neutral core, and each personality is a crate beside it.
- `programs/` holds our own Windows programs and our own `ntdll.dll`,
  `kernel32.dll`, `kernelbase.dll`, `bcryptprimitives.dll`, `ws2_32.dll`, `user32.dll`, `advapi32.dll` and `winmm.dll`, as built. `cargo xtask programs` makes them, and a test says
  whether they are still what their sources make. No file of Microsoft's is here.
  `go_prints_a_line.exe` and `shelf_tests.exe` are Go programs of ours. The second one is a small library with its tests. `scripts/build-go-programs.sh`
  builds them with one version of Go, and says whether they're still the same.
- **An image may bring its own runtime libraries,** such as `vcruntime140.dll` beside the
  program and `ucrtbase.dll` in `C:\Windows\System32`. We ship none. A program that needs one
  that isn't there doesn't start, and whoever starts it hears its name.
  Whoever wants can let a program start without some functions. It ends when it calls
  one, and says which (`IfMissing`).
- **Our libraries export only what real Windows has been asked about.** A recorded
  program has to call each function (`every_export_has_its_question`). A program that
  wants another one doesn't start, and the error has its name. What begins with
  `carrick_` is our own.
- First target: x86_64 guests and console programs.
- Experimental. Not production-ready. Not a security boundary.

Work is tracked on the org project board "Carrick shared kernel".

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.

`programs/go_prints_a_line.exe` and `programs/shelf_tests.exe` have a part from outside in them: Go's runtime and library, copyright
The Go Authors, under the BSD license in `programs/LICENSE-go`.
