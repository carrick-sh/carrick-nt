# AGENTS.md: carrick-nt

Rules for everybody who works here, people and agents. [CHARTER.md](CHARTER.md) is the
scope.

[Carrick's AGENTS.md](https://github.com/carrick-sh/carrick/blob/main/AGENTS.md) holds
here too: read it first. The second section has its rules in short, so that nobody works
without them. If the two differ there, Carrick's file wins. The other sections are about
this repository, and only this file has them. Three things of Carrick's don't exist here:
batches, the tiers of checks, and `scripts/ask-linux.sh`.

## Clean room, for Windows

- **Never read another implementation of Windows:** Wine, ReactOS or any other. No
  source, no design, no tests, and no citing them.
- **Never read Microsoft's code:** nothing leaked, decompiled or disassembled.
- **No GPL, LGPL or other copyleft source,** as in Carrick. Check a licence before
  reading outside code.
- **What Windows does is learned in two ways:** from public documentation, such as
  Microsoft Learn and published specifications, and by asking real Windows from
  outside.
- **The lists of imports and exports in a program file of Microsoft's may be read.** Its
  code may not.
- **No file of Microsoft's** goes into this repository, into a test or into anything
  that we ship. An image may have Microsoft's runtime libraries for C and C++, and
  whoever builds it puts them in (charter, point 4; owner, 2026-12-29).
- **Node's official `node.exe` may be run, but only inside Carrick,** by the builder of
  the Windows part, on a disposable machine. It comes from nodejs.org, and its checksum
  is compared before a run. It goes into no repository and no test, and nobody takes it
  apart (owner, 2026-12-29).
- **Any other Windows program that we download** isn't run before the owner has said yes
  to it. No downloaded program goes into a recording.
- **As few functions as we can.** Before you write one, name the program on our way
  that calls it. Microsoft's runtime libraries for C and C++ come with the image, so
  we don't write them (charter, point 4).

## Carrick's rules, in short

- **One owner for every piece of state, and one waker for every wait.** "Not ready yet"
  is always a wait, never an error.
- **No shims, second paths, polling, or retries to hide a race.**
- **A plan before code** for a new way to wait, wake or lock, or a change to an
  existing one (owner, 2026-12-28). One page is enough: who owns the state, who
  wakes whom, and what can go wrong. Somebody else reads it first, and a loom
  model comes before the kernel's code. A mend that leaves the rule as it is needs
  only its test. The plan replaces no test and no review.
- **A test fails before its fix and passes after,** on the real entry point. A mistake
  that it must notice stays in the tree as a planted one (`scripts/mistakes.sh`).
- **A flaky test is a defect.** Find the cause and file an issue. Never run it again
  until it's green, and never weaken a test, a lint or a count to get past it.
- **No test depends on luck.** It makes the situation that it checks happen. A new or
  changed test that needs two things to meet passes 10 times beside 16 busy processes
  before its review.
- **Prove every claim.** Give the command, the commit and the output. If you didn't run
  it, say so.
- **Types, not bare numbers or byte arrays,** in every signature and field. Nobody reads
  bytes at an offset worked out by hand.
- **Data is copied once at most.** A small record from a program is copied once and then
  checked, because the program could change it in between.
- **No counts by hand in a document.** A number that every change moves comes from a
  test or stays out.
- **No speed-up without a measurement that asks for it,** and a trace of the running
  program that shows where the time goes. Every trace ends by itself. Its script and
  output go into the issue or pull request.
- **The pull request of a new test says how long the test takes.**
- **The third mend of one rule is a decision first:** keep the rule, or change it.
- **A second review round that finds a new P0 means stop and redesign.**
- **Be honest about status.** This is an experiment.
- **This repository is public.** No local paths, machine names, keys or personal data.
  Write for people: what happened, and what it means.
- **A problem in something we depend on** goes to the director. Nobody reports it to its
  authors without the owner's yes.

## Asking real Windows

- **Real Windows makes the recordings, never a person.** A small program in
  `crates/carrick-conformance-nt/fixtures` asks about one subject, and its output from
  real Windows is kept in `tests/oracle/receipts/`.
- **The file that was recorded is the file that runs here.** `cargo xtask programs`
  builds it, and two builds give the same file. `programs/sums/` has its hash, and only
  that command writes it.
- **One run is no rule.** A line that isn't the same in each of twenty runs doesn't say
  what Windows does. Leave it out, or ask in another way.
- **Say what was seen, and what is only concluded from it.**
- **Export a function only once real Windows has been asked about it.** A test
  (`every_export_has_its_question`) holds this.
- **A difference on purpose goes into [docs/windows.md](docs/windows.md)** in the same
  change, with its reason. So does a choice that nobody has asked Windows about yet. An
  issue is no place for either to stay.

## Working with the core

- **Dependencies point from here to Carrick only.** All of Carrick's crates come from
  one commit, which `Cargo.toml` names.
- **If the core lacks something, don't build it here a second time,** and don't work
  around it. Write down the call that shows it, and give it to the director.
- **What goes into Carrick has neutral words and a reason of its own.** Nothing there
  says "Windows" or "NT". Nothing goes in for this repository before Carrick's slice 4
  has closed.

## Changes

- **Each change is a pull request, and starts as a draft.** It names its issue. Somebody
  who didn't write it reviews it before it lands, and an author's own agent never counts
  as the reviewer.
- **It lands once every check is green on GitHub and the review says so,** as a merge
  that keeps its commits. A stack lands from the bottom up.
- **Changes that need each other are a stack** of three layers at most, made with
  `gh stack`. Inside a stack you rebase, and never merge `main` in. A change that stands
  alone starts from `main`, and brings `main` in by merging.
- **Built files aren't in Git, only the hashes of the programs** in `programs/sums/`. Our
  libraries have none: they are what the sources make. Run `cargo xtask programs` after a
  clone, after another branch, and after a change to a source. Each layer that changes a
  program commits its new hash with it.
- **Before each push:** `cargo xtask programs --check`, `scripts/lint.sh`,
  `cargo test --workspace --locked --no-fail-fast`, and `scripts/mistakes.sh`.
- **Never force-push `main`.** Never use `git stash`, `git add -A` or `--no-verify`.
- Commits follow `type(scope): subject`, with a body that says why, what and how it was
  checked.

**Keeping this true:** a decision of the owner that changes the scope or a rule changes
the charter or this file on the same day, with its date. A rule that every builder must
follow stands here, not in a message to one of them.
