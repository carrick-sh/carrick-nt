# How a program would start another one

A plan for reading, from 2026-12-29. Nothing of it is built. What Windows does here is from Microsoft's pages, listed at the end, and where it says "to ask", those pages
leave it open.

**Who needs it.** Go's `os/exec`. The tests of Go's own `flag`, `sync`, `testing`, `os` and `runtime` start themselves once more, with other arguments, and look at how that
ends. With `NUL` in place, `CreateProcessW` or `CreatePipe` is where `flag`, `sync`, `testing` and `os` stop now (Go 1.27.5). `go test` and Node's test suite start each test as a program of its own.

## What the program calls

Only what Go's `syscall` and `os` call (`exec_windows.go` in both):

| Function | What for |
|---|---|
| `CreateProcessW`, with `STARTUPINFOEXW` | starts it |
| `InitializeProcThreadAttributeList`, `UpdateProcThreadAttribute`, `DeleteProcThreadAttributeList` | which handles go along |
| `DuplicateHandle`, with "it can be inherited", and with only a source to close | makes those handles, and takes them back |
| `WaitForSingleObject`, `GetExitCodeProcess`, `GetProcessTimes` | `Wait` |
| `TerminateProcess` for another process | `Kill` |
| `OpenProcess` | `os.FindProcess` |

A flag, an attribute or a field that Go never uses is refused with an error. It's never ignored: a program that wants a limit for its child must not think that it has one.

## Who lays the new program out

A program's file has to be read, put in its place, and joined with our libraries. Today the host does all of this before the launch, and the kernel gets a list of parts.

**The host does it for the other programs too.** The files of a launch never change, so whoever gives them along says which of them are programs. The host lays each of those out once, and
puts its list beside it into the image. The kernel finds the list by the program's path, and loads it with the loader that it has. So there is still one loader and one format, and no
reader of program files in the kernel. The bytes of our libraries lie in the image once for all of them, because their places are always the same.

- **The program itself** can be started again from the first day. That's what Go's tests do.
- **A file that isn't one of those programs** gives error 193, "not a valid Win32 application". Is it another one when the file is damaged? To ask.
- **What it can't do:** start a file that a program has just written, as `go run` and `go build` need. There are no such files yet. When there are, somebody has to lay them out while
  the machine runs. That is the same question as `LoadLibrary` for a file (`libraries-from-files.md`, second step), and gets one answer for both.

## The steps

1. **The caller's `kernel32`** finds the program's name, in the first argument or in the command line. It writes what the child is told into the caller's own memory: path, command line,
   environment, current folder, and the three standard handles. It has the same form in which the host tells a first program.
2. **The kernel** copies that once and checks it, as it checks a launch from the host. A child may be told 1 MiB, as a launch may.
3. **It makes the child:** a process with an empty memory, a thread, and a list of handles. Whatever can fail comes first, and until the next step nobody can see the child.
4. **In one hold** the child is in the container, unless the container or the caller is ending. Nobody in the calling program knows of it yet, but the places for the caller's two handles are taken.
5. **The child's thread loads it,** as after a launch. **The caller waits until that is over,** so it can hear that there was no memory for it. It holds no lock then, and can be stopped, asked and ended as in any other wait.
   Windows doesn't promise this wait: there the call "returns before the process has finished initialization", and a missing library shows only in the exit code. Here a program whose libraries are missing was refused by the host long before.
6. **Then the caller gets its handles.** Nothing can fail there any more. If the load went wrong, the caller also waits until the child has gone, so its files and its memory are back. Then it gets the error, and the two places are
   free again. So no other thread of the caller ever sees a handle of a child that never ran.

## Who owns what

- **A process has an object that others can wait for,** as a thread has one today, of the same kind. It is set once, when the last thread has gone, and has the exit code from then on. It lives as long
  as somebody has a handle of it, also after the process.
- **Its first thread is over at the same moment.** Windows doesn't promise that. When a wait for a program was over there, its first thread often wasn't yet, and in one of 20 runs that
  one's code was still 259 (an earlier `child_rules.exe`). So no program may count on it, and whoever needs the thread waits for it too.
- **Each process has its own handles.** A handle has one new mark: "it can be inherited". The child gets those that are marked, with the same numbers, and they are marked there too. If the caller gives a list,
  only those in it go along. One in the list that isn't marked is refused with error 87, and so is a list without "handles are inherited" (`child_rules.json`). For each of them it's one more handle of the same thing. So a pipe ends only when both have closed it.
- **A handle says what may be done with it,** at least whether it may end its program. One that `OpenProcess` gave only for looking can't, error 5. The one from `CreateProcessW` can. Until now all of our handles allow the same.
- **The three standard handles** are numbers that the child is told. If the thing itself doesn't go along because it isn't marked, the number is still the same, and a write to it fails. If nothing is inherited at all, it's told another number.
- **The child's memory** is its own from the first page. Nothing is shared or copied, unlike with `fork`.
- **A child belongs to nobody.** It goes on when its parent ends, as on Windows, also if that happens while the parent waits for the load. Only when the *first* program of a launch ends do all others end too. That's the core's rule for each
  container. Whether a container on Windows does the same: to ask.

## Who waits, and who wakes

There is no new kind of wait and no new lock.

| Who waits | For what | Who wakes them |
|---|---|---|
| The caller of `CreateProcessW` | the child has loaded, or can't | the core, which has this wait already (`Process::loaded`) |
| Whoever waits for a process | its object | the last thread of that process on its way out |

**What can go wrong:**

- *The caller is ended while it waits.* The child is there and goes on. Nobody has a handle of it. The two places go with the caller's own list, because here a thread is only ended with its program.
- *Another thread closes one of the two places, or uses it.* It's nobody's handle yet, so that thread hears error 6.
- *The child is ended before it has loaded.* The core says "killed" to the wait, and the caller gets an error.
- *Two programs end each other in the same moment.* Ending somebody only tells them, and waits for nobody.
- *The child's object is set before its handles are closed.* Then whoever hears of the end could still find a pipe open. So the handles go first. On Windows it was so for each of 200 programs in 20 runs, also with threads that slept and with an end from outside (`child_rules.json`).
- *Memory runs out in the middle.* Until step 4 everything goes back by itself. After it, the child ends as any program does, and the caller hears that there was no memory.
- *A program that starts itself without end.* It counts for the machine's memory like any other. A limit for how many there may be is a limit for the container, which the core doesn't have yet.

## What the core would need

One function, and nothing in it is about Windows: **a running program makes a new process that begins with an empty memory and loads its program like one that the embedder has launched, in the
maker's container.** Today only the embedder can launch, and it always gets a new container. A program can only begin as a copy of its maker.

All parts are there: the first step of a thread that loads, the wait for it, and a place in the container, which a copy takes in one hold too. The first program that needs it is Go's `flag.test`.

Linux could start `posix_spawn`'s child like this one day. I don't claim that it needs it.

## In which order

1. The object for a process, and `OpenProcess`, `GetExitCodeProcess` and `GetProcessTimes` for a program's own process. This needs nothing of the core.
2. The mark on a handle, and `DuplicateHandle` with it.
3. The core's function, by whoever the director names.
4. `CreateProcessW` for the program itself. Then Go's `flag` has to pass.
5. Other programs of the image.

`CreatePipe` comes on its own. It waits for the core's change of pipes, and most of Go's tests that start a child read its output through one.

## What real Windows has to answer first

`child_rules.exe` starts itself again and again. It has asked these, 20 runs, all alike (`child_rules.json`):

1. **The code.** 259 while the program runs, and also after its end if it ended with 259. Only the wait tells the two apart. `TerminateProcess` for one that has ended is refused with error 5, and its code stays. Another handle of the
   same program knows the code too, also when the first one is closed.
2. **Which handles the child has.** As above.
3. **The pipe's end.** It's there as soon as the wait for the program is over, and nothing that the program wrote is lost.
4. **A child that outlives its parent.** It goes on, whether its parent ended by itself or was ended.

Nobody has asked these yet:

1. The errors for a file that isn't there, one that's no program, an empty one, a folder, and a name without `.exe`.
2. A name with a space and without quotes in the command line, which Windows tries in several ways.
3. The current folder and the environment, given and not given, and one that isn't in order.
4. What becomes of the others when the first program of a container ends.
5. `GetProcessTimes`: which times there are while a program runs, and which after its end.

## Tests when it's built

Each question becomes a comparison with its recording. Go's own `flag.test` runs as built from Go's sources. Planted mistakes: every handle goes along, whatever the list says; an inherited handle closes the parent's; the
object is set before the last thread has gone; a program that can't load leaves a handle; the caller doesn't wait for the load; the child has its parent's environment although it was given another. After
2,000 children the kernel has as much in use as after 1,000.

## Where Windows' part is from

Microsoft Learn: "CreateProcessW function", "Creating Processes", "Inheritance (Processes and Threads)", "UpdateProcThreadAttribute function", "STARTUPINFOW structure", "GetExitCodeProcess function", "TerminateProcess function",
"Terminating a Process", and "DuplicateHandle function". Go's part is from its sources (BSD licence), Go 1.27.5: `src/syscall/exec_windows.go`, `src/os/exec_windows.go`, `src/os/exec_posix.go`.
