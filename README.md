# carrick-nt

The NT (Windows) personality for [Carrick](https://github.com/carrick-sh/carrick).
It runs unmodified Windows binaries on Carrick's shared guest kernel.

**Status: a trial has begun.** Its plan is `docs/design/NT-TRIAL.md` in carrick:
one Windows program prints its line and ends, beside a Linux program in the same
machine. Nothing here runs a Windows program yet.

- Dependencies point one way, NT -> Carrick. Nothing in `carrick` names this
  repository. Carrick keeps the neutral core, and each personality is a crate beside it.
- `programs/` holds our own Windows programs and our own `ntdll.dll` and
  `kernel32.dll`, as built. `cargo xtask programs` makes them, and a test says
  whether they are still what their sources make. No file of Microsoft's is here.
- First target: x86_64 guests and console programs.
- Experimental. Not production-ready. Not a security boundary.

Work is tracked on the org project board "Carrick shared kernel".

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.
