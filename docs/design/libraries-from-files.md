# How a program would load a library from a file

A plan, from 2026-12-29. **What is built:** the host reads the files that a program names and looks through them (`carrick-nt/src/layout.rs`). Since 2 January 2027 it doesn't lay them out any more: each program's first thread reads them from its drive and does that itself (`carrick-ntdll/src/libraries/program.rs`), whoever has started it. Where it says below that the host lays something out, it means that thread. Which files those are, and their order, is in `carrick-pe-loader/src/needs.rs`, without anything of a host. Their entry
points and the functions of their `.tls` lists are called (`carrick-ntdll/src/own_data.rs`), and each thread has the data of each file. The other parts are plans. What Windows does is from its recordings (`entry_points.json`) or from Microsoft's pages, listed at the end.
Where neither has the answer, it says that nobody has asked.

**Who needs it.** Every program that isn't built in one piece. An ordinary Rust or C++ program names `vcruntime140.dll` and `ucrtbase.dll`, and the image
has them (charter, point 4). Chrome comes with `libEGL.dll`, `libGLESv2.dll` and others in its own folder. Go's programs need none of it.

**No file of Microsoft's comes from us.** Whoever builds an image gets them and puts them in (charter, point 4).

## In two steps

1. **Libraries that a file names in its list of imports.** They are all known before the program starts. The host lays them out, as it does today with
   the program and our four libraries. Nothing changes in our kernel, and nobody waits for anybody.
2. **`LoadLibrary` while the program runs.** One thread runs a library's start function, and others have to wait for that. This is a new wait, so it gets a
   plan of its own before any code, and only once a program on our way calls it for a library that isn't there from the start.

The first step is enough for Rust and C++ programs. Whether Chrome names its own libraries in its lists or loads them while it runs, I haven't looked.

## Which file wins

For a name without a folder, the first one that has it:

1. **Ours:** `ntdll`, `kernel32`, `kernelbase`, `bcryptprimitives`, and each set of functions (`api-ms-win-…`) that we have. No file can take their place,
   neither in the program's folder nor in the image. Windows has the same two rules, as "Known DLLs" and "API sets".
2. **`ucrtbase.dll` only from `C:\Windows\System32` in the image.** The sets for C, `api-ms-win-crt-…`, all mean this file. One beside the program doesn't count, as on Windows
   (`entry_points.json`). If the image has none, the program doesn't start, and the error says so.
3. A library with this name that is there already, whatever folder it's from.
4. The folder of the program. Windows takes `vcruntime140.dll` and `version.dll` from there (`entry_points.json`). It may have more names that it always takes from its own folder, and nobody has asked about those.
5. `C:\Windows\System32` in the image, where Windows keeps its libraries.

Windows looks in four more places: a folder for 16 bits, `C:\Windows`, the current folder, and those in `PATH`. We leave them out until a program needs
one, and `docs/windows.md` says so. Large and small letters are the same. A library that names others looks for them in the same way, and never in its own
folder first.

**If nobody has it,** the program doesn't start, and the error has the name of the library and of the first function wanted. So it is today. It also says
which file wanted it.

## What is shared, and what isn't

- **The bytes** lie once in the file that all launches of a program share. Each process gets a copy of them in its own memory, as today. The core can already
  let processes share a file's pages until one of them writes (`Mapped::Private`). For that each part has to begin on a page of the file, and the kernel has
  to map instead of copying. We do it when a trace shows that the copy costs something, and a large library such as Chrome's will be the first.
- **A library's data** belongs to one process. A part of a file that says it's the same for all processes (`IMAGE_SCN_MEM_SHARED`) is refused.
- **Its place** is chosen when the program is laid out, and is the same in each launch. So addresses are put right once, on the host. That's why a library that can only lie at its own place is refused.

## A damaged file

The same reader looks at it that looks at programs (`carrick-pe-loader`), with the same tests in which every byte is changed. All files are read before the first one
is laid out. So a damaged one means that the program doesn't start, and the error has the file's name and what is wrong. Nothing of it is in any memory. A file can't
change between the look and the use, because the host has its own copy by then.

`LoadLibrary` in the second step gives null instead, and leaves nothing behind. The error is 126 if a file isn't there, 127 if a function isn't, 193 for any damage, and 1114 if the library says no or fails.

## Its start and its end

- **Start.** After the first thread's data is there and before the program's own first instruction, that thread calls each library's entry point with
  `DLL_PROCESS_ATTACH`, those that a library names before the library itself. If two name each other, each is still called once, and if the program names only one of them, that one comes last.
  A library's own `.tls` functions come right before its entry point. The program's own come after all libraries.
- **If one says no or fails at the start,** the program ends with 0xc0000142. The libraries after it hear nothing, and none hears of an end. A "no" to anything else counts for nothing.
- **A new thread** calls all of them with `DLL_THREAD_ATTACH` before its own function, and with `DLL_THREAD_DETACH` when it returns or calls `ExitThread`. A thread that is
  ended by another one doesn't.
- **At the end** (`ExitProcess`) all other threads go first. Then the last one calls each entry point with `DLL_PROCESS_DETACH`, in the reverse order of the start. The program's own `.tls` functions come last here too. `TerminateProcess` calls nobody.
- **If the program ends in the middle of its start,** only libraries that have come to the end of their own beginning hear of it, and the program's own list always (`ends_inside`). Our `ntdll` counts them in the first thread's turn.

Our `ntdll` does all of this already for the functions in a program's own `.tls` section (`own_data.rs`). The new part is a list of files instead of one.

`FreeLibrary` says yes and changes nothing, as today: a library that was there from the start stays to the end.

## One thread at a time

**It's built** (`crates/carrick-guest-nt/src/turns.rs`, `carrick-ntdll/src/own_data.rs`).
"Such a function" means both here: one in a `.tls` list, and the entry point of any library of the program.

A library may rely on being called by one thread at a time. Microsoft's "Dynamic-Link Library Best Practices" says that an entry point runs while a lock is held. On Windows the same lock holds for the functions in a program's `.tls` list. Before there was a lock, ours ran whenever a
thread came or went, also several at once. `one_at_a_time.exe` has asked Windows, 20 times for each word (`one_at_a_time.json`, and one recording for each word):

- **There is one lock for all beginnings and ends.** While a function hears that a thread begins or ends, no other thread's function runs, whichever of the two it's about. It's held at the program's start too: a function that starts a thread there and waits until it runs waits in vain. Nobody has asked the same for a thread's end.
- **`ExitProcess` waits for a function that runs in another thread.** That one comes to its end first, and then the functions hear of the program's end (`exits`). If it never does, or its thread is suspended, `ExitProcess` still waits after 30 seconds, and then our program gave up (`forever`, `suspended`).
- **If the function inside ends the program itself, that counts,** with its code, and the functions hear of the end once (`itself`).
- **If a function ends its own thread, Windows never gives the lock on.** The function hears once that its thread ends. After that one more thread was made, and within five seconds it neither began nor ended. The program's end still waited after 30 seconds (`leaves`). How a thread ends that was there before, nobody has asked.
- **Whoever makes or resumes a thread doesn't wait,** and neither do `GetModuleHandleW`, `LoadLibraryW` for a library that is there, or `GetProcAddress`, which was asked only for a name that the program's own file doesn't have. `LoadLibraryW` for a library that isn't there waits.

Two things we do otherwise, on purpose:

- **Ours gives the lock on when its owner's thread has ended,** as every mutex of ours. A program that does this stands still on Windows, so none can rely on it, and to keep the lock would need code of its own.
- **`LoadLibraryW` never waits.** For a library that isn't there the answer is the same, only sooner.

- **Who owns it.** Each program has one mutex for this, in our kernel, of the kind that programs can make themselves. There is no new kind of wait. **It's made with the process, before the first thread.** If there is no memory for it, the program doesn't start. To take it needs no
  memory: its entry in the owner's list is there already, and whoever waits has a place in the line on its own stack. So no thread's beginning or end can fail for want of memory.
- **Who takes it.** A thread, before it calls the functions for its own beginning or its own end, and it keeps it until the last of them has come back. `ExitProcess` takes it **first**. Then it ends all other threads, and then it calls the functions. The program's first thread takes it before the first function.
- **Whether to take it is decided once,** by whoever takes it, before the first call. Whoever took it lets it go, whatever the list says by then: the list lies in the program's memory, and a function can change it. An empty list counts as none.
- **Who wakes whom.** Whoever lets it go gives it to the next one in line, in the same hold. If its owner ends while it has it, our kernel gives it on, as it does with every mutex. The next one then hears `STATUS_ABANDONED_WAIT_0`. **That means "you have it", and is never an error.**
- **Who never takes it.** A program without any such function. None of the Go programs that we've built has a `.tls` section, so their threads and their end cost nothing more. With such functions it is two calls of the kernel more when a thread begins, two when it ends, and one at the program's end.
- **What a program can do to it.** It has no handle and no name, and no function of ours gives it to a program. But a program can make our kernel's calls itself, and then it can take it, keep it, or let it go too early. That harms only itself, and our kernel must not take it for a mistake of its own.
- **What our `ntdll` does if the kernel says no.** It goes on, and never tries again. There are two such answers. Whoever has taken the mutex 2,147,483,648 times and never let it go hears that this is too often
  (`STATUS_MUTANT_LIMIT_EXCEEDED`). It has its turn anyway, and lets go one time less. Whoever lets go a mutex that isn't its own hears `STATUS_MUTANT_NOT_OWNED`. The program has let it go itself then, and nothing is left to do.

What can happen:

| What | What follows |
|---|---|
| Two threads come at once | The first has it, and the other one gets it from that one |
| A function makes a thread, or waits for one to run or to end | Both stand still for good, as Microsoft's page warns. Whoever runs the program can end it |
| A function ends its own thread | It has the mutex already and takes it a second time, so it doesn't wait for itself. Our kernel gives it on when the thread has gone, and the next one hears that its owner has ended. Windows doesn't give it on (`leaves`), and we do on purpose |
| A function leaves with a jump and doesn't come back | Its thread keeps the mutex until it ends |
| A function fails | The exception stays inside, and only the rest of its own list hears nothing. Everything else goes on: the entry point of its file, all other files, the thread or the program, and its thread lets the mutex go like any other. As on Windows (`fails_inside`, `ends_below`, `end_asks-crashes`). So no exception leaves the mutex with a thread that goes on |
| An entry point fails | As the program starts, it ends with 0xc0000142, and as a thread or the program ends, with the exception's code (`entry_points`, `fails_inside`). As a thread begins, the program's filter is asked. If that takes it, the function goes on, still in its turn |
| A function ends its thread while that ends | All hear of the end once more, from the first on (`ends_inside-ends`). The thread says only once that it's done |
| A function ends the program | It has the mutex. All other threads go, also those in the line, and each function hears of the end once. |
| Two threads call `ExitProcess` | The first one in the line ends the other one with all others, and its code counts |
| `ExitProcess` while another thread is inside | It waits in the line until that function has come to its end. Only then are the others ended. Windows does so (`exits`) |
| Meanwhile the function inside ends the program too | It has the mutex, so it's the one that ends the program, and with its code. The one in the line goes with all others. As on Windows (`itself`) |
| The function inside never comes back | `ExitProcess` waits for good, as on Windows (`forever`), and so does each thread that begins or ends. The machine can still end the program |
| The thread inside is suspended | The same, until somebody lets it go on. As on Windows (`suspended`) |
| `TerminateProcess`, an exception that nobody takes, or the end of the container | Nobody takes the mutex and no function is called, as today |
| A thread is ended while it waits in the line | It leaves the line, as with every mutex |
| A thread is ended just after the mutex was given to it | It's still in our kernel. It writes the mutex into its own list first and then goes through that list, so the mutex is given on |
| `TerminateThread` | We don't have it. Whoever builds it asks Windows first whether the lock stays taken |

**A test in the kernel comes before the code,** and it's there: `whoever_ends_a_program_gets_its_turn` in `mutexes/tests.rs`. Two threads come for their turn and two more want to end the program. Whoever has its turn comes back, or ends its own thread or the
program in the middle. The test goes through every order of these steps on the kernel's own mutex. A function that fails is no step of its own: its thread lets the mutex go as if it had come back. After each step it also ends the whole program from outside, once with whoever has its turn as the last one, and once as the first one. One thread has its turn at most, whoever ends the program gets it and still has it when all others have been
ended, and nothing is left behind.

**Who is the last thread?** A library's entry point hears that the program ends also if nobody calls `ExitProcess` and the last thread just returns (`entry_points.json`). A program's own `.tls` functions don't. So a thread that ends has to know whether it's the last one, and
two that end at once must not both say yes, or both no. **Our kernel owns the answer: a count of the program's threads that haven't said yet that they are done.**

- **A thread counts from the hold in which it comes,** before it has begun, and also if it was made suspended and never begins. While it's there, nobody is the last one. The program goes on as well, as on Windows.
- **It's done once it says so, in its turn.** That comes after its functions have heard of its end, and before it lets the mutex go. The kernel takes one off the count and says in the same hold whether that was the last one. Each thread says it once, and our `ntdll` says it only while the thread has the mutex.
- **"You are the last one" stays true.** Only a thread can make another one. If the count is at 0, no thread is left that could, but the one that has just heard it. That one tells the kernel that the program is ending, as `ExitProcess` does, before it calls anything. From then on nobody gets a new thread, not even that one.
- **Then that thread calls the entry points of the libraries for the program's end,** and no list, still in its turn, and ends the program with its own code.
- **If a function fails as the thread ends,** the thread says that it's done all the same.

`one_thread_is_the_last` in `threads/tests.rs` goes through every order in which up to four threads come and go, with some that are made in the middle and some that never begin. Exactly one is the last, and nobody comes after it. `a_thread_that_has_not_begun_is_not_forgotten` asks it of a real program.

**What nobody has asked Windows:** which thread's turn comes first if several wait. Ours goes by the order in which they came. No recording has a program in which a library's entry point stands still, and not a function in a `.tls` list. We take the lock to be the same, because
Microsoft's page speaks of entry points.

Other tests: `one_at_a_time.exe` against its recordings, but for `leaves`, where the test expects our answer and names the difference, and a program with such functions that makes and ends threads for 2,000 rounds, after which our kernel has as much in use as after 1,000.

Planted mistakes: nobody takes the mutex, so the program's end doesn't wait either; nobody lets it go; it stays with a thread that has ended itself; a mutex whose owner has ended counts as an error; an exception leaves a thread's end or the program's; a list that fails at a beginning ends the program; a library that hasn't begun hears of the end; the lists hear of the program's end when nobody is left.

Two more can't be planted. That the list is asked a second time would be a mistake in our `ntdll`, and that one is kept as it's built. `a_thread_that_runs_has_no_turn` has a function that empties the list, and fails then. That the first thread which needs the mutex makes it can't be written:
a process has its mutex as a field that is never empty.

## The data of each thread

Each file with a `.tls` section gets a number, and each thread has a list with the place of its data for each number. In the first step all files are known before the first thread, so the room for a thread's data is known as well. It lies above its stack, as now.

In the second step a library comes when threads are there already, and each of them needs a longer list. Who writes it, and when, is the hardest part of that plan.

## Limits

| What | Limit | Why |
|---|---|---|
| All of a program's files together | 16 GiB for a machine, as now | the core's room for them |
| One file in memory | 128 MiB, and as much for all of a program's files together | the host has them all in its memory while it lays them out. Chrome's largest library is longer, so this has to change first |
| Functions that one file names | 4,096, and as many for all of a program's files together | |
| Libraries of one program | 256 | somebody else's file must not make the host work without end |
| The list of parts for one launch | 1 MiB, as now | the kernel's room for a launch |

A program with too many of something doesn't start and hears which limit it was. That also holds for a library that names others in a circle: each name is looked up once.

## What the core has for it, and what it lacks

- **The first step needs nothing new.** Files of a launch, private pages and their rights are there.
- **The second step** needs a thread that waits until another one has finished. One of our mutexes can do that, and it's
  there. A thread that is ended in the middle is the case to think about.

## The functions that Microsoft's libraries name

`ucrtbase.dll` stands between a program and `kernel32`, and names functions of its own. Each name has to be there before a program starts (charter, point 7), and that stays so
(decided on 2026-12-29).

**`ucrtbase.dll` is counted.** On 2026-12-29 somebody read the names out of the file on our own Windows machine, version 10.0.26100.33438. Only the names left that machine. There are 143 functions in
29 sets such as `api-ms-win-core-file-l1-1-0.dll`:

- 77 are written, on `main` or on a branch that is on its way there. 66 are missing.
- `node.exe` or `chrome-headless-shell.exe` name all but 8 of the missing ones themselves. So we need those on our way anyway.
- On top come only `Beep`, `CreatePipe`, `GetConsoleCP`, `GetDiskFreeSpaceW`, `GetLogicalDrives`, `InterlockedFlushSList`, `PeekConsoleInputA` and `SetLocalTime`. `CreatePipe` is there by now, since Go calls it.

**`vcruntime140.dll`, `vcruntime140_1.dll` and `msvcp140.dll` aren't counted,** because that machine doesn't have them. Whoever builds the first image with them counts them then.

**A function that is there only because `ucrtbase.dll` names it,** and that no program on our way calls, may be the smallest honest thing: it refuses with the error that its page on Microsoft Learn gives for
"not possible". It never says that something has worked if nothing has. `docs/windows.md` lists each of them.

## What real Windows was asked

Each question got two or three small libraries of our own beside a program of our own, so no file of Microsoft's has a part in it. The program
`entry_points` asked all of them, and its recording has the answers. It makes the libraries itself, so our tool still copies only one file.

1. The order of all entry points at the start and at the end, with a library that two others name, and with two that name each other.
2. What a start function's "no" does, and an exception in one.
3. The order of `.tls` functions and the entry point, and what a new thread and a last thread call.
4. Which file wins: the same name in the program's folder and in `System32`, and a file with the name `kernel32.dll` or `ucrtbase.dll` in the program's folder.
5. How the program ends if a library, or one function in it, is missing or damaged.

## Tests when it's built

Each question becomes a program with its recording. Planted mistakes: the image wins over the program's folder, a file takes the place of `kernel32`, a library is called before the one that it names, a
library is called twice, a thread's data has another file's number, and a damaged library is found only after the program has started.

## Where Windows' part is from

Microsoft Learn: "Dynamic-link library search order", "DllMain entry point", "Dynamic-Link Library Best Practices", "LoadLibraryExW function", "FreeLibrary function", and "PE Format".
