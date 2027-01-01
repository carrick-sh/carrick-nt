# carrick-nt: Windows programs on Carrick

This is the Windows personality of [Carrick](https://github.com/carrick-sh/carrick).
[Carrick's charter](https://github.com/carrick-sh/carrick/blob/main/CHARTER.md) holds
here too, in full. This page says what it means for Windows, and what is decided for
Windows alone. If the two disagree, Carrick's charter wins. Changing this page takes a
decision of the owner, recorded here with its date.

## What it is

It runs unmodified programs for Windows on Carrick's own kernel, inside the same small
machine and beside Linux programs. There is no Windows in it: the libraries that stand
between a program and the kernel are written here.

People should be able to test their own Windows programs on Linux without a Windows
machine. It also keeps Carrick honest: a second personality shows where the core is
shaped like Linux by accident.

## Decided

1. **One kernel, one owner.** Carrick's core owns every process, thread, address space
   and wait. This repository never builds a second one beside it. What a handle stands
   for, such as an event, is built here from the core's parts.
2. **The dependencies point one way: from here to Carrick.** The core never learns
   that Windows exists. If it lacks something, it gets it in neutral words, with a
   reason that holds without Windows.
   **The core carries most of the technical foundations, and personalities express
   them in the correct ways.** (Owner, 2026-12-28, Carrick's charter, point 16)
   For us that means: before a mechanism is built here, we ask whether Linux or an
   embedder could use it too. If so, it goes into the core, but not before something
   uses it. An example that is still to come is an operation that goes on after its
   call has returned. The operation will be the core's. `OVERLAPPED` and completion
   ports are how Windows shows it. (carrick-sh/carrick#5219)
3. **Each personality can be built, tested and left out on its own.** A machine can
   have Linux, Windows or both. Today `carrick-kernel-both` and some tests here still
   name Linux. They belong to the outer repository that is planned for both.
   (Owner, 2026-12-27)
4. **As few libraries of our own as we can.** Whatever we write has to match Windows
   from then on, its mistakes included. So we write only what our kernel absolutely
   needs. In the meantime another solution will do, if it makes sense.
   (Owner, 2026-12-29)
   - **Ours:** `ntdll`, `kernel32` and others that stand between a program and the
     kernel (owner, 2026-12-24). How we read "absolutely needs": a program on our way
     calls the function, and nothing else can give it. Nothing is written in advance.
   - **Ours too: a small `cmd.exe`,** because programs such as Node start others through
     it. It starts one program with its words as they are and ends with that program's
     number. It knows `<`, `>`, `|`, `%NAME%`, `echo`, `set`, `cd`, `exit` and `pause`,
     and it has the message for a name that nobody has. It does no more: no batch files,
     no `&&`, `for` or `if`. Real Windows is asked before its code is written.
     (Owner, 2027-01-01)
   - **Not ours:** Microsoft's runtime libraries for C and C++, such as
     `vcruntime140.dll` and `ucrtbase.dll`. We depend on them and don't ship them.
     Whoever builds an image gets them and puts them in. (Owner, 2026-12-29) Taking a
     library from an image isn't built yet. Until then, and whenever one is missing,
     point 7 holds: the program doesn't start, and the error has its name.
   - **All others,** such as `dbghelp` or `crypt32`, are decided one by one, when a
     program on our way needs them.

   No file of Microsoft's is in this repository or in anything that we ship.
5. **Real Windows decides.** Our small programs ask it, and it answers in a recording.
   For now that is Windows Server 2025. A recording comes from the very same file that
   runs here.
6. **Clean room.** Public documentation and black-box tests only. `AGENTS.md` has the
   rules.
7. **Whatever isn't there says so.** A function that nobody has written isn't
   exported, so a program that needs it doesn't start, and the error has its name.
   What a function can't do yet is refused with an error. The few places where a
   program isn't told are on [docs/windows.md](docs/windows.md), each with its reason.
8. **x86-64 first,** and programs for the console. Code that isn't about one CPU is
   written for both of Carrick's.
9. **Linux doesn't wait for Windows.** If this work slows down Carrick's next step, it
   gives way. Nothing goes into the core for it before Carrick's slice 4, threads,
   has closed. (Owner, 2026-12-27)

## Where it's going

Each step ends with programs that people know, not with a list of functions.

1. **Our own small programs,** which each ask about one subject. Under way.
2. **Programs in Go and Rust that people write themselves.** (Owner, 2026-12-25)
   An ordinary Rust program needs an image with the runtime libraries of point 4.
3. **Node's own test suite, with the `node.exe` that everybody downloads.** A share of
   the tests is enough. We count against those that pass ten times out of ten on real
   Windows, and 95 % of them is the number that we work with. A test that is skipped
   only here counts as failed. The others stand on a list, each with its reason. A
   small `cmd.exe` of our own comes with it, with only what the tests need.
4. **`chrome-headless-shell`,** which is Chrome without a window.
5. **Unmodified Chrome.** This is the big goal. (Steps 3 to 5: owner, 2026-12-28)

[Issue #56](https://github.com/carrick-sh/carrick-nt/issues/56) has the plan for steps 3
to 5.

## How it is built

A type or a test holds each of these wherever one can.

- **Numbers and bytes have types.** A handle, an error, a status and an address each
  have their own. Records and file headers have one typed interface that knows their
  layout, and nobody reads bytes at an offset that they worked out by hand. What a
  program sends becomes one of these at the door.
- **Data is copied once at most.** A small record from a program is copied once and then
  checked, because the program could change it in between.
- **Nobody trusts a program file.** Reading one ends with an answer, whatever is in it,
  and with a limit on its memory and on the length of each list.
- **Each function that we export has been asked about on real Windows.** A test fails
  if one hasn't.
- **Each difference on purpose is on one page,** [docs/windows.md](docs/windows.md),
  with its reason. So is what nobody has asked yet. Any other difference is a mistake.
- **What Linux programs pay for Windows is measured.** A test counts it.
- **Carrick's limits hold here too.** A kernel stack uses 12 of its 16 KiB at most. After
  2,000 rounds of a workload the kernel has as much in use as after 1,000. Nobody keeps
  the kernel's lock for more than 6,000 steps, because all others wait for it. Not each
  of these has a test in this repository yet.

## Not decided yet

- How fast it has to be. Carrick's limit compares with Docker on Linux, and there is
  none for Windows yet.
- Windows on arm64, and older or newer versions of Windows as the judge.
- Windows with a screen, a sound or a printer.

## Status

This is an experiment. Most programs from elsewhere don't run. It's not ready for
production, and it's no security boundary.
