# How a program starts another one

A plan from 2026-12-29. It's built, but for programs from other files. What Windows does here is from Microsoft's pages, listed at the end, and where it says "to ask", those pages
leave it open.

**Who needs it.** Go's `os/exec`. The tests of Go's own `flag`, `sync`, `testing`, `os` and `runtime` start themselves once more, with other arguments, and look at how that
ends. `go test` and Node's test suite start each test as a program of its own.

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

A program's file has to be read, put in its place, and joined with our libraries. The host does all of this before the launch. The kernel gets a list of parts: which pages, with which rights, and
where in the image their bytes are.

**A program that starts itself once more gives that same list to the kernel.** That's all that Go's tests need. The host has put the list into the program's memory, where the program can read it. Our `kernel32` adds the one
part that is new, which has what the child is told, and hands both over. So there is one format, one reader and one loader for both ways, and no reader of program files in the kernel.

**Any other file the new program reads itself.** For that the host puts one more list into every program's memory (`BaseList`). It has our libraries, an empty place in the list of images, the heap, the two blocks, and a short stack,
and nothing of anybody's own file. The kernel can't tell it from any other list, and checks it in the same way.

1. The caller's `kernel32` finds the file, by its path or by the line, opens it so that nobody can write to it, and looks at its heads. Only what Windows says at this point is an error of the call.
2. It gives the kernel that list with the open handle. The new program gets a handle of its own for the same open, so a file that somebody puts under the same name meanwhile is another one. Its number is in a register of the
   first thread, and nowhere in memory.
3. The caller is back from its call as soon as the list is there.
4. The new program's `ntdll` believes nothing of the first look. It reads the heads again, puts each part into its place as it does for a library that comes late, joins it with our libraries, and closes the handle. Then it makes the stack that
   the file wants, goes there, gives the short one back, and calls the entry point. What is wrong becomes the program's end.

**Who owns its memory:** until the new process is in the container, the call does. Nobody can see it, and if the caller ends by then, it never was. From then on everything is the new program's own, and goes with it, also in the
middle of reading. It counts like any memory that a program takes.

### The kernel believes nothing of the list

The list comes out of a program's memory, so the program may have written anything there. These are the rules, and a list from the host goes the same way.

1. **It says only what a program may decide:** the parts, the path, the command line, the environment, the folder, and the numbers of the standard handles. Which image has the bytes of the parts, which container the child is in, what it may do and
   what its number is come from the caller's process. The list has no field for any of them, so nobody has to check one.
2. **Every byte may be wrong.** The reader refuses a list with too many parts, parts that overlap or aren't in rising order, an end behind every number, a place outside of a program's half, bytes behind the end of the file, and
   bytes that belong to no part. It does so before anybody can see the child, and never with a panic. The texts are for the child alone: the kernel never reads them. Where the first thread begins has to be in the program's half. If nothing is there, the child
   fails at its first instruction, as any program does that jumps there.
3. **The work has a limit.** A list has at most 4,096 parts, which is enough for 256 ordinary libraries, and is at most 1 MiB long with all that the child is told. Both are looked at first. The kernel then reads 64 parts at a time, and others get a turn in between.
4. **It's copied once, and then read.** Other threads of the caller can change their memory meanwhile, and that changes nothing in the copy. The copy counts for the caller's container, and goes back on every way out.

The list in the program's memory can only be read, and holds nothing but the places of its own image's parts. What the caller was told itself, such as its environment, isn't in it, and is in no page that two programs share.

## The steps

1. **The caller's `kernel32`** takes the program's name or finds it in the line, and looks whether that's its own file. It writes what the child is told into new memory of the caller's: path, command line,
   environment, current folder, and the three standard handles. One piece of code writes this here and on the host.
2. **The kernel** copies the list once and checks it.
3. **It makes the child:** a process with an empty memory, a thread, and a list of handles. Whatever can fail comes first, and until the next step nobody can see the child.
4. **In one hold** the child is in the container, unless the container or the caller is ending. Nobody in the calling program knows of it yet, but two places among the caller's handles are promised. A promised place has no number yet: it only counts, so that the last free ones are nobody else's.
5. **The child's thread loads it,** as after a launch. **The caller waits until that is over,** so it can hear that there was no memory for it. It holds no lock then, and can be stopped, asked and ended as in any other wait.
   Windows doesn't promise this wait: there the call "returns before the process has finished initialization", and a missing library shows only in the exit code. Here a program whose libraries are missing was refused by the host long before.
6. **Then the caller gets its handles.** Nothing can fail there any more, because the places were promised. If the load went wrong, it gets the error instead, and the promise is over. So no other thread of the caller ever sees a handle of a child that never ran.

## Who owns what

- **A process has an object that others can wait for,** as a thread has one today, of the same kind. It is set once, when the last thread has gone, and has the exit code from then on. It lives as long
  as somebody has a handle of it, also after the process.
- **Its first thread is over at the same moment.** Windows doesn't promise that. When a wait for a program was over there, its first thread often wasn't yet, and in one of 20 runs that
  one's code was still 259 (an earlier `child_rules.exe`). So no program may count on it, and whoever needs the thread waits for it too.
- **Each process has its own handles.** A handle has one new mark: "it can be inherited". The child gets those that are marked, with the same numbers, and they are marked there too. If the caller gives a list,
  only those in it go along. One in the list that isn't marked is refused with error 87, and so is a list without "handles are inherited" (`child_rules.json`). For each of them it's one more handle of the same thing. So a pipe ends only when both have closed it.
- **A handle says what may be done with it,** at least whether it may end its program. One that `OpenProcess` gave only for looking can't, error 5. The one from `CreateProcessW` can. Whatever else one can do with a program, each of them allows.
- **The three standard handles** are numbers that the child is told. If the thing itself doesn't go along because it isn't marked, the number is still the same, and a write to it fails. If nothing is inherited at all, it's told that it has none.
- **The child's memory** is its own from the first page. Nothing is shared or copied, unlike with `fork`.
- **A child belongs to nobody.** It goes on when its parent ends, as on Windows, also if that happens while the parent waits for the load. Only when the *first* program of a launch ends do all others end too. That's the core's rule for each
  container. Whether a container on Windows does the same: to ask.

## Who waits, and who wakes

There is no new kind of wait and no new lock.

| Who waits | For what | Who wakes them |
|---|---|---|
| The caller of `CreateProcessW` | the child has loaded, or can't | the core (`Process::loaded_or_gone`) |
| Whoever waits for a process | its object | the last thread of that process on its way out |

**What can go wrong:**

- *The caller is ended while it waits.* The child is there and goes on. Nobody has a handle of it. The promise goes with the caller's own list, because here a thread is only ended with its program.
- *Other threads take all places meanwhile.* They can't have the last two: these are promised.
- *Two programs have the same number for a handle.* A new program gets its maker's numbers, so that is the rule. A call that a pipe is busy with knows its program too. Otherwise a program that closes its own handle would wait for the other one's call.
- *Two programs want a mutex with one name.* The names belong to all programs of the container together, and a name goes with the last handle of either.
- *The child is ended before it has loaded.* The core says "killed" to the wait, and the caller gets an error.
- *Two programs end each other in the same moment.* Ending somebody only tells them, and waits for nobody.
- *The child's object is set before its handles are closed.* Then whoever hears of the end could still find a pipe open. So the handles go first. On Windows it was so for each of 200 programs in 20 runs, also with threads that slept and with an end from outside (`child_rules.json`).
- *Memory runs out in the middle.* Until step 4 everything goes back by itself. After it, the child ends as any program does, and the caller hears that there was no memory.
- *A program that starts itself without end.* It counts for the machine's memory like any other. A limit for how many there may be is a limit for the container, which the core doesn't have yet.

## What the core has for it

One function (`Cx::launch_inside`), and nothing in it is about Windows: **a running program makes a new process that begins with an empty memory and loads its program like one that the embedder has launched, in the
maker's container.**

## What is left

Other programs of the image, once a program on our way starts one, and `OpenProcess` for another program's number.

## What real Windows has answered

`child_rules.exe` starts itself again and again. It has asked these, 20 runs, all alike (`child_rules.json`):

1. **The code.** 259 while the program runs, and also after its end if it ended with 259. Only the wait tells the two apart. `TerminateProcess` for one that has ended is refused with error 5, and its code stays. Another handle of the
   same program knows the code too, also when the first one is closed.
2. **Which handles the child has.** As above.
3. **The pipe's end.** It's there as soon as the wait for the program is over, and nothing that the program wrote is lost.
4. **A child that outlives its parent.** It goes on, whether its parent ended by itself or was ended.

`start_rules.exe` has asked about the errors for a wrong name, folder, environment and list of attributes, about how long a command line can be, and about `GetProcessTimes` (`start_rules.json`). `start_files.exe` has asked about files that are no programs: Windows starts nothing and sets no error, and ours says 193 (`docs/windows.md`).

`child_lists.exe` has asked about odd lists of handles, and which standard handles a new program finds (`child_lists.json`). A list that names a handle twice is refused with error 87, and so is one with a closed handle, with the program itself or with its thread. Null in a list means nothing. Ours says the same.

Nobody has asked these yet:

1. A name with a space and without quotes in the command line, which Windows tries in several ways. Nobody on our way leaves the name out.
2. What becomes of the others when the first program of a container ends.

## Where the tests are

`children.rs` has the kernel's side: a damaged list, a program that can't load, a caller that is ended while it waits, handles with the same number, and what is left after 4,000 programs. `go.rs` starts Go's
programs from Go's own `os/exec`, and `windows.rs` compares with the recordings. The planted mistakes are in `src/mistakes/` of the kernel's crate.

## Where Windows' part is from

Microsoft Learn: "CreateProcessW function", "Creating Processes", "Inheritance (Processes and Threads)", "UpdateProcThreadAttribute function", "STARTUPINFOW structure", "GetExitCodeProcess function", "TerminateProcess function",
"Terminating a Process", and "DuplicateHandle function". Go's part is from its sources (BSD licence), Go 1.27.5: `src/syscall/exec_windows.go`, `src/os/exec_windows.go`, `src/os/exec_posix.go`.
