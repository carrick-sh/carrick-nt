# Where we differ from Windows

A program sees something else here than on real Windows, and it's meant to be so. Each line has its reason. Whatever isn't on this page and still differs is a mistake.

## Exceptions
- **A list of vectored handlers has room for 4,096.** The same holds for continue handlers. Our kernel keeps both lists in its own memory, so there is a limit, and the number is our own. Microsoft's pages name none. A program that wants one more gets null instead of a handle.
- **The search for a handler ends after about four million steps.** A step is a handler, a frame, or one unwind code. A full stack of 8 MiB with the smallest frames needs a quarter of that. Otherwise a program with damaged unwind data, or with a handler that puts in a new one each time, would never end. The program then ends with the exception's own code. A program file can ask for a larger stack. If that is full of small frames, the search can end early with nothing damaged.
- **An epilogue has sixteen pops at most.** There are no more registers. Whatever pops more is a part of the function's body for us, and its handler is asked.
- **The upper halves of the vector registers lie in a place of our own.** `CONTEXT` has no room for them. Our kernel writes them beside it and takes them back from there. Real Windows has a form of its own for them, which programs can ask for. We don't have that yet.
- **A stack that is used up is an ordinary bad address.** Windows has a code for it, `0xc00000fd`, and leaves the handlers some room. Our stacks don't grow yet.
- **The second pass has the same limit on its steps.** Some frames have already heard then that the program leaves them, so there is no way back, and the program ends.
- **`RtlVirtualUnwind` doesn't say where on the stack each register was.** Whoever gives it a last argument finds nothing new there. Nobody has asked for it yet.
- **A division through `fs`, `gs` or an address of 32 bits is always one by 0.** Windows says if the result was too large instead. The CPU says the same for both, and our library doesn't work out such an address.
- **`int 0x29` needs room on the stack.** A program says with it that it's broken, and Windows ends it at once with `0xc0000409`. Here our `ntdll` does that, also in the middle of `ExitProcess`, and none of the program's handlers is asked (`exceptions-fastfail.json`). For our kernel it's a bad address, because the core under us doesn't say which interrupt it was. So if there is no room for that on the stack, the program ends with `0xc0000005`. The same goes for an `int 0x29` that nobody can read any more, because another thread has taken the page away: then it stays a bad address, and the handlers hear of it.
- **A program can't change its debug registers.** For a handler they are always 0, and what it writes there is gone. Windows gives them back at the next exception (`handler_rules.json`, "debug registers, off"). Our kernel would have to keep them for each thread and share them with a debugger, and we have neither yet.
- **After 256 exceptions, each one in place of the last, the program ends with `EXCEPTION_ACCESS_VIOLATION`.** This happens if a frame or the filter always says "go on" after an exception that is final. Windows ends with the same code (`handler_rules-final-frame-always.json`). The recording has only that code and the first exceptions. That each of them takes more of the stack there, until none is left, is what we conclude from it.
- **What `ContextFlags` leaves out stays as it was when the exception came.** Windows says the same of `rbx`. The registers that a function needn't keep, such as `rax`, may have something else there.
- **`CONTEXT` has 0 for `ds`, `es`, `fs` and `gs`,** for a handler, with `GetThreadContext` and with `RtlCaptureContext`. Windows has `0x2b`, `0x2b`, `0x53` and `0x2b` (`handler_edges.json`). For `RtlCaptureContext` it was asked only about `ds` and `gs`, and says `0x2b` for both (`rust_names.json`). In a program of 64 bits these numbers say nothing, and our kernel has 0 in the CPU for every program. If a program loads one of them itself, the context has that one.

## Threads
- **All of a stack is there from the first step.** Each of its pages comes with the first touch, so it costs no more memory than on Windows. `VirtualQuery` says so too: the lowest page of a stack is committed, and on Windows it's only reserved until the stack needs it (`memory_pages.json`). A program's file also says how much of the stack Windows should have ready (`SizeOfStackCommit`), and that has no effect here.
- **A program may have 64 MiB in memory at most**, its file and all that it keeps free for itself. A longer one is refused before it starts. No program has asked for more yet.
- **All programs that a machine has ever run have room for 16 GiB together.** Each takes as much as its file and our libraries are long, and 2 MiB at least. However often the same one is started, it counts once, with every command line and every environment: those go with each launch, and not into the file. Whoever lays a program out again (`Program::new`) makes another one. The kernel under us gives nothing back before the machine stops, so after about 8,000 different short ones no new one starts.
- **The first thread's stack may have 128 MiB at most.** A program whose file asks for more is refused before it starts. There has to be room for it before the next thing in memory.
- **The first thread's stack and block stay until the process ends**, even if that thread has gone before.
- **A program ends as soon as its last thread has.** Windows takes up to two and a half minutes for that (`returns.json`), and maybe waits for threads of its own. Its exit code is that of the thread which ended last, as Microsoft's page says and as Windows does too (`last_one.json`, `tls_rules-returns.json`). These three end with 0 there, minutes later, and with their own thread's code here: `returns.json` (7), `thread_rules-alone.json` (3) and `thread_rules-last.json` (5). `last_one.exe` first waits until it has only one thread, and its code counted in all 60 runs. Another program got both answers: 0 in 39 of 40 runs, and 5 in one (`last_thread.exe`). From all that we conclude that the 0 comes from a thread of Windows' own that ends last. Nobody has seen that thread, and it doesn't say why `tls_rules.exe` got its 5 in all 20 runs. A program with two libraries, which returned 8 after its other thread had returned 9, gave two answers as well: 8 in 18 of 20 runs, and 0 in two that took two and a half minutes (`entry_points.exe` at 4fc8cd9). `entry_points.exe` starts that one, and leaves the number out of what it writes, so no recording has it. Here nobody but the program's own threads can be the last (`last_one-before.json`), so it is always the 8. Go and Rust programs end with `ExitProcess`, and that code always counts.
- **A new thread's last error is 0.** On Windows it's 50, which something in Windows' own libraries must have left there (`thread_rules.json`).
- **Nobody can set a debug register of another thread** to anything but 0. `SetThreadContext` says then that nobody has written it. The reason is the same as for a handler, above.
- **Whoever asks for a thread's registers waits until it has a CPU, also if it's suspended.** Only the thread itself touches them. If it's in a call that takes long, such as the look at a large buffer before a write, the answer comes after that. With more busy threads than CPUs, that takes as long as the turns of the others: some 10 to 40 ms for each time a Go program stops a goroutine. The kernel under us can't let one go first yet.
- **Only programs, threads, events, timers and mutexes can be waited for.** A wait for an input or an output is refused. Windows lets a program wait for a console's input, and ours can't do that yet.
- **If an object is set at the very moment at which a wait's time is over, the time may win.** The object stays set, and the next wait finds it. Nobody can make that moment happen on real Windows, so no recording says what it does.
- **An event can't have a name.** Another program could find it by that, and here no program can find another one's objects yet.
- **The name of a mutex is known only inside of its process.** On Windows other programs find it too. A program here can't start another one yet, so nobody can see the difference. Before one can, the names move to something that all programs of a session share.
- **A thread can't wait until all of several objects are set**, and says that nobody has written it. For any of several, there can be eight at most, and Windows allows 64. The kernel under us can't do more yet.
- **If several objects are set while a thread waits for them, the one that was set first counts.** On Microsoft's page it's the first one in the list. If they are set before the wait begins, both say the first one in the list. No recording asks about the other case yet.
- **Every handle of an object can be waited for.** On Windows a handle can be without that right, and the error is 5 then (`waits_many.json`). Our handles have no rights yet.
- **A mutex goes to the thread that has waited longest,** in the same step in which its owner lets it go. Windows doesn't promise that: whether the one that lets go gets it back depends on who is faster. With three threads waiting, it got it back at once in 17 of 20 runs of an earlier `mutex_edges.exe`. The program no longer asks that, because no recording could hold two answers.
- **`SwitchToThread` always says that no other thread was ready.** Others do get their turn. Our kernel doesn't tell if there was one.
- **A program that writes into its block at `0x1480` by itself finds the value there, and not with `TlsGetValue`.** A value counts for `TlsGetValue` only if `TlsSetValue` has put it there since the slot was given out. That is how a new slot is empty for every thread without going through all of them. Programs built by Go do both with their own instructions.
- **A program that reads its block at `0x1480 + 8 * slot` by itself may find an old value.** If a slot was given back and given out again, `TlsGetValue` says 0 for it, and the old value still lies there until the thread sets a new one. A program that asks for its slots once and keeps them never sees that.
- **Whether a value is an old one is known by a number that begins again after 2^32 changes of a slot.** A thread that has kept a value from exactly that long ago would find it again.
- **`WaitOnAddress` watches 1, 2 or 4 bytes.** With 8 it says that nobody has written it (error 1), and Windows takes those too (`address_waits.json`). The kernel under us reads 4 bytes in one step and not 8. With two steps a wake could be lost. What Windows does with 8 bytes in other cases, nobody has asked yet.

## Memory
- **Committed pages can still be missing.** Windows says no at once if it hasn't enough memory for what a program commits. Here each page comes with its first touch, and if there is no memory for it then, the program ends. The kernel under us doesn't say yet how much is left.
- **A program can't give back a part of its file, nor a thread's stack.** `VirtualFree` says that nobody has written it, but for a whole file: that is refused as on Windows.
- **Only `MEM_RESERVE`, `MEM_COMMIT` and `MEM_TOP_DOWN` mean something for `VirtualAlloc`.** Some other bits are let through and do nothing, as on Windows (`memory_pages.json`). One of them is `MEM_WRITE_WATCH`: we have no `GetWriteWatch` that could say which pages were written. `MEM_RESET` and `MEM_RESET_UNDO` say that nobody has written them. `PAGE_NOCACHE` and `PAGE_WRITECOMBINE` are refused.
- **A new region has a high place, and the same one in each run.** It isn't always the highest that is free, because a small hole may be passed over. On Windows it's another place each time.

## Timers and clocks
- **A timer for a date doesn't follow the host's clock.** How long it is until then is worked out once, when the timer is set. If somebody changes the host's clock afterwards, the timer still comes after that time. On Windows it comes when the clock says so. The core under us tells only threads that the clock has changed, and no timers.
- **A timer never comes too early.** On Windows, two of 200 timers of 5 ms did, by the program's own counter. Exact timers and `Sleep` didn't. That is what one run of `timer_rules.exe early` said there. It changes from run to run, so there is no recording of it.
- **All timers are exact**, also those without `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`. Windows may bring the others up to a tick of its clock later.
- **There can be 1,024 timers in the whole machine.** They could all come at the same moment, and our kernel lets all who wait go before it does anything else. So there is a limit, and the number is our own. A program that wants one more hears `ERROR_NO_SYSTEM_RESOURCES`.
- **A timer can't have a name, and can't call a function of the program's.** For both it says that nobody has written it.
- **Nothing sleeps that a timer could wake up.** `SetWaitableTimer` then says yes, and its last error is `ERROR_NOT_SUPPORTED`, as Microsoft's page describes it for such a computer.
- **The machine is on UTC, and the zone is called `UTC`.** Whoever starts a machine can't say another zone yet. Windows has a longer name for each zone (`machine_says.json`). Go would look for that one in the registry, which isn't there, and knows ours at once.
- **Each look at a clock is a call of the kernel.** On Windows a program reads the time from a page. That costs time and changes no answer. Go reads that page by itself and doesn't run here yet.

## Libraries
- **All libraries are there from the program's first step, and stay to its end:** ours, and those that a file names in its list of imports. `LoadLibraryW` only looks for one, and `FreeLibrary` says yes and changes nothing. This way nobody loads anything while the program runs, and a program can't load a file yet that no list names. So `GetModuleHandleW` finds `bcryptprimitives.dll` at once. On Windows a program has to load it first (`more_answers.json`).
- **There are only five of ours: `ntdll.dll`, `kernel32.dll`, `kernelbase.dll`, `bcryptprimitives.dll` and `ws2_32.dll`.** Windows has many more. Whoever starts a program can bring others along (`Program::from_files`). For any other name a program hears that there is no such library.
- **Ours always win.** After them come the program's folder and then `C:\Windows\System32`, and nobody looks anywhere else. Windows also looks in `C:\Windows`, the current folder and those in `PATH` ("Dynamic-link library search order"). A file called `kernel32.dll` or `api-ms-win-…` is never used.
- **If a library is missing or damaged, the program isn't started.** Whoever wants to start it hears which file it is, what's wrong with it, and who wanted it. On Windows the program ends at once with a code (`entry_points.json`): `0xc0000135` without a library, `0xc0000139` without a function, `0xc0000020` for an empty file, `0xc000012f` for a text, and `0xc000007b` for one that is cut off or for another CPU.
- **Libraries hear of the program's start and end, and of each thread's,** in their entry points and in the functions of their `.tls` lists, in the same order as on Windows (`entry_points.json`). One that others name begins before them, and whatever ends is told the other way round. If one says no as the program starts, or has an exception that it doesn't take, the program ends with `0xc0000142`. One thread at a time is in such a function.
- **When the last thread of a program returns, that thread tells the entry points of the libraries that the program ends.** No function of a `.tls` list hears it, whether it's the program's or a library's. For the program's own list `tls_rules-returns.json` has it. There is no recording of who hears in a library, because Windows has two answers. We asked 20 times (`ends_inside.exe returns`), and each time a program was started up to 40 times until its own thread was the last one. Then the library's entry point heard that the program ends, and it ended with its number, as here. That came in 12 of 20 runs for a library with only an entry point, and in 7 of 20 for one with a `.tls` list too. In the other 8 and 13 the program's own thread was never the last: nobody heard of the program's end, and the program was still there after three seconds. Which other thread is there then, nobody knows.
- **If a library's entry point has an exception as the program ends, no frame around `ExitProcess` is asked,** nor the program's filter. The program ends with the exception's code, as on Windows. Whether Windows asks any of them nobody knows.
- **`ucrtbase.dll` has to lie in `C:\Windows\System32`.** One beside the program doesn't count, on Windows neither, and the same holds for `kernel32.dll` and for sets such as `api-ms-win-core-file-l1-1-0.dll` (`entry_points.json`). All sets that begin with `api-ms-win-crt-` mean `ucrtbase.dll` here. For every other name the program's own folder comes first. On Windows that is so for `vcruntime140.dll` and `version.dll`, and nobody has asked about the rest. There can be more names that Windows always takes from its own folder.
- **A library that can only lie at its own place is refused.** Its file says so, or has no list of relocations. A file without that list may have nothing in it that would change elsewhere, but nobody can tell.
- **A library with a part that all processes share is refused** (`IMAGE_SCN_MEM_SHARED`). Each process would have its own. The program's own file may have such a part, and nobody looks at that yet: each process has its own there too.
- **A library that names the program itself in its list is refused.** Nobody looks for functions in the program's file yet.
- **A function that a library sends on has to end in a library that some list of imports names.** Otherwise the program isn't started, and whoever wants to start it hears the function and the library. The same happens if it's sent on in a circle, or more than 16 times.
- **A library can offer 65,536 functions and as many names.** An exported name has the same limit as an imported one, 1,024 bytes.
- **A program may have 256 libraries, 64 MiB of files, 4,096 imports, and libraries with 131,072 exported functions and names.** All files of one program are counted together, without ours. What the program's own file exports doesn't count, because nobody looks for functions there. If two libraries name each other, each is there once.
- **`kernelbase.dll` has only what sleeps on an address.** On Windows it also has most of what `kernel32.dll` has, such as `HeapAlloc` (`rust_asks.json`). Here a program finds those only in `kernel32.dll`.
- **Three sets of functions have a name of their own,** and each means `kernelbase.dll`: `api-ms-win-core-synch-l1-2-0`, `api-ms-win-core-file-l1-1-0` and `api-ms-win-core-heap-l1-1-0`. The last number may be any, as on Windows (`rust_asks.json`). Windows has many more sets.
- **`GetProcAddress` finds a function only by its name.** A number is refused as on Windows where none has it (`library_names.json`). Our functions have other numbers than Windows' own, so none is right. For a library that the program has brought along, and for the program itself, it says that nobody has written it (error 1).
- **`GetProcAddress` doesn't go on to another library.** If a library only says that its function is one of another library's, that one isn't found. A file that names such a function in its list gets the right one.
- **A program whose file asks for a function of ours by its number can't start.** It hears which number of which library. On Windows `ws2_32.dll` has `accept` as number 1 and `WSAStartup` as 115, and ours would give another function without a word. A library that a program brings along has its own numbers, and a file can ask for those.
- **`RtlUnwindEx`, `RtlCaptureContext` and a few others have an address in `kernel32` only.** On Windows `ntdll` has them too, at the same address. Ours has them under names of its own, and `kernel32` jumps there.
- **`ws2_32.dll` has only `WSAStartup`.** There are no sockets yet. A program whose file names any other function of it can't start. Go doesn't name the library in its file, but looks for it as it runs: its package `net` calls `WSAStartup` before `main` begins (`net/fd_windows.go`, Go 1.27.5). So a Go program that opens a socket starts, and stops at the first function that isn't there. Its calls leave the last error alone. On Windows the first one of a program sets it to 0, and so does one without a place for the answer (`winsock_start.json`). Go reads only what it returns.
- **What begins with `carrick_` isn't found.** Our libraries use those functions between themselves.
- **`LoadLibraryExW` takes only the flags that say where to look.** All libraries are there already, so none of them changes the answer. Every other flag on Microsoft's page says that nobody has written it.
- **A path names a library only if its file lies there.** For ours that's `C:\Windows\system32`. `kernel32.dll` isn't in that folder in our recordings (`more_answers.json`), so its path isn't known here either.
- **In which order libraries hear that a thread begins isn't fixed on Windows.** `entry_points.exe` at ee324c9 started the same files 40 times in each of 20 runs. In 19 runs there was more than one order, and in one run there was only one. The program doesn't write that down, so no recording has it. Here all of them hear it in the order of the program's start.
- **`GetModuleFileNameW` knows only the program's own path**, which whoever starts it chooses. For a library it says that nobody has written it.

## A thread's own data (`.tls`)
A program's file can say that each thread has some data of its own, and name functions that hear of a thread's beginning and end.
- **A program can stand still for good if one thread suspends another one that is in the middle of `ExitProcess`.** The first one is ended with all others, and then nobody is left who could let the second one go on. The machine can still end the program. Go's runtime takes a lock against this, and says that real Windows does the same. We haven't asked it.
- **A program that leaves such a function some other way goes on alone.** An exception in a function of its `.tls` list stays there, as the next line says. But an unwind that the program starts itself, such as a `longjmp`, can still lead behind its `ExitProcess`. All other threads have ended by then, and nobody can make a new one. The next call of `ExitProcess` or `ExitThread` ends the program at once, with the code of the first one, and the functions don't hear of it again. If it has an exception that nobody takes, its filter is asked. Nobody has asked Windows about that way.
- **A function that fails ends its own list, and nothing else.** The functions behind it in the same `.tls` list hear nothing (`end_asks-crashes.json`, `list_fails.json`). The entry point of its file still hears, and so do all other files. The thread or the program goes on beginning or ending, no frame around `ExitThread` or `ExitProcess` hears of the exception, and the program's filter isn't asked (`fails_inside.json`, `ends_below.json`). It's the same on Windows.
- **An entry point that fails is something else.** As the program starts, the program ends with `0xc0000142`, and as a thread or the program ends, with the exception's code (`entry_points.json`, `fails_inside.json`). As on Windows. If it fails as a thread begins, the program's filter is asked here first, and nobody has asked Windows about that.
- **If the program ends in the middle of its start, only libraries that have finished their own beginning hear of it.** The program's own list always hears, also if it never heard of the start (`ends_inside.json`). As on Windows.
- **If a function calls `ExitThread` as its thread ends, all of them hear of that end once more,** from the first on, as on Windows (`ends_inside-ends.json`). One that does so each time never comes to an end: the thread's stack is used up, and the program ends with an error. Nobody has asked Windows about that.
- **A function that ends its own thread stops nobody else.** Such functions run one thread at a time, as on Windows. If one of them calls `ExitThread` there, Windows never lets the next thread have its turn: no new thread begins, and the program's end waits (`one_at_a_time-leaves.json`). Here the next thread gets its turn as soon as the first one has ended. No program can rely on standing still, and every mutex of ours is given on when its owner ends.
- **`LoadLibraryW` for a library that isn't there doesn't wait.** On Windows it waits while another thread is in such a function, and then says that the library isn't there (`one_at_a_time.json`). Here it says so at once.
- **If such a function calls `ExitThread` while the program ends, the program ends at once,** with the code of `ExitProcess`. That code counts on Windows too (`what_follows-leaves.json`, `what_follows-stays.json`). But there the function often still hears that its own thread ends, and here it never does.
- **A stack and the data above it have 128 MiB together at most.** So a program that asks for a stack of just that length starts without such data, and is refused with it.
- **The data lies above the thread's stack.** The stack is as long as the program wants it, and `GetCurrentThreadStackLimits` doesn't count the data. `VirtualQuery` shows both as one region.
- **The bytes behind the data's first ones are always 0**, as many as the file asks for (`SizeOfZeroFill`). On Windows no program may rely on that: a new thread found zeros there in 15 runs and not in 5 of 20.

## The heap
Every process has one, and `HeapCreate` isn't written.
- **A block that is given back only helps the next one of the same class.** There are 48 classes, four for each power of two up to 128 KiB. A program that fills one length, gives all of it back and goes on with another can need twice as much. A longer block has memory of its own, and that is gone at once.
- **`VirtualQuery` shows one region of 64 GiB,** in which all shorter blocks lie. A page of it needs memory from the first time that somebody touches it, and keeps that until the program ends.
- **A block that the program doesn't have ends the program with `0xc0000374`,** and none of its handlers is asked. Windows says the same for one that is given back twice (`what_follows-twice.json`). If `HeapSize` is asked about a block that has been given back, Windows ended 19 of 20 runs with this code too, and one run got a length and went on. We notice a block that is given back twice, an address in the middle of one, and a length that the program has written over. One wrong head in 65,536 looks right. If a block longer than 128 KiB is given back twice, that is an ordinary access violation as long as nothing else lies there. If another block of the same length has come to that place meanwhile, the second call takes that one away, and nobody notices. Nobody has asked Windows about such a long one yet.
- **A thread that stands still in the middle of a call for exactly 2^32 changes** of its class's list takes a wrong next block. The next one who gets that block notices it if somebody has it, and ends the program.
- **`HEAP_GENERATE_EXCEPTIONS` and every other flag that we don't know** say that nobody has written it. `HEAP_NO_SERIALIZE` changes nothing: no call ever waits for another one.
- **Once a program is on its way out of `ExitProcess`, a block that it doesn't have ends nothing.** Windows lets it go on after a block that is given back twice, and it ends with its own code (`end_breaks-heap.json`). For an address in the middle of a block `HeapFree` gives 0 and error 87, `HeapSize` all bits and error 87, and `HeapReAlloc` null and error 998 (`end_asks-heap.json`). `HeapFree` says the same of a block that is given back twice. Our other two say the same of that one as of an address in the middle, and nobody has asked Windows about it.
- **An address that isn't our heap's says error 6** in every call. Nobody has asked Windows about that.

## Files
Whoever starts a program can give it files (`Program::with_files`). They lie on the drive `C:`, and every program begins in `C:\`. `file_opens.json`, `file_rules.json` and `what_follows.json` have what Windows says.
- **Nobody can write.** A program that wants to write to a file, or to make, delete or rename one, hears error 5. So `os.WriteFile` and `t.TempDir` of Go fail, and say why. The core has no files yet that can change.
- **Every file has the mark "only for reading",** `0x1`, and not `0x20`, which says that nobody has saved it elsewhere yet. A program can't take the mark away.
- **A program that shares a file with nobody has it for itself on Windows,** and the next one that opens it hears error 32. Here that says nothing: all files stay as they are, so nobody can stand in anybody's way.
- **A folder's names come in the order of their bytes:** `B` before `a`. Windows puts them in the order of their large letters. Microsoft's page promises no order.
- **`NUL` can be opened, read, written and closed,** and `GetFileAttributesW` and `GetFileAttributesExW` say of its name what they say on Windows (`null_device.json`). Go's `os.Stat` relies on that. The rest differs, and we know of no program on our way that asks for it. `windows.rs` names each line.
  - `NUL:`, `NUL` with a space behind it, and `\\?\NUL` aren't known, and give error 123, 2 and 3.
  - `NUL` behind a folder that isn't there (`C:\nobody\NUL`) opens and has its attributes. Nobody looks at the folder. Windows does, and says error 3 for both.
  - `DeleteFileW` says error 2 here and 5 there.
  - `SetFilePointerEx`, `GetFileSizeEx`, `GetFileInformationByHandle` and `GetFileInformationByHandleEx` refuse its handle with error 6. On Windows a place can be set, the length is 0, and the third says error 1.
  - With `FILE_FLAG_OVERLAPPED` it can't be opened, error 1.
- **A write with an `OVERLAPPED` leaves it as it was, and sets no event.** `WriteFile` says yes, and the bytes have gone. A program that then waits for the event waits for ever. On Windows the event is set and the length is in it (`null_device.json`).
- **`GetFinalPathNameByHandleW` isn't written for files,** and says error 1. For `NUL` it says 87, as on Windows.
- **There are no other drives, no network, no second streams of a file and no links.** `C:\` has the mark of a folder and no others, and the length 0.
- **No name is longer than 255 bytes in UTF-8.** Windows counts 255 units of UTF-16.
- **The volume says that it's `carrick`, and not `NTFS`.** It keeps the case of names, has them in UTF-16, and nobody can write on it (`0x80006`). It doesn't have the many other things that NTFS says of itself, such as opening a file by its number, so a program doesn't go on to ask for them. Windows' answers are in `folder_lists.json`. That program makes its own files, so it can't run here yet.
- **All times of a file are the 1st of January 1970,** so that the same files always make the same image.
- **A read with an `OVERLAPPED` is always done when it comes back,** also if the program has said that it needn't wait. Windows may do either.
- **If a read's buffer goes away while the bytes come,** because another thread frees it, the program hears error 998. The bytes count as read all the same, and the next read begins behind them. A buffer that is wrong from the beginning takes nothing.
- **A path may have 32,767 letters behind `C:\`.** `CreateFileW` says error 123 for a longer one, which only a path with `\\?\` can be. Nobody has asked Windows about it.
- **A name that isn't there, with a backslash behind it** (`nobody\`), says error 3. Nobody has asked Windows about it.
- **In a pattern only `*.*` is special.** `foo.*` doesn't find `foo`, and `*.` finds only a name with a point at its end, so none. Nobody has asked Windows about these two.
- **A file called `nul` can be given along,** and a program reaches it only as `\\?\C:\nul`.
- **At most 256 folders can be inside each other.** Whoever gives files along hears that before the program starts.
- **If two threads ask for the same list of a folder with one handle at the same moment,** both can get the same names.
- **Another folder makes another program for the machine.** So each counts for the 16 GiB that all programs of a machine have together.

## Small things that a program asks
- **`null` has no console.** `GetConsoleMode` says yes for it on Windows, and gives a mode (`small_answers.json`). That may be the console of whoever started the program. Here it's no handle.
- **Nothing is a console here.** An output that somebody reads is a pipe for a program, and one that nobody reads is a device. `WriteConsoleW` always says no. A program then writes the same line with `WriteFile`, as Go and Rust do.
- **The words for an error are our own.** `FormatMessageW` has a sentence for each error that our libraries give, and none of Microsoft's. It ends as on Windows, with a full stop and a new line. An error that we never give has no words, and a program shows its number then.
- **`FormatMessageW` knows only errors of the system.** For a text of the program's or a library's, for memory of its own, and for lines of a certain length it says that nobody has written it.
- **A read of the input takes only what is there.** If somebody suspends a thread that waits for input, and bytes come, another thread can read them. On Windows the waiting read may have them already.
- **`NtReadFile` and `NtWriteFile` take no event, no function to call and no key.** With one of them they say that nobody has written it (`STATUS_NOT_IMPLEMENTED`).
- **For an input that waits, an `OVERLAPPED` says that nobody has written it.** A file can be read with one. Of the properties that `NtQueryInformationFile` knows there is only how it waits (`FileModeInformation`).
- **Nobody can press Ctrl+C.** A program can add 64 handlers for it, and none is ever called.
- **A copy of a handle allows all that the first one does,** but for a program's. `DuplicateHandle` without `DUPLICATE_SAME_ACCESS` says that nobody has written it.
- **The handle of a port never goes along to another program.** A port has one handle only. The mark for it says yes and does nothing.
- **`HANDLE_FLAG_PROTECT_FROM_CLOSE` says that nobody has written it.**
- **A program can open only itself.** For any other number `OpenProcess` says that nobody has it, error 87. On Windows a program finds many others by their numbers.
- **Of the rights that `OpenProcess` takes, only `PROCESS_TERMINATE` makes a difference.** Without it the handle can't end the program, error 5 (`child_rules.json`). Whatever else one can do with a program, each handle allows. So one that may only wait gives the program's times too, and Windows refuses that with error 5 (`start_rules.json`).
- **No program can start another one yet.** `CreateProcessW` says what is wrong with a call as Windows does. A good call says that nobody has written it, error 1. Once it works, a program can start only its own file. For any other file that is there it says error 193.
- **For a file that is no program, `CreateProcessW` says error 193.** Windows starts nothing either, but in our image it leaves the last error as it was, for an empty file, a text and ten programs with one mistake each (`start_files.json`). Only a library says 193 there. A number that is left over helps nobody, and Go would show it. A program for no subsystem says 129 on Windows, and 193 here.
- **`CreateProcessW` takes only what Go and Rust use.** These say that nobody has written them, error 1: a call without the program's name, a flag other than `CREATE_UNICODE_ENVIRONMENT` and `EXTENDED_STARTUPINFO_PRESENT`, a security descriptor, a field of `STARTUPINFOW` other than the three handles, and variables that aren't in UTF-16. The desktop and the title are left alone: there are no windows here.
- **A new program has three standard handles only if its maker names them or lets all marked handles go along.** If a maker names none (`STARTF_USESTDHANDLES`), and no handle goes along or there is a list, Windows gives the new one copies of the maker's own three, under other numbers (`child_lists.json`). Here `CreateProcessW` says that nobody has written it, error 1. Go always names them.
- **The variables of a new program have at most 524,288 units together.** Whoever gives more hears error 8. All that a program is told has to fit into 1 MiB.
- **A container has no limit of its own for how many programs run in it.** Only the memory that they take has one.
- **A program's threads can run on every CPU of the machine.** Nobody can change that yet, so `GetProcessAffinityMask` gives the same set twice.
- **`SetProcessPriorityBoost` says yes and changes nothing.** Our kernel has no such boost.
- **`SetThreadPriority` says yes and changes nothing.** All threads get their turns alike. The kernel under us has no priorities yet.
- **Nobody makes a report about a program that fails.** A program finds with `WerGetFlags` what it has set with `WerSetFlags`, and that's all.
- **`IsProcessorFeaturePresent` says what our machine's CPU can do.** The machine shows each program the same CPU, with AVX2 and without AVX-512, `RDRAND`, `RDTSCP` and fast `REP MOVSB`, also if the host has them. The recordings ask only about features that every x86-64 CPU has, and about numbers that mean nothing.
- **Our Windows is 10.0.26100**, because all of our recordings come from that one.

- **Every code page is UTF-8.** `GetACP` and `GetConsoleOutputCP` say 65001, as the Windows of our recordings does (`rust_asks.json`). `MultiByteToWideChar` and `WideCharToMultiByte` know no other one, and say error 87.
- **Nothing uses what a thread keeps free with `SetThreadStackGuarantee`.** It finds there what it has set. All of our stacks are there from the beginning, and a thread that needs more has an exception and no room to handle it.
- **Nobody can look into a program,** so `IsDebuggerPresent` always says no.

## Completion ports
- **No file can be bound to a port.** Our files come later. Every packet is one that `PostQueuedCompletionStatus` has put in.
- **The number of threads that a port lets run has no effect.** All that find a packet run. Nobody counts yet how many of a port's threads are running.
- **Of several threads that wait, the one that has waited longest goes first.** Microsoft's page promises the one that came last, and Windows did so (`completion_port_threads.json`). The kernel under us has one queue for all waits, and it's in this order. Every packet reaches one thread all the same.
- **A port has room for as many packets as the machine has memory.** Microsoft names no limit. If there is no more, `PostQueuedCompletionStatus` says `ERROR_NO_SYSTEM_RESOURCES`.
- **A port can't get a second handle.** It's closed with its handle, and whoever waits there hears of it. `DuplicateHandle` says that nobody has written it.

## Not asked yet
We chose these, and real Windows may do something else.
- A list of attributes takes the handles only, and says error 50 for any other attribute, also for one that Windows has.
- `GetQueuedCompletionStatus` and `GetQueuedCompletionStatusEx` look at each place for an answer before they take a packet, and `DuplicateHandle` does before it makes a handle. If a place isn't there, the program has an exception, and nothing is lost.
- If the page for the list of `GetQueuedCompletionStatusEx` goes away while the call waits, the packet that it has just taken is lost, and the program has an exception. Only another thread of the program can take the page away.
- `DuplicateHandle` with null for the new handle makes it, and nobody hears of it. Microsoft's page allows that.
- `DUPLICATE_CLOSE_SOURCE` closes the first handle also if there is no copy, as Microsoft's page says.
- A copy of a program's handle has the right to end it if `DuplicateHandle` asks for that, also if the first one hasn't. Microsoft's page says that a copy can have more rights in some cases, and Go ends a child that way.
- `CreateProcessW` with a list that names one handle twice says error 87.
- `DuplicateHandle` with `DUPLICATE_CLOSE_SOURCE` and null for the other program closes the handle and says yes, also if there was no such handle. Windows was asked only about one that was there (`child_rules.json`).
- Rights such as `MAXIMUM_ALLOWED` and `GENERIC_ALL` don't bring `PROCESS_TERMINATE` along. Windows was asked only about a handle that was opened to look and to wait.
- `SetConsoleCtrlHandler` with null always works, and changes nothing: nobody can press Ctrl+C here.
- A thread's stack is as long as the program's file says if `CreateThread` asks for less than 64 KiB. Windows does so for one byte, and for 64 KiB it doesn't (`thread_rules.json`). If the file says 0, a stack has 64 KiB.
- `ExitProcess` in another thread than the program's first: the functions hear of the end in that thread. In all our recordings about them, the first thread ends the program.
- A function that hears of the program's end has an exception, and a function that is asked or cleaned up because of it has a second one. That stays in the function too, and the program ends with its own code.
- `GetCurrentThread()` in a list for `WaitForMultipleObjects` is the thread itself, as in a wait for one object.
- A program's file is one region, with all that lies between two of its parts. Nobody may touch what is there.
- `VirtualProtect` with write-copy for a page of a program's file says that nobody has written it. For other pages it's refused, and Windows was asked about those.
- A program can give back the block of its process and its parameters. Our libraries read both, so its next call can fail then.
- `VirtualProtect` can open the pages below a stack that nobody may touch. A thread that needs more than its stack finds memory there then.
- Without memory for the kernel's own list, `VirtualAlloc` may have committed some of the pages when it says no.
- If an instruction fails because another thread has just changed a page, and the page allows it by the time that the kernel looks, the program goes on and hears nothing.
- If nobody can read the address of the time that a program gives to `SetWaitableTimer`, the program has an exception there.
- `GetProcAddress` and `GetModuleFileNameW` say that there is no such library for an address where none begins.
- `GetModuleHandleW` with the name of the program's own `.exe` file says that there is no such library. With null it gives the program's place.
- `FreeLibrary` says that there is no such library for an address where none begins.
- `LoadLibraryExW` takes any mixture of the flags that say where to look, also one that Microsoft's page doesn't allow.
- `MEM_COMMIT` works also below a thread's stack, on the pages that nobody may touch. A thread that needs more than its stack finds memory there then. Windows was asked about a page that the stack uses.
- `MEM_COMMIT` for a page of a program's file is refused with error 5. Windows was asked about a page of code only (`memory_pages.json`).
- If the place for an answer of the kernel is a guard page, the guard is used up, and the error has the number of the alarm, `0x80000001`. Windows was asked about `VirtualProtect`, `VirtualQuery` (`memory_pages.json`) and what `ReadFile` brings (`memory_rules.json`). Here it's the same for the status block of a read or a write, for the list of `GetQueuedCompletionStatusEx` and for the record of `GetThreadContext`. If the kernel only reads something there, such as the list of handles for `WaitForMultipleObjects` or the record of `SetThreadContext`, the call fails with error 998, and the guard stays.
- `GetThreadContext` wants a place for the whole record, also if it's asked for a part.
- `WriteConsoleW` to a device says the same as to a pipe, error 1. Windows was asked about a pipe.
- `IsProcessorFeaturePresent` says no for the numbers on Microsoft's page that are about other CPUs. It also does for the two about running a virtual machine (20 and 21), because a program can't do that here. It says yes for `__fastfail` (23), and `int 0x29` ends the program.
- `GetEnvironmentVariableW` with null for the name says that there is no such one, error 203. With null for the buffer, though it says that there is room, it writes nothing and only says how long the value is.
- `SetEnvironmentVariableW` says error 8 if there is no memory for the new list, and nothing has changed then. Taking a word away needs a new list too, so it can fail like that as well.
- A name that can't be, such as an empty one or `A=B`, is error 87 also if the value is null. Windows was asked about such names only with a value.
- There is no limit on the length of a name or a value but the program's memory. Windows was asked about values of up to 40,000 letters, and never about a long name.
- If a program's buffer isn't there in the middle of `GetEnvironmentVariableW`, or a thread is ended there, the list that it was reading keeps its memory until the program ends. The same goes for `SetEnvironmentVariableW`, where it can be two lists: the old one, and the new one that never counted. All other threads go on.
- Two names in an environment are one if they are one as names of files. Windows was asked about small and large letters, and about `ä` (`environment_rules.json`).
- An environment that has the same name twice keeps both. A program finds and changes the first one.
- `FreeEnvironmentStringsW` gives back whatever memory begins at that address, also some that came from `VirtualAlloc`. If the copy has gone already, it says no with error 487.
- If nobody can read the record that a program gives to `RaiseFailFastException`, that is an ordinary exception, and the program's handlers are asked.
- `RaiseFailFastException` looks at no flag, and ends the program with the record's code. Windows was asked only with the one that says where the exception was (`more_answers-fail-fast.json`, `more_answers-fail-fast-record.json`).
- If a thread takes away the memory of a read's or a write's status block while another one is in the middle of that call, the call fails with error 998. The bytes have gone all the same.
- An input that nobody has given is a device from which nothing comes. `ReadFile` says yes for it, with 0 bytes.
- If two things are wrong in one call of `NtQueryInformationFile`, it names the number of the property first, then the room for it, then the places, then the handle.
- `FormatMessageW` says the same for every language but English as for German, where Windows has no words either (`pipes_and_words.json`).
- `FormatMessageW` with too little room writes as much as fits, with a zero behind it. The recording shows only that the first letter is there.
- `ReadFile` for a file with a place in an `OVERLAPPED` sets its event also if it's at the end.
- A program can want any version of sockets, and Windows was asked about 0.0, 1.1, 2.2 and 3.0 only. By Microsoft's page there are 1.0, 1.1, 2.0, 2.1 and 2.2, and a program gets the highest one that isn't above its own: 1.1 for 1.2, and 2.2 for 2.3. With 0.1 it gets none. With 1.0 it hears of the same limits as with 1.1.
- A place for the answer that isn't null and isn't there gives an exception. Microsoft's page has an error for it, and Windows was asked only about null. `WSAStartup` writes zeros behind both of its texts.
- `LoadLibraryExW` refuses anything but null for its second argument, which Microsoft's page calls reserved.
- A thread can ask for the code of another one that has just gone with the program, before it has heard itself that the program ends. It gets no answer, and goes too.
- If such a function asks for the code of a thread that was in the middle of `ExitThread` when the program ended, it gets that thread's own code.
- `CreateEventW` leaves the last error as it was if it works.
- The lowest two bits of a handle say nothing in every call that takes one. Windows was asked about a wait for an event and about closing one (`small_answers.json`).
- If many threads wait at a port that is closed, they hear of it in portions. A thread that asks in that moment and doesn't want to wait hears that the time is over, and not that the port is gone. It hears that the next time.
- A wait goes on if another thread closes the handle that it began with, and ends as if the handle were still there. Microsoft's page calls it undefined.
- A thread can take a mutex that it has already 2,147,483,648 times. After that a wait for it fails with error 587, and nothing else happens. Microsoft's page for drivers names the number (`KeWaitForSingleObject`), and a program would need minutes to get there.
- If all handles of a mutex are closed while a thread has it, the mutex stays until that thread ends. Nobody finds its name any more, and a new mutex can have it.
- A thread takes a handler out of a list while another thread has an exception. If that one has just got the handler from the list, it still asks it once. The program can't give back the handler's memory at once.
- A frame that answers 3 each time is asked again each time, until the search has taken all of its steps. Then the program ends with the exception's own code. The same holds for a frame that the program leaves. Windows was asked about frames that answer 3 once (`handler_rules-answers-3.json`, `handler_edges-left-3.json`).
- After an exception that nobody handles in a function that hears of the program's end, the next such function isn't called, and the program's filter isn't asked, both as on Windows (`end_breaks-crashes.json`). The handlers in the program's first list and the frames are asked before that. If a frame takes the exception, the program goes on, and the next function hears of the end (`end_asks-crashes.json`, `end_asks-caught.json`).
- An unwind can call a function of the program's before it goes on (`STATUS_UNWIND_CONSOLIDATE`, `calls_first.json`). A handler that hears that its frame is left may change the record, and it counts as it is after the last frame: whether a function is called and which one (`odd_unwinds-changes.json`, `odd_unwinds-puts.json`), and that the unwind's own place counts if none is called any more (`odd_unwinds-takes.json`). There a frame before the last one changes it. Nobody has asked Windows about a change by the last frame itself, nor whose place counts if a frame puts a function there that names another one: we take the function's. If such a function has been put there and an exception comes out of it, that one finds the program where it was in the frame, as with any other such function. Nobody has asked Windows about that.
- If the stack has no room for such an exception, the program ends with the exception's code, also in the middle of `ExitProcess`.
- If a program has got behind its own `ExitProcess` by an unwind of its own, and later has an exception that nobody handles, it ends with the code from that `ExitProcess`.
- A program ends because nobody took an exception, and another one comes out of a frame's handler as that frame is left. The handler then finds the word that it has kept (`ScopeIndex`), as it does if the program goes on elsewhere. Windows was asked about the second (`left_twice.json`).
- An exception comes out of a frame's handler as that frame is left, and the search for whoever takes it asks the frame. If its handler changes `ScopeIndex` then, the second pass still begins with the number from before the search.
- If a frame's handler changes `ScopeIndex` and answers 3, it's asked again with the number from before.
- `GetThreadContext` gives back only those of the flags in `ContextFlags` that we know: the five parts, and that it's for this CPU.
- `SetThreadContext` refuses a record at an address that can't be divided by 16. Windows was asked only about `GetThreadContext` (`thread_stops.json`).
- A function that hears of a thread's beginning or end leaves with a jump, such as a `longjmp`. Its thread goes on then and keeps its turn until it ends, so until then no other thread begins or ends.
- If several threads wait for their turn to hear that they begin or end, they get it in the order in which they came.
- If nobody takes an exception, the functions that hear of a thread's beginning or end hear nothing.
- The name of a library or of a function has to end in the section where it begins. If it goes on in the next one, we refuse the file.
- A handler can't change where the program lands, nor with which registers. The program has to say so when it takes the exception.
- If nobody takes an exception, each frame hears that the program leaves it, and then the program ends (`handler_ends-no-filter.json` and five more). If a frame then answers what no page describes, the others hear nothing.
- The frames that hear of the end are those that the search has asked, also if the filter has changed the registers that it was shown. An exception that comes because of a handler's answer begins where the last one did. It shows the general registers, `Rip` and `Xmm0` to `Xmm15` of that place. The flags, `MxCsr` and `ContextFlags` are as the last handler or the filter has left them. The program ends with the code that the exception had before the first of them heard.
- If a handler raises an exception while all frames are left, that is a new one: the frames hear nothing of the first, and the filter is asked again. The search begins at the frame that was being left.
- `RtlUnwindEx` without a frame should leave all of them, says Microsoft's page. Here it's an exception, as for a frame that isn't there.
- If there is no way up from a frame, the filter isn't asked. The continue handlers hear of the exception, and the program ends even if one of them says "go on". Windows was asked about a stack that isn't the thread's and about one with an odd address (`handler_rules.json`), and not about damaged unwind data. A frame on a page that nobody can read is the same for us: another thread may have taken it away.
- The handler of a frame finds two sets of registers: those of the exception, and those that the frame has (`DISPATCHER_CONTEXT`). The second one begins here as a copy of the first one at that moment, and only the registers that a frame has are other ones. So a change of the flags, `MxCsr` or `ContextFlags` shows in both, whoever made it: a handler out of the first list, the handler of a frame below, or the filter before the frames hear of the end. Whether the second set shows it on Windows, nobody has asked.
- Handlers out of the two lists run on the stack of the thread that has the exception, and our part of that stack is above them. A program built by Go counts on having them within 4 KiB. Here they are, 2,952 bytes down, whether somebody takes the exception or nobody does, and a test holds that. Only one case is deeper: if a handler's answer has made another exception, the first list is asked about that one while the search for frames is still on the stack. How much of the stack Windows itself takes there, we haven't measured.
- The handler of a frame begins some 5,900 bytes down, however many libraries a program has. When the program ends because nobody has taken the exception, the frames hear of that some 8,100 bytes down. A thread with less than that left on its stack can't tell its frames of the end. A test holds both numbers. Windows' own we haven't measured.
- If a handler fails too, and so on until the stack is used up, the program ends with the code of the last exception. Windows has no rule for it: the same program ended with that code in 10 of 20 runs, and with `0xc0000005` in the others (`handler_edges.exe fails-too`). We think that it depends on where the last round meets the end of the stack, and Windows begins a stack at another place each time. Nobody has proven that.
- A jump to where `r8`, or one of `r10` to `r15`, says ends a function if it has the prefix. Windows was asked about `rax` and `r9`, and does the same for both.

- `lstrlenW` for a text that isn't there is an exception.
- A letter of four bytes that ends after two becomes one damaged letter. Windows was asked about one that ends after three (`text_rules.json`).
- `GetModuleHandleA` and `LoadLibraryA` find no library for a name with more than 259 letters. Windows was asked with names that nobody has, so the limit doesn't show.
- If a text needs more than 2,147,483,647 bytes or letters, `MultiByteToWideChar` and `WideCharToMultiByte` say error 87. `lstrlenW` counts no further than that.
- A name in a list of imports that has no point, such as `carrick_a`, or letters that aren't ASCII is no file's here, and the program isn't started.
- A library's file may say that it's for a console, for windows or for anything else. Nobody looks at that.
- A folder with the name of a library is no file, so the search goes on in the next folder.
- If two libraries in different folders have the same name, only the first one is there, and its path is the only one that finds it.
- `C:\Windows\system32\kernelbase.dll` names our `kernelbase.dll`, and the same path with the name of a set, such as `api-ms-win-core-synch-l1-2-0.dll`, names nothing. Windows was asked for both by their names alone (`rust_asks.json`), and for `kernel32.dll` its answer about the path was another one than about the name.
- `GetVolumeInformationByHandleW` for a pipe or a device says what `GetFileInformationByHandle` says for it. If the room for the system's name is too short, the other answers have come already. If there is a place for a name and its room is 0, that's too short as well (error 24).
- `SetThreadStackGuarantee` rounds up to whole pages, and refuses as much as the whole stack or more. Windows was asked about 0, 1, `0x5000` and 1 GiB.
- `RtlNtStatusToDosError` knows the statuses that Windows was asked about, and those that our own calls give. For all others it says 317, as Windows does for a status that nobody has.

## Windows has answered, and we differ
No program on our way needs one of these. The libraries of Go and Rust use none of them. Nobody has looked through Node and Chrome for them yet. A test names each line that differs (`windows.rs`).

**Texts** (`text_rules.json`)
- `MB_PRECOMPOSED` and `WC_NO_BEST_FIT_CHARS` for UTF-8 are refused with error 1004. Windows takes them, and they change nothing. For a flag that nobody has (`0x4000`) and no bytes Windows says error 87, and we say 1004.
- `WideCharToMultiByte` refuses a program's own letter for what can't be written, with error 87. Windows takes it, and says that it wasn't used.

**Mutexes** (`mutex_edges.json`)
- A name can have 259 letters, its beginning included. A longer one is refused with error 206, and never cut. Windows takes 40,000.
- `Global\` before a name means another mutex than `Local\` or nothing. On that Windows they were the same. The program ran there without a session of its own.
- `Local` alone is a name like others. Windows refuses it with error 6. A name that begins with a backslash is refused with error 3, and there with 161. An event with a name is refused with error 1, and there with 6 if a mutex has the name.
- A wait for all of several objects isn't written, and is refused with error 1.
- Three questions of that program aren't compared, because it only sleeps and hopes that all threads wait by then: three threads that wait one after the other, the same with the first one suspended, and with all three suspended. They ask who gets the mutex first. Here a suspended thread loses its place in the line, waits again when it goes on, and meanwhile another thread can get the mutex. Windows did the same in its recording.

**What a handler sees** (`handler_looks.json`)
- A frame's handler gets a second set of registers, those of its frame. `r10` and `xmm0` in it are the ones of the exception, and other ones on Windows. Neither has a rule: a called function may change them.
- After `RaiseException` a handler sees the program's own `rbx`, `r10` and `xmm0`. On Windows they are whatever its library had there. If a handler changes `rbx` then, the program has the new one afterwards, and on Windows its own.
- Before the first handler begins, we use up to 4 KiB of the stack after a failed instruction and 2 KiB after `RaiseException`. Before a frame's handler it's up to 8 KiB and 4 KiB. On Windows it's between 4 and 8 KiB each time.

## Windows has answered, and we differ for now
None of these is meant to stay. Each is recorded, but for one.

**Nobody sleeps on an address yet.** Programs find `WaitOnAddress` and both functions that end such a sleep, and a wrong length is refused as on Windows (`address_waits.exe`). With a right one the kernel says that it isn't written (error 1), whatever the value is, and a wake does nothing. So a thread that would sleep there goes on at once. Rust's `Mutex` and `Condvar` stand on this. A program in Rust doesn't start yet, because it also names a mutex and a pipe.

**Program files** (`image_rules.exe`)

| File | Windows | We |
|---|---|---|
| The import directory fills the image's last page | The program ends with `0xc0000005` | It's refused before it starts |
| A list of names fills the image's last page | Not always the same, see below | It's refused before it starts |

We read a file before there is a program, so there is no exit code yet. That changes when our `ntdll` loads files itself. `image_rules.rs` compares all other files with the recording.

The last one isn't recorded. Windows starts such a program, and its loader reads behind the image. With a debugger, in 20 rounds: 11 times the first thread met the bad address, and the program ended with `0xc0000005`. 9 times another thread did, and nothing more happened for 10 seconds. Without a debugger, some were still there after 70 seconds. We conclude that it depends on the thread. The import directory may have the same race and lose it more rarely: it ended alike in all 20 runs of the recording, and in 300 more rounds none stayed.

## Limits of our own
- Each library and each function that a program file names counts towards a limit of 4,096 imports.
- `NUL` with a buffer that isn't there: a read and a write say error 998, as for a file.
- `C:nul`, without a backslash, and `nul.`, with a point behind it, aren't `NUL` here, and nothing is found. `D:\nul` is, though there is no such drive.
- A handle of `NUL` that was opened only to delete it or to change its attributes can't write.
- `NUL` with `FILE_FLAG_DELETE_ON_CLOSE` opens, and nothing goes at the end.
- `FindFirstFileW` and `SetCurrentDirectoryW` find nothing called `nul`.
- `GetFileAttributesExW` says error 87 for every name that means `NUL`. Windows was asked about the short one.
