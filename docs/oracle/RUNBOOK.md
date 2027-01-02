# Windows Container Oracle Capture Runbook (Milestone M0)

This runbook specifies the exact commands and operational procedures for the director to capture authoritative oracle execution receipts from real Windows Server 2025 containers.

Workers have no access to the Windows oracle VM; this runbook is executed exclusively by the director from the director's host machine (e.g. macOS).

---

## 1. Governance & Clean-Room Context

Per `AGENTS.md`:
- **The oracle is real Windows.** No Wine, ReactOS, or emulator code may be used.
- Conformance is differential: guest executions under Carrick are asserted byte-for-byte against recorded observations from real Windows containers.
- Committed oracle receipts in `tests/oracle/receipts/*.json` allow regular CI to test compatibility offline without reaching the live Windows VM.

---

## 2. Oracle Host & Container Configuration

- **Oracle Host:** Windows oracle VM running **Windows Server 2025 Datacenter** (`build: 10.0.26100.x`).
- **Access Protocol:** OpenSSH server running on Windows Server 2025, authenticated via SSH key as `administrator`.
  > **Note:** Never store SSH keys, passwords, or credentials in files or git commits. Use standard SSH agent or director-managed keys.
- **Pinned Container Image:**
  ```text
  mcr.microsoft.com/windows/nanoserver:ltsc2025@sha256:15760261db306980fd96acf7e2c73779eaaeefdff289339b9526295c88957e56
  ```

### Why Nano Server over Server Core?
1. **Footprint & Speed:** Nano Server is ~150 MB compressed and starts in under 1 second. Server Core is ~3.5–5.0 GB with a 15–30 second container startup latency.
2. **Surface Purity:** Nano Server includes the exact minimal 64-bit console Win32/NT runtime (`ntdll.dll`, `kernel32.dll`, `kernelbase.dll`, and console subsystem) without legacy desktop, shell, or GUI subsystems.
3. **Zero Persistent State:** Ephemeral container invocation with `--rm` and automatic `finally` cleanup leaves zero leftover containers or host filesystem artifacts.

---

## 3. Preparation: The Programs

The programs lie in `programs/`, and what is recorded is always one of those files. Git doesn't have them, only their hashes. So make them after
a clone, after another branch, and after a change to a source:

```bash
cargo xtask programs
```

It also writes the hash of each program into a file in `programs/sums/`, and nobody changes those by hand. It does so on Linux on x86-64 only. On any other
machine, take the files from GitHub, as `README.md` says.
`cargo xtask programs --check` says whether the files are what their sources make. The capture tool
refuses a program whose hash isn't there, and so do all tests.

---

## 4. Execution: Automated Capture (from Director's Machine)

Run the capture CLI tool from `crates/carrick-conformance-nt`:

### 4.1 Dry-Run Inspection
Verify commands and plans without making network connections:
```bash
cargo run -p carrick-conformance-nt --bin carrick-oracle-capture -- --dry-run
```

### 4.2 Capturing or refreshing all kept programs

The recordings are in `tests/oracle/receipts/`, each with the name of its program. If a program has several, one for each word that it can be given, the word is behind a `-`: `exceptions-fault.json`. `cargo test -p carrick-conformance-nt --test programs` says which program has none.

A program is recorded only if it says the same twenty times. The tool runs it so often, unless `--runs` says another number, and writes the recording only if all runs agree. The recording says how many they were. It also has how long each run took, and nobody compares that. While it works, the tool prints the exit code and the time of each run, so both are there if the runs don't agree. If they don't, it prints each line that differs. Such a line is no rule. It leaves the program, or is said in another way. To re-capture them after changing a program's source (or to capture a new program):

Most programs are started by `ContainerUser`. `BY_THE_ADMINISTRATOR` in `carrick-conformance-nt` names those that `ContainerAdministrator` starts, each with its reason. The tool looks there and tells the runner with `-User`, so the command is the same for all. The recording says who it was, and a test refuses one by the other user. Older recordings say nothing, and that means `ContainerUser`. Without the tool, the runner is called on the machine with Windows like this:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File oracle_runner.ps1 -ExePath file_links.exe -TimeoutSeconds 240 -User ContainerAdministrator
```

```bash
capture() {
  name=$1; shift
  cargo run -p carrick-conformance-nt --bin carrick-oracle-capture -- \
    --host administrator@<oracle-vm-host-or-ip> --timeout 60 \
    --binary programs/$name.exe \
    --source crates/carrick-conformance-nt/fixtures/$name/src/main.rs \
    --output tests/oracle/receipts/$name.json "$@" # a later --output replaces this one
}
for name in hello_console start_state wide_exit returns faults write_edges write_to_pipes write_partial; do capture $name; done
for name in exceptions exceptions_stack handler_rules image_rules memory_rules waits_many thread_control file_rules unwinding thread_rules timer_rules library_names small_answers more_answers pipes_and_words thread_stops memory_pages; do capture $name; done
for name in handler_edges completion_port completion_port_threads; do capture $name; done
for word in list-raises filter-raises instead no-stack nowhere mxcsr \
  lands-nowhere left-0 left-2 left-3 left-4; do
  capture handler_edges --app-args $word --output tests/oracle/receipts/handler_edges-$word.json
done
for word in fault break raise filter fastfail terminate; do
  capture exceptions --app-args $word --output tests/oracle/receipts/exceptions-$word.json
done
capture exceptions_stack --app-args overflow --output tests/oracle/receipts/exceptions_stack-overflow.json
for word in final-list final-list-always final-frame-always final-filter final-filter-always \
  answers-2 answers-3 answers-4 answers-minus-1 outside odd segments; do
  capture handler_rules --app-args $word --output tests/oracle/receipts/handler_rules-$word.json
done
for word in alone last other-exits; do
  capture thread_rules --app-args $word --timeout 240 --output tests/oracle/receipts/thread_rules-$word.json
done
for word in fail-fast fail-fast-record; do
  capture more_answers --app-args $word --output tests/oracle/receipts/more_answers-$word.json
done
# It waits often, and takes about half a minute.
capture pipe_rules --timeout 120
capture pipe_edges --timeout 120
for word in freed cancelled terminated readers writers; do
  capture pipe_edges --app-args $word --timeout 60 --output tests/oracle/receipts/pipe_edges-$word.json
done
capture pipe_handles
capture pipe_cancels --timeout 60
capture pipe_stops --timeout 60
capture pipe_and_end --timeout 60
capture child_rules --timeout 120
capture start_rules --timeout 120
capture start_files --timeout 120
capture child_lists --timeout 120
capture local_blocks --timeout 60
capture entry_points --timeout 600
capture list_fails --timeout 60
capture ends_inside --timeout 120
for word in begins ends; do
  capture ends_inside --app-args $word --timeout 300 --output tests/oracle/receipts/ends_inside-$word.json
done
capture ends_below --timeout 90
for name in library_numbers version_plain version_manifest first_calls section_waits runtime_calls left_behind; do capture $name --timeout 60; done
for word in ends stops; do
  capture section_waits --app-args $word --timeout 60 --output tests/oracle/receipts/section_waits-$word.json
done
capture left_behind --app-args values --timeout 60 --output tests/oracle/receipts/left_behind-values.json
for word in lock once address; do
  capture left_behind --app-args "watch $word" --timeout 60 --output tests/oracle/receipts/left_behind-$word.json
done
capture left_to_run --timeout 60
capture condition_waits --timeout 60
capture slot_frees --timeout 60
for word in returns five zero twelve meanwhile; do
  capture slot_exits --app-args $word --timeout 60 --output tests/oracle/receipts/slot_exits-$word.json
done
capture slot_others --timeout 60
capture slot_sets --timeout 60
for word in main other; do
  capture slot_ends --app-args $word --timeout 60 --output tests/oracle/receipts/slot_ends-$word.json
done
capture text_flags --timeout 60
capture node_prints --timeout 60
for word in gone pipes names; do
  capture node_prints --app-args $word --timeout 60 --output tests/oracle/receipts/node_prints-$word.json
done
capture node_reads --timeout 60
for word in folder pipes zone memory; do
  capture node_reads --app-args $word --timeout 60 --output tests/oracle/receipts/node_reads-$word.json
done
capture node_spends --timeout 60
for word in title host path depth elsewhere; do
  capture node_spends --app-args $word --timeout 60 --output tests/oracle/receipts/node_spends-$word.json
done
capture own_code --timeout 60
for word in gone three short empty within backwards odd many none; do
  capture own_code --app-args $word --timeout 60 --output tests/oracle/receipts/own_code-$word.json
done
capture step_edges --timeout 60
for word in three changes jumps parts; do
  capture step_edges --app-args $word --timeout 60 --output tests/oracle/receipts/step_edges-$word.json
done
capture late_wakes --timeout 60
for word in failed denies leaves end; do
  capture late_wakes --app-args $word --timeout 60 --output tests/oracle/receipts/late_wakes-$word.json
done
for word in caught itself twice both over; do
  capture slot_leaves --app-args "watch $word" --timeout 60 --output tests/oracle/receipts/slot_leaves-$word.json
done
capture left_to_run --app-args watch --timeout 60 --output tests/oracle/receipts/left_to_run-returns.json
capture fails_inside --timeout 300
capture one_at_a_time --timeout 120
for word in exits forever suspended itself leaves; do
  capture one_at_a_time --app-args $word --timeout 60 --output tests/oracle/receipts/one_at_a_time-$word.json
done
capture pipe_rules --app-args close --timeout 120 --output tests/oracle/receipts/pipe_rules-close.json
capture pipe_rules --app-args suspended --timeout 120 --output tests/oracle/receipts/pipe_rules-suspended.json
for name in tls_rules heap_rules address_waits rust_asks text_rules file_opens null_device winsock_start rust_names what_follows folder_lists last_words end_edges environment_rules machine_says handler_looks left_twice calls_first mutex_edges; do
  capture $name --timeout 60
done
# It waits often, and takes about half a minute.
capture address_rules --timeout 120
for word in value-nowhere other-nowhere; do
  capture address_rules --app-args $word --output tests/oracle/receipts/address_rules-$word.json
done
for word in makes twice; do
  capture last_words --app-args $word --timeout 60 --output tests/oracle/receipts/last_words-$word.json
done
for word in makes crashes terminates; do
  capture end_edges --app-args $word --timeout 60 --output tests/oracle/receipts/end_edges-$word.json
done
for word in fastfail heap raise crashes; do
  capture end_breaks --app-args $word --timeout 60 --output tests/oracle/receipts/end_breaks-$word.json
done
for word in heap crashes caught; do
  capture end_asks --app-args $word --timeout 60 --output tests/oracle/receipts/end_asks-$word.json
done
for word in filter heap again thread returns; do
  capture caught_ends --app-args $word --timeout 60 --output tests/oracle/receipts/caught_ends-$word.json
done
for word in nowhere keeps changes takes puts bad; do
  capture odd_unwinds --app-args $word --timeout 60 --output tests/oracle/receipts/odd_unwinds-$word.json
done
# Each run waits until Windows' own threads have left the program.
capture last_one --timeout 400
for word in another before; do
  capture last_one --app-args $word --timeout 400 --output tests/oracle/receipts/last_one-$word.json
done
# Not with `size-freed`: 19 of 20 runs ended with 0xc0000374, and one said 136 and went on.
for word in size-null size-middle again-freed again-middle long-twice; do
  capture heap_wrong --app-args $word --output tests/oracle/receipts/heap_wrong-$word.json
done
capture tls_rules --app-args terminate --output tests/oracle/receipts/tls_rules-terminate.json
# The end of the last thread can take up to two and a half minutes, as for thread_rules.
capture tls_rules --app-args returns --timeout 240 --output tests/oracle/receipts/tls_rules-returns.json
# The thread that ends the program ends itself, so these may take as long.
for word in leaves stays twice; do
  capture what_follows --app-args $word --timeout 240 --output tests/oracle/receipts/what_follows-$word.json
done
for word in no-filter filter-asks filter-takes nowhere raises-when-left filter-changes-code \
  frame-changes-code filter-changes-registers leaves-all leaves-all-alone; do
  capture handler_ends --app-args $word --output tests/oracle/receipts/handler_ends-$word.json
done
for word in wait vectors; do
  capture thread_stops --app-args $word --output tests/oracle/receipts/thread_stops-$word.json
done
capture late_data --timeout 120
capture late_linked --timeout 120
capture late_libraries --timeout 120
capture late_ends --timeout 240
capture late_delayed --timeout 120
capture late_goes --timeout 240
capture child_ends --timeout 400
capture node_pipes --timeout 600
capture node_again --timeout 240
capture memory_limits --timeout 120
capture full_job --timeout 120
capture socket_options --timeout 120
capture start_info --timeout 240
capture socket_meets --timeout 240
capture socket_bytes --timeout 400
capture socket_ends --timeout 400
capture named_pipes_more --timeout 240
capture delete_rules --timeout 120
capture pipe_operations --timeout 240
capture reads_in_line --timeout 240
capture named_pipes --timeout 240
capture write_rules --timeout 240
capture open_rules --timeout 240
capture rename_rules --timeout 240
capture time_rules --timeout 240
capture copy_rules --timeout 240
capture other_files --timeout 400
capture folder_changes --timeout 400
capture file_locks --timeout 240
capture file_links --timeout 240
capture zones_and_sids
capture node_cpus --timeout 120
capture node_names --timeout 120
capture host_names --timeout 240
capture node_more --timeout 120
capture node_registry --timeout 120
capture node_small --timeout 120
capture adapters
capture late_orders --timeout 120
capture late_orders --app-args exits --output tests/oracle/receipts/late_orders-exits.json
capture echo_cmdline_env --app-args "arg1 arg2" --env CARRICK_TEST=differential_witness
```

| Program | What it asks |
|---|---|
| `late_data` | what Windows does with the `.tls` list of a library that a program loads while it runs: whether it gets a number, what each thread sees as its data, and who hears of what; in a program with such a list and in one without. And what a library hears that loads another one as it begins, if that one needs somebody who hasn't begun. It makes the libraries itself, and a copy of its own file, below the folder for temporary files, and takes them away again. It ends with 9 if something can't be asked, and says what. Then it's no recording. None of its three files with such a list imports anything, and to those Windows gives no number (`late_linked.json`) |
| `late_linked` | what a library's file needs so that Windows takes care of its `.tls` list, if a program loads it while it runs: whether it gets a number, whether its list is called, and what three threads see as its data. One file is the program's own, as the linker made it, and is loaded as a library. The others are made by hand and differ from each other in one thing each. It makes them below the folder for temporary files, and takes them away again. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `late_ends` | what a library can still do with others when it hears that the program ends; who waits while a library begins in another thread; whether an address may lie on two pages if it has to move with its library; and `a.b.says` again, now beside a plain `a.says`. Each library's function says a letter: `a` is `a.dll`, `b` is `a.b.dll`, and `c` is the file `a.b`, which has no `.dll` behind its name. **So `a.b.says` is `says` in the file `a.b`,** whichever of the three is loaded already: the last point divides, and a name with a point in it gets no `.dll`. Each question has a case whose answer is known: a library that does nothing, `GetLastError` and a load of a new library, an address on one page, and `a.says`. If one of those is wrong, nothing is known about its question. It starts itself again eleven times. A wait that is really one takes ten seconds. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `late_delayed` | what Windows does with a list of delayed imports as it loads a library or starts a program, if the library or the function that it names is there, isn't there, or the list itself lies nowhere; and with an import that names the program which loads the library. For each delayed case there is a plain import whose answer is known. It says what is in the file's slot for the function afterwards, and whether the library beside it has come too. It makes 14 libraries and 4 programs below the folder for temporary files, starts the programs, and takes all of them away again. Its own file has to be called `late_delayed.exe`. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `late_goes` | what a library learns about itself when it hears that it goes: by its name, by an address inside of it, its function and its file; what another thread hears meanwhile, and who waits; and whether the program can load and free itself. The library asks the same as it begins, and the program while it's there and when it has gone. For the other thread, `GetLastError` can't wait and a load of a new library must. A wait that is really one takes ten seconds. It makes three libraries below the folder for temporary files, and takes them away again. Its own file has to be called `late_goes.exe`. It ends with 9 if something can't be asked, and says what. Then it's no recording. The last question is about a function of the library that goes: if the output ends before that line, Windows has ended the program there, and that is an answer too |
| `child_ends` | how a program ends its children with itself, and hears of their end, as libuv does it. **Jobs:** making one, which of libuv's four limits it takes, wrong lengths and classes; who can be put into it, with which rights, twice, into a second one too, and after its end; what becomes of the programs in it when its last handle goes, by `CloseHandle` or because its maker ends or is ended, and with which code; whether a member's own child is in it; and what a program hears that closes the last handle of its own job. **Waits:** `RegisterWaitForSingleObject` in the waiting thread and in any, once and again and again, with a time, 70 at once, and what `UnregisterWait` and `UnregisterWaitEx` say before, during and after the function, and to the function itself. **Names:** `NeedCurrentDirectoryForExePathW` with and without its variable, and `K32GetModuleBaseNameW` for a child. The cases whose answer is known are a program without a job, which goes on; one that is told to end, with 5; one that is ended, with 3; and a job without limits. It starts only itself, about fifty times. Each child gives up after a minute, so none stays behind. What isn't likely to happen is looked at for half a second, and what is likely is waited for up to 20 seconds. **It never prints** a path or a program's number. Its first line says whether it was in somebody's job at its start: the answers about a second job have to be read with that. It writes no file. It ends with 9 if something can't be asked, and says what. Then it's no recording. **What may end a program comes last,** wrong handles first and then none at all, and each of these is asked by a program of its own: if Windows ends that one, its code is the answer. The first try had these questions among the others, and it ended after 16 lines with `0xc0000005` in all 20 runs: `SetInformationJobObject` with a null record ends its caller. So that is known, and isn't asked any more. With a letter behind its name it asks only one part: `j`, `w`, `n` or `x` |
| `start_info` | what a new program finds of the `STARTUPINFOW` that it was started with (`GetStartupInfoW`), and above all of the block in `lpReserved2` and `cbReserved2`, in which libuv gives a child its open files: how long it may be, whether Windows cares what is in it, whether it comes along if no handle does, whether the new program's own child gets it too, whether it can be written to, and what the call says if the block isn't there or only half of it is. Then which numbers arrive with which flags, a title, and a word in `lpReserved`. The cases whose answer is known are a block of 40 bytes (`named_pipes`), and a start without one (`first_calls`). It starts itself about thirty times, one after the other, and each one ends at once. **It never prints** a path, or the desktop's name. It writes no file. It ends with 9 if something can't be asked. Then it's no recording |
| `socket_meets` | how two TCP sockets come together on 127.0.0.1 and ::1, with the calls of libuv and of Go in their order: what is there, with the protocol's record; an accept that waits, and one for which somebody stands in the queue already; which addresses both have before and after the two updates, also at a listener for both families; what an accept gets if somebody has come and gone before it; how many can come before somebody accepts, and what the next one hears; a port where nobody listens; what a close does to accepts that wait, to those in the queue and to a connection, and what a cancel does to an accept; which ends bring a packet, for each of the flags of `SetFileCompletionNotificationModes`; mistakes such as a connect without an address; and which addresses can have one port at the same time. Each part has a case whose answer is known, and the head of its source names them, such as an accept with nobody there, which waits, 10061 where nobody listens, and 10048 for the same address twice. **It talks only to itself, and listens only on 127.0.0.1 and ::1,** where `::ffff:127.0.0.1` is the first of them for the other family. 0.0.0.0 and `::` are only bound, so no firewall asks. It looks up no name, and prints no port and no time. If a queue takes 600, it stops and says "at least". It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `t`, `m`, `q`, `r`, `c`, `x`, `f`, `e` or `b`. **One line says "false length 0":** the addresses beside the first accept of all, and true everywhere else. Our explanation, which nobody has checked: `GetAcceptExSockaddrs` comes by its name from `mswsock.dll`, and until then nobody had called the `AcceptEx` that has a name there. The one that Node finds by its number is another function. So the library may not have known yet who does the work. Every later case comes after one of Go's. Go always calls the named `AcceptEx` first, and Node never asks for these addresses. An accept was never over at once, so the part `f` doesn't show what the flag 1 leaves out: `socket_bytes` asks that with reads. That 200 fit into the longest queue is this server's number, and an ordinary Windows may have another |
| `socket_bytes` | how bytes go between two TCP sockets on 127.0.0.1, with the calls of libuv and of Go: reads that are over at once or wait, also with 0 bytes and without a record; how much fits in if nobody reads, what a long send waits for, and what comes behind it; what the other side hears of a `shutdown`, of a close, also with unread bytes and with the linger {1, 0}, and of a program's end; what a cancel does to a read, to a send that is half in, and to all of them, and what is left of the connection; a copy of a socket by `DuplicateHandle` and by `WSADuplicateSocketW`; the end of the thread that began a read, with a port and without one; and which ends bring a packet, for the flags 0 to 3 and for an event with its lowest bit. Its lines are like those of `pipe_operations`, so that the two can be laid side by side. Each part has a case whose answer is known, and the head of its source names them, such as a read of 10 bytes with 3 there, and 1168 if nothing waits. **It talks only to itself, on 127.0.0.1,** looks up no name, and prints no port and no time. How much fits in hangs on the machine, so of a long send it says only 0, "a part" or "all", and of all together whether it's less than a bound. Whether something still waits is looked at after a second. It starts itself four times, and ends two of them. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `r`, `w`, `s`, `c`, `g`, `p` or `e` |
| `socket_ends` | how TCP sockets on 127.0.0.1 end: a `ConnectEx` that is cancelled while it waits, by its record or with all others, and one whose socket is closed meanwhile, with what the record, the port and the next connect say; what the other side hears of a program's end if nothing waits there, if something is unread, if a read waits, and if its bytes haven't been read yet; what it hears of a close while a send or a read of 0 bytes waits, without a copy of the handle, with one that stays, and with one that is closed too; and whether the port can be had again after a close, by a socket without a wish, with `SO_REUSEADDR` and with `SO_EXCLUSIVEADDRUSE`, at once and a second later. A connect waits for certain because it goes to a port that the program itself has and at which it doesn't listen. With a letter behind its name it asks only one part: `n`, `e`, `c` or `b` |
| `named_pipes_more` | what `named_pipes` has left open: what a server reads, writes and sees before anybody has come, with a record and without; what `ConnectNamedPipe` says if somebody has come, written 5 bytes and gone; how long `WaitNamedPipeW` waits with 0, which means the time that was given to the pipe, for a pipe with 3 seconds, one without a time, and a name that has both; the same call for ever; what somebody hears if all are taken and their direction is wrong too; and what somebody hears who waits for a name while its last server goes and a new one comes. The cases whose answer is known are a free pipe, one that is taken, and a name that nobody has any more (`named_pipes`). Each question has a pipe and a name of its own. Whether something waits is looked at after a second, and whatever waits then is ended by what the question is about. **It never prints** a name or a time: of a time it says only whether it was 30 ms at least, or 2.9 seconds. It writes no file and starts no program. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `a`, `g`, `t`, `d` or `n` |
| `delete_rules` | removing files and folders, as libuv, Go and SQLite do it: by a handle with class 64, class 13 and `FileDispositionInfo`, by a name, and with the last handle. Each time it asks whether the name is still in the folder's list, who can open it, whether a new one can be made, and whether an open handle goes on reading and writing. Then: said twice and taken back; the read-only mark; folders with a file, with one that has gone but is still open, and with somebody who has the folder open; a missing right, and somebody who doesn't share; a copy of the handle; another program that has the last one, and ends or is killed; the wrong kind and names that aren't there. The case whose answer is known is a file that goes by its name while somebody has it open, as in `file_rules`. It starts itself as the other program. It makes a new folder below the one for temporary files and takes all of it away again by name, also if something goes wrong. If the folder is there already, it touches nothing. **It never prints a path.** Links, mounted folders and files that are mapped aren't asked. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `h`, `b`, `m`, `f`, `r`, `c`, `w` or `n` |
| `reads_in_line` | a thousand reads in line at a pipe with a name, and one write that has a byte for each: how many are over as soon as the last one is told, and which byte each has. Once only the last one has an event, and once each has one. `pipe_operations` has asked this too, and counted without waiting for a read: on Windows all were over by then, but nobody promises that. The case whose answer is known is one read and one byte. It talks only to itself, writes no file and starts nothing. Every wait has an end after 30 seconds. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `pipe_operations` | operations at a pipe with a name that go on after their call: when a read or a write is over at once and when it waits, reads of 0 bytes, several in line, a long write that is half read, who hears of the end (an event, the handle, a port) and with which status, cancels by a record, of all, by another thread and by a copy of the handle, and what becomes of an operation if the other side, its last handle, its thread or its program goes, or if its thread is suspended. Then `FlushFileBuffers`. The cases whose answer is known are bytes that are there already, a write that fits in, and a cancel where nothing waits. Whether something still waits is looked at after half a second. It starts itself twice, and ends one of the two. **It never prints** a name of a pipe. It writes no file. It ends with 9 if something can't be asked, and says what. Then it's no recording. The flush comes last: if the output ends there, it never ended, and that is an answer too. With a letter behind its name it asks only one part: `r`, `w`, `c`, `g`, `p`, `e` or `f` |
| `named_pipes` | pipes with a name, as Node makes and opens them for `child_process` and `net`: who may make one of the same name, who may open it with which rights, what a third one hears when all are taken (`WaitNamedPipeW`), how the two sides meet (`ConnectNamedPipe` before and after somebody has come, without a record, and four at a port), what the calls say about each side, which names are good, and what a child has of them. Only `DisconnectNamedPipe` is asked beside what Node calls. The cases whose answer is known are a name that nobody has made, a pipe in a plain use, and bytes that come through. It starts itself twice. Something that should wait is looked at after a second. **It never prints** a name, because its own number is in each, or what other pipes the machine has: of the list of all pipes it says only whether its own is in it. It writes no file. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `m`, `c`, `w`, `s`, `n` or `h` |
| `write_rules` | writing to a file, as libuv, Go and SQLite do it: with the right to append only, with and without a place; behind the end, and what is in between; where a handle, another one and a copy are afterwards; new lengths by three calls, also below another handle's place; which right is enough for what; bytes that aren't there, at once or halfway; and two threads that append 2,000 lines each at the same time. The cases whose answer is known are a write in the middle, a read with a place, as in `file_opens`, and the lines of one thread alone. Of the two threads it says only how many lines are whole and in their thread's order, and never which came first. It makes a new folder below the one for temporary files, with two files, and takes all three away again, also if something goes wrong. If the folder is there already, it touches nothing. **It never prints a path.** No file is longer than 300,000 bytes. A full disk isn't asked. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `a`, `e`, `p`, `c`, `r`, `b` or `t` |
| `open_rules` | opening and making files and folders, as libuv and Go do it: each disposition of `NtCreateFile` and `CreateFileW` on nothing, a file, a read-only, a hidden and a system file and a folder, with the number in the status block and what is there afterwards; a file where a folder is wanted, and the other way round; names below a folder's handle; what each right becomes; which rights and shares meet; and which mistake is named if there are two. It works in a new folder below the one for temporary files, and takes it away again. |
| `rename_rules` | giving files and folders another name, as libuv and Go do it: `MoveFileExW` and `NtSetInformationFile` with the classes 10 and 65, with and without the flags to replace and for POSIX; onto nothing, a file, a read-only and a hidden one, and folders; beside somebody who has either file or something deep in the folder open; its own name in other letters; below a folder's handle; what a handle is called afterwards; and which of a file's two names (`CreateHardLinkW`) goes with a delete by its handle, also after a rename. It works in a new folder below the one for temporary files, and takes it away again. |
| `time_rules` | the four times and the marks of files and folders, as libuv and Go set and read them: which call changes which time of a file, of its folder and of the one above; 0, -1 and -2 as a time (`SetFileTime`, `FileBasicInfo`), and the writes of such a handle afterwards; what a new file has, also with a name that was in use just now; and what becomes of a file that is mapped (`CreateFileMappingW`, `MapViewOfFile`) when somebody cuts, deletes, renames or replaces it. **It never prints a time,** but only whether it's the old one, the one that was set, or a new one. Whether a read changes the time of reading is a setting of the volume, so all runs have to be on the same kind of machine. It works in a new folder below the one for temporary files, and takes it away again. |
| `copy_rules` | the three calls around files that Node makes and no other program asks about. `ReOpenFile`: each right, share and flag, on a file, a folder, `NUL`, a pipe and an event, and after the name has gone. `FindFirstFileExW`: each level, operation and flag, and odd names beside `FindFirstFileW`. `CopyFileW`: onto nothing, files with marks, folders and itself, and beside somebody who has either file open. Then what other programs have left open: whether a program starts, a library loads and a folder is listed while somebody has it open; a delete that is said, taken back and said again; a delete by a flag of the open; class 64 with flags that nobody has asked about; a file in memory that is replaced; and which of two mistakes comes first in `MoveFileExW`, `CreateHardLinkW`, `NtSetInformationFile`, `SetFileInformationByHandle` and `SetFileTime`. Each part begins with a case whose answer is known. It starts only a copy of itself, which ends at once. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `other_files` | a program that starts another file. **Who has it open:** the rights and shares that `copy_rules` hasn't asked about, a file in memory to write, and which of two mistakes comes first. **While it runs,** hasn't begun or has ended, and while it's loaded as a library or was: each way to open, write, cut, rename, replace and delete it. **When the call comes back:** whether both handles are there before anybody looks for the libraries, and what follows if one comes, goes or changes after the call. **Folders:** where the new program's libraries are looked for, and a program if there is only a line; each folder alone, then all, and then without the one that was found. **Names:** what Windows takes for the program's name in a line, with blanks, quotes, points and no end. **Heads:** programs and libraries that can't be moved or want an impossible place; each subsystem and its version; each CPU, and a file of 32 bits. **A part that all processes share,** in two runs of one file. Each part begins with a case whose answer is known. It starts only copies of itself and small files that it writes itself. Each part runs in a copy, all of them in one job, and together they have five minutes. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `folder_changes` | who hears of what in a folder (`ReadDirectoryChangesW`), as libuv calls it for `fs.watch`: a file or a folder that is made, written, flushed, cut, read, marked, copied, given another time or name, a second name, moved in and out, or deleted, also while somebody has it open; the same below, with and without the whole tree; and the folder itself. How the news lie in the buffer, also after several changes while nobody reads; a buffer with too little room, and what the next read says; calls with a wrong handle, place or kind of change; and how a read ends if it's taken back, its handle is closed, or the folder goes. Then two edges beside it: whether the folder can go in which a program is, and what `GetLongPathNameW` says, with which libuv looks up each name. After each change it makes a folder as a mark and listens until the news of that come, so "no news" means that something later has been heard. The news of a change are a set, each once and by their names, because Windows promises neither order nor number. Each part begins with a case whose answer is known: a new file, a right read. If another program looks into new files meanwhile, such as a scanner for viruses, there may be news that nobody here has made, so all runs have to be alike. Whether a read of a file is news is a setting of the volume. It works in a new folder below the one for temporary files, and takes it away again. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `c`, `r`, `s`, `w`, `e`, `f` or `n` |
| `file_locks` | locks on a part of a file (`LockFileEx`, `UnlockFileEx`, and the older `LockFile` and `UnlockFile`), as SQLite uses them in Node. **Two locks:** each pair of shared and alone, by the same handle, a copy of it, another handle, and another program; parts that touch, overlap, have no byte, lie behind the end of the file, or go past the last number there is. **What an unlock has to name,** and which of two kinds goes first. **Who may use the file:** reads and writes in the part, beside it and into it, by each handle; a view, a new length, a copy, another name and a delete. **Which handles and arguments** a lock takes. **Waits:** with an event, in the call, and at a port; what comes if it's taken back or its handle is closed; who is next of four; and what the port hears of a lock that came at once. **How long a lock lasts** if a handle is closed or a program ends, and how many one handle can have. What is refused is asked with "fail at once", and a wait that ends has ten seconds for it |
| `file_links` | links by name (`CreateSymbolicLinkW`), as libuv makes and reads them for Node's `fs`. First whether this user may make one: if not, nothing else is asked. **Which targets** a link takes, and where they lead; each flag; onto names that are there. **What each look says** of a link to a file, a folder, nothing, and of one of the wrong kind: by name, in a list, and by a handle to itself and to what it leads to; and what is stored in it. **Opening** through it and itself, with each way to begin. **Links in a row,** and in a ring. **What changes** the link, and what the file behind it: deletes, other names, a second name, copies, marks. The three calls below it, with too little room too. **Junctions.** And what somebody hears who watches the folder |
| `zones_and_sids` | what time it is in another zone (`SystemTimeToTzSpecificLocalTime`), as SQLite asks in Node: with zones of the program's own, so that no line tells the machine's: ahead and behind, with a summer north and south, right before and at each edge, with a summer on two dates, with zones and times that can't be. And the name of a group of users (`AllocateAndInitializeSid`, `FreeSid`), as libuv makes one for a pipe: with 0 to 9 numbers, and its bytes |
| `node_cpus` | about processors, and where libraries lie: how long each processor has worked (`NtQuerySystemInformation` with `SystemProcessorPerformanceInformation`), what the registry says of one (`RegOpenKeyExW`, `RegQueryValueExW`, `RegCloseKey`), and the paths of Windows' own libraries (`GetModuleFileNameW`). The cases whose answer is known are the number of processors from `GetSystemInfo`, the key `SOFTWARE`, and the program's own path. **It never prints** how many processors there are, what they are called, how fast they are, how long they have worked, or how long any of these texts is, but only whether they are as asked for. It opens keys only to read and changes nothing. With a letter behind its name it asks only one part: `t`, `r` or `p` |
| `node_names` | names and addresses where nothing goes over a network: what the machine is called (`gethostname`, and whether `GetComputerNameExW` says the same), what the calls for sockets say to somebody who has none (`bind`, `getsockname`, `setsockopt`, `ioctlsocket`, `closesocket`), and which addresses belong to `127.0.0.1`, `::1` and `localhost` (`GetAddrInfoW`, `FreeAddrInfoW`). It asks some of it before `WSAStartup` too. The cases whose answer is known are `WSAStartup` and a socket of no family, as in `first_calls`, and an address that is written as a number. **It never prints** the machine's name, how long that is, or an address but `127.0.0.1`, `::1` and the two that mean all of a machine's own: any other one is called `another one`. It never has a socket. **No name goes to a server:** only `localhost` is looked for as a name, and that stays in the machine. If the machine's own list of names says something else about `localhost`, take another machine. The lines "as the machine is set up" depend on whether it has an address of that family, so all runs have to be on one machine. The last five questions have no place or less than no room: if the output ends before them, Windows has ended the program there, and that is an answer too |
| `host_names` | the rest about names and addresses, after `node_names`, as libuv and Go ask for it: how an address may be written, `localhost` in other letters and with a point behind it, which kinds, protocols and flags go together, and which port a service has (`GetAddrInfoW`); which name and service belong to an address, how much room they need, and how long the address has to be (`GetNameInfoW`); and what both say before `WSAStartup` and after the last `WSACleanup`. The cases whose answer is known are `127.0.0.1` with the port 80 in both directions, and what `node_names` says of a kind and a family that nobody has. **No question goes to a server:** looked for are only `localhost`, the machine's own name and no letters at all, which mean the machine itself, and a name is wanted only for `127.0.0.1` and `::1`. Every other text and every other address is asked for as a number. **It never prints** the machine's name, how long that is, or its addresses, but only whether a name is the one that `gethostname` has. It never has a socket and writes no file. It starts itself five times, for the questions that could end a program. If `localhost`, or the name of `127.0.0.1`, is something else in the machine's own list of names, take another machine. The lines "as the machine is set up" depend on whether it has an address of that family, so all runs have to be on one machine. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `b`, `t`, `n`, `w`, `s`, `r`, `l` or `c` |
| `node_more` | the next small functions for Node's own tests: random bytes (`SystemFunction036`), how urgent a thread is (`GetThreadPriority`, `SetThreadPriority`), short names of files (`GetShortPathNameW`), how large a volume is (`NtQueryVolumeInformationFile` with `FileFsFullSizeInformation`), a store of certificates that isn't there (`CertOpenStore`, `CertEnumCertificatesInStore`, `CertCloseStore`), names of addresses that nobody knows (`SymInitialize`, `SymFromAddr` and others of `dbghelp.dll`), which libraries a program has (`K32EnumProcessModules`), and two edges of `node_registry`: how long a key's name may be, and which right is enough to ask for a class. Each part has a case whose answer is known: 16 bytes that change, a value that it sets and reads back, a name that is short already, a file on a disk, a new store in memory, a name that nobody has written differently, itself as the first in the list, and a name of 254 letters. **It never prints** a random byte, a path of the machine, a number of its volume, how many libraries there are, or anything about a certificate. It opens stores only if they are there, and only to read, and looks into none but the empty one in memory. It makes one folder below the one for temporary files and takes it away again. It changes only its own class and threads, and puts them back. If a line says that `crypt32.dll` or `dbghelp.dll` isn't there, the machine has none, and that part is not answered. Whether long names get short ones depends on the volume: the line about a file with a longer name shows it. The last two questions have no place for the name: if the output ends before them, Windows has ended the program there, and that is an answer too |
| `node_registry` | small functions for Node's own tests: a key of the registry that isn't there (`RegOpenKeyExA`, and `RegOpenKeyExW` beside it), dates as counts of time (`SystemTimeToFileTime`), how long a thread has had a CPU (`GetThreadTimes`, `QueryThreadCycleTime`), and how urgent a program is (`GetPriorityClass`, `SetPriorityClass`). Each question has a case whose answer is known: the key `SOFTWARE`, 1601-01-01 and 1970-01-01, a thread that works until its time has grown and then sleeps, and a class that it sets and reads back. It opens keys only to read, reads no value and changes none. All other keys have names that nobody gives one, and it doesn't say whether a key is there that c-ares wants. It changes only its own class, and puts it back. It has each class above that of others only for as long as it takes to ask for it. **What it reads after it has asked for real time depends on who starts it:** without the right for that, it's the class below. Of a time it says only how it stands to another one, with a tenth of a second to spare where two clocks meet. It writes no file and starts no program. The last three questions have no place for the key: if the output ends before them, Windows has ended the program there, and that is an answer too |
| `adapters` | which network adapters there are (`GetAdaptersAddresses`): with no room, too little and much of it, for both families and for each, with each flag, and with arguments that can't be. Each line has the error and the last error, whether the length has changed, and whether something was written. The known case is the adapter of type 24, on which a program reaches its own machine: whether it's there, and whether it has 127.0.0.1 and ::1. It writes no file, starts nothing, makes no socket and sends nothing. It never prints an address, a name, how many adapters there are or how long the answer is. The last four questions have no place for the length: if the output ends before them, Windows has ended the program there, and that is an answer too |
| `node_small` | small functions for Node's own tests: which of two texts comes first (`CompareStringOrdinal`), how long the machine has run, what time it is there and by its zone, and in which folder a new program begins, for the names that `start_rules` hasn't asked about. Each question has a case whose answer is known: `abc` against itself, a wait of a second by another clock, a time that is an hour off, and the whole path of a folder. It goes through all 65,536 units of UTF-16 and names those letters whose large form isn't the one that our own rule has: each such line is an answer about Windows' table. Of a clock it says only whether it fits another one, with half a second to spare. It makes a folder with two others and two empty files below the folder for temporary files, starts itself in it some twenty times, and takes all of it away again. It never prints a path but what is behind that folder. The last eight questions are about texts at null: if the output ends before them, Windows has ended the program there, and that is an answer too |
| `late_orders` | who begins, who goes and what the first load says, if a library loads another one as it begins and somebody says no; and whether `a.b.says` is `b.says` in `a.dll` or `says` in `a.b.dll`. With the word `exits`: a thread loads a library that takes 3 seconds to begin, and the first thread ends the program meanwhile. It ends with 9 if something can't be asked, and says what. Then it's no recording. With the word its folder stays. About `a.b.says` Windows found nothing in all three cases, because it looks for a file `a.b`, and the program makes none (`late_ends`) |
| `start_state` | the registers at the entry point |
| `wide_exit` | whether all 32 bits of an exit code arrive, and with which sign |
| `returns` | whether a process ends with what its entry point returns |
| `faults` | the exit code after a fault that nobody handles, and whether anything goes to the error output |
| `late_libraries` | how libraries that a program loads while it runs are counted; who hears of their start and of their end; what other threads see while a `DllMain` runs (they were all new threads, and none of those can begin meanwhile; so "back once DllMain goes on" says nothing about the call itself, and `late_ends` asked again with a thread that was there); what follows if one says no or a file is missing; two files with one name; and what happens to all that as the program ends. It makes the libraries itself below the folder for temporary files, and takes them away again. It starts itself three times. It ends with 9 if something can't be asked, and says what. Then it's no recording |
| `write_edges` | what `NtWriteFile` answers if something is wrong, in which order it looks, and when it writes the status block |
| `write_to_pipes` | the same for a pipe that nobody reads, and for the end that is only for reading. Our own libraries can't run this one yet |
| `write_partial` | what `NtWriteFile` answers when only the first part of the buffer is mapped, on a file and on a pipe |
| `exceptions` | what a program hears of its own faults: the record, the registers, and who is asked in which order. With a word it ends in that way, and the exit code is the answer |
| `exceptions_stack` | what happens if a program writes far down its stack, or uses all of it. With `overflow` it ends there |
| `handler_rules` | the edges of handling an exception: a list of handlers that changes while it is asked, an exception that can't go on, answers that no handler may give, a stack pointer that is unusual, and which registers count when the program goes on |
| `image_rules` | what Windows takes for a good program file: relocations at unusual places, tables that end with their section, and sizes that aren't right. It makes small files, loads each as a library and starts it as a program. |
| `memory_rules` | where a reservation lies, what each call refuses, guard pages, views of a section, and the page with the clock |
| `memory_pages` | `VirtualAlloc`, `VirtualFree`, `VirtualProtect` and `VirtualQuery`: where memory lies, what each call refuses, two regions side by side, what each protection allows, guard pages, each bit that can go with `MEM_RESERVE` and `MEM_COMMIT`, and an answer that lies in the page that changes |
| `waits_many` | waiting for any or all of several objects: which index, what is taken, and mutexes whose owner has ended |
| `thread_control` | suspending a thread, its registers, asynchronous procedure calls, and ending it |
| `file_rules` | names without case, forbidden names, sharing, and deleting or renaming what is open |
| `unwinding` | what one step up from a frame does to the registers, what a handler hears about its frame, and what a frame gets back when it takes an exception. Also an exception while another one is on its way |
| `thread_rules` | what a thread begins with, how large its stack is, its exit code, and its slots for thread-local data. With a word it ends the first thread before the process, and the exit code is the answer |
| `pipes_and_words` | reading from a pipe, also where nothing is yet and where nobody writes any more, how a file was opened, the current folder, and whether an error has words. The words are Microsoft's, so it prints only how long they are and how they end |
| `pipe_rules` | how much goes into a pipe while nobody reads, what a write hears that is longer than that, whether two long writes mix, which of two readers goes first, and an end with two handles. With the word `close` somebody closes the handle on which a thread waits. With `suspended` a thread is suspended in the middle of a long write, and another one writes to the same pipe |
| `tls_rules` | the data that each thread has of its own because the program's file says so: what it begins with, where it lies, and which functions of the program hear of a thread's beginning and end. With the word `terminate` the program ends itself, and with `returns` its entry point returns |
| `heap_rules` | blocks from the heap of the process: where they lie, how long they are, what stays when one becomes longer or shorter, and what is refused |
| `address_waits` | a thread that waits until somebody says that a value has changed: which lengths and places are allowed, who wakes whom, and in which order. It waits often, and takes some seconds |
| `address_rules` | the same with 1, 2 and 4 bytes, at odd places, and with sleepers of different lengths at one place. Also what a thread hears that was woken while it was suspended, and whose time was over then. With `value-nowhere` or `other-nowhere` one of the two addresses is where nothing is, and the exit code is the answer |
| `rust_asks` | what else a program with Rust's standard library asks: text in UTF-8 that is damaged or doesn't fit, which error belongs to which status of `ntdll`, and libraries with names such as `api-ms-win-core-synch-l1-2-0.dll` |
| `text_rules` | more about texts in UTF-8: damaged ones that don't fit, bytes that no letter has, the other names of the code page, and places that aren't there |
| `file_opens` | opening and reading a file as a Go program does: which names it finds, which error each mistake is, what a handle and a name say of a file and a folder, reading from a place and behind the end, and whole paths. It works in a folder of its own and takes it away again |
| `null_device` | the device that takes everything and has nothing, `NUL`: which names mean it, how it can be opened, and what each call says of its handle, also with `OVERLAPPED` and a port |
| `winsock_start` | how a program begins with sockets (`WSAStartup`): which version it gets for the one that it wants, and what the record says. It opens none and says nothing of the machine's network |
| `what_follows` | what comes after something has gone wrong: where a file's next read begins after one that had no place for its bytes, and what two handles of one file share. With the word `leaves` a function of its file calls `ExitThread` while `ExitProcess` runs, with `stays` another thread is there too, and with `twice` it gives a block of the heap back twice |
| `folder_lists` | the names of a folder through its handle, as `os.ReadDir` of a Go program asks: how they come in pieces, what too little room does, and where a list begins again. Also what a handle says of its volume. It works in a folder of its own and takes it away again |
| `last_thread` | **no recording, a person runs it and reads it.** With which code a program ends whose last thread returns 5 from the entry point: 0 in 39 of 40 runs, after more than two minutes, and 5 in one, at once. So Windows has two answers to this question, and `last_one` asks a clearer one. `carrick-oracle-capture --runs 40 --timeout 240` prints the code and the time of each run |
| `last_one` | with which code a program ends if its threads return. It first waits until it has only one thread, because Windows seems to have some of its own in a new program, and that takes some minutes. Without a word the only thread returns 5, with `another` a second one returns 6 after it, and with `before` a second one returns 6 first |
| `last_words` | what the function of a program's file finds when it hears that the program ends: whether three other threads have gone by then, and with which code. With `makes` it makes a new thread, and with `twice` it calls `ExitProcess` once more, with another code |
| `end_edges` | the edges of a program's end: whether one of 40 threads hears that another one has ended with the program, and with which code. With `makes` the function of the program's file makes a thread then, with `crashes` it reads where nothing is, and with `terminates` it calls `TerminateProcess` |
| `end_asks` | who hears what if something goes wrong while a program ends: with `heap` what the heap's calls give back for blocks that they don't have, with `crashes` whether a vectored handler, a frame and the filter are asked, and with `caught` what follows if the frame takes the exception |
| `end_breaks` | with which code a program ends that breaks on its way out of `ExitProcess(5)`: with `fastfail` it says `int 0x29`, with `heap` it gives a block back twice, with `raise` it calls `RaiseFailFastException`, and with `crashes` it reads where nothing is. The lines say whether its filter and the next function are asked |
| `pipe_edges` | the edges of a pipe: whether a waiting write has its bytes in the program's memory or already in the pipe, which sizes a pipe can have, how a handle says that a child inherits it, and two readers with one handle. With `freed` the memory of a waiting write is given back, with `cancelled` its thread is told to stop (`CancelSynchronousIo`), and with `terminated` the thread is ended, and a waiting reader's too. With `readers` the first of two readers is suspended, and with `writers` a write waits behind another one. Without a word it ends with 0xc0000005, where it asks for a pipe without a place for the second handle |
| `pipe_handles` | what `pipe_edges` asks behind that: who inherits a pipe's handles and how that is changed, a write of no bytes at a full pipe, and two readers with one handle |
| `pipe_cancels` | what `CancelIoEx` does to the calls that wait at a pipe when it gets the handle alone, as from Go's `Close`: a write of which nothing, a half or nearly all has been read, and two reads by one handle |
| `pipe_stops` | what a read or a write of a pipe says if its thread is suspended and somebody cancels it, alone or together with bytes that come or the last writer's end. Each step has a thread of its own, and nothing is guessed from time: Windows says how each thread is. It ends with 9 if something takes longer than ten seconds, and says what that was. Then it's no recording |
| `pipe_and_end` | a program that ends while one of its threads waits in a write to a pipe. It starts itself again, reads what is left, and says how much that was. The second one ends by itself or with `TerminateProcess` |
| `child_rules` | what a program hears of another one that it has started: its exit code before and after the end, which handles it has, whether a pipe that only it had is over as soon as its end is known, and whether it goes on when whoever started it has gone. It starts itself more than 200 times |
| `caught_ends` | whether a frame around `ExitProcess` can take an exception out of a function that hears of the end. It can't: with each of the five words the program ends there with 5. So what the words were meant to ask, the filter, the heap, a second `ExitProcess`, a new thread and an ordinary return after that, never comes |
| `child_lists` | what follows if the list of handles for a new program is odd: one that comes twice, null, a closed one, the program or the thread itself, and an empty list. And which standard handles a new program finds if nobody names them, or names nothing. It starts itself about 20 times. The new program's exit code has a digit for each of the three: 1 for the number that it was told, 2 for null, 4 for -1, and 8 if there is something |
| `local_blocks` | what `LocalAlloc` and `LocalFree` say as Go calls them: a block of 72 bytes, one with zeros, a long one, one without a byte, one that is too long, and null. `LocalFree` with a wrong address isn't asked: a program that does so may end, and nobody on our way does it |
| `entry_points` | when the libraries of a program hear of its start, of its threads and of its end, and in which order; what follows if one says no or fails; which file is taken for a name such as `version.dll` or `ucrtbase.dll` if one lies beside the program; and what a program ends with if a library is missing or damaged. It makes about 40 small programs and their libraries itself, starts them, and takes them away again. Each question has a folder of its own below the one for temporary files |
| `odd_unwinds` | odd turns of an unwind: with `nowhere` a call of address 0x1000 and one of address 0 that a frame takes, with `keeps` which registers a frame has after an exception out of the function that is called first, with `changes`, `takes` and `puts` what follows if a frame between changes the record, and with `bad` what follows if the function gives back an address without code |
| `ends_inside` | who still hears of anything if a function that hears of a program's start calls `ExitProcess`. With `begins` and `ends`, one that hears of a thread's beginning or end calls `ExitThread`. With `returns`: who hears that a program ends which only returns; that one isn't recorded, as said below. It makes small programs and libraries, as `entry_points` does |
| `ends_below` | a thread calls `ExitThread` below a frame that takes exceptions, and the function that hears of it fails: does the thread go on, and can others begin and end?. Its source still names `ends_inside.exe frame`, which is gone: a recorded source stays as it was |
| `list_fails` | the first of two functions in the program's own `.tls` list fails as the program starts, as a thread begins and as one ends: does the second one hear, and is the filter asked? |
| `fails_inside` | what follows if a library's function or entry point that hears of a program or of its threads has an exception that nobody takes: who behind it still hears, how the program ends, and whether another thread still begins and ends. It makes small programs and libraries, as `entry_points` does |
| `one_at_a_time` | whether the functions that hear of a program's threads run one at a time, and who waits for them: other threads that begin or end, `GetModuleHandleW`, `GetProcAddress`, `LoadLibraryW`, or whoever makes a thread. Each word is a case that may leave the program standing for good: `exits`, `forever`, `suspended` and `itself` ask whether `ExitProcess` waits for such a function in another thread, and `leaves` what follows if a function ends its own thread. A program that still waits after 30 seconds says so and ends with 9. Without a word it takes up to 40 seconds |
| `start_files` | what `CreateProcessW` says of a file that is no program: empty, a text, or a program with one mistake, each with three last errors from before, with a list of attributes and without |
| `start_rules` | how a program starts another one, as Go's `os/exec` does: with which error a file doesn't start, which command line, environment and folder the new one finds and how long the line may be, which times it has while it runs and after its end, and what the list of attributes and four flags do. It makes a folder of its own below the one for temporary files, with a copy of itself, and takes it away again |
| `environment_rules` | the words of a program's environment: a name that isn't there, too little room, new, changed and empty ones, and which names there can be. It sets its own names and lists no others |
| `machine_says` | the machine's time zone (run it where the clock is on UTC), how long the computer's names are said to be, the list of processes, and the list of a program's libraries. The names themselves stay on the machine |
| `handler_looks` | what a frame's handler sees of the flags and registers that the first handlers changed, which of them the program has afterwards, and how far below the failed instruction each handler begins |
| `left_twice` | what a frame's handler finds in the word that it keeps for itself (`ScopeIndex`): when it's asked, when its frame is left, and both again after an exception has come out of it. With that word a `__finally` knows that it has run |
| `calls_first` | an unwind whose record names a function (`STATUS_UNWIND_CONSOLIDATE`): when it's called, where the program goes on if it says so or if the record names none, and who hears of an exception that comes out of it |
| `mutex_edges` | the edges of a mutex: its names and how long they can be, one that its owner left behind in a wait for several, and who gets it when three wait and the first of them is suspended, or all three are. It waits often, and takes some seconds |
| `heap_wrong` | what the heap says of a block that it doesn't have: `HeapSize` and `HeapReAlloc` of one that has been given back and of an address inside a block, `HeapSize` of nothing, and a long block that is given back twice. Each word is one question, because the program may end with it |
| `rust_names` | what every program with Rust's standard library names, whether it uses it or not: a mutex with a name, which thread may let it go, a thread's own registers (`RtlCaptureContext`), and `NtReadFile` with one thing wrong after the other |
| `handler_ends` | how a program ends when nobody takes its exception: which frames hear of it, whether the filter is asked again, and with which code it ends. Each word is another way |
| `timer_rules` | when a timer is due, when it's due again, and what setting and cancelling it does. `timer_rules.exe early` counts what ends before its time. That is for a person to read, and no recording |
| `library_numbers` | which numbers the documented functions of `ws2_32.dll` have. It calls none of them |
| `version_plain`, `version_manifest` | which version `VerifyVersionInfoW` knows, without a manifest and with one that names Windows 10 |
| `first_calls` | what libuv calls as it starts: how the program was started, a critical section, a semaphore, a library by its name, six functions of `ntdll.dll`, how Windows was started, and a socket that can't be |
| `section_waits` | a critical section that several threads want: what its fields say meanwhile, who goes first, and the last error. With `ends` another thread has it as the program ends, and the program wants to enter it then. With `stops` one of two that sleep is suspended before the section is free |
| `runtime_calls` | what Node's start calls: more ways to make a critical section, slots with a function that hears of a thread's end, the command line in short letters, code pages, small locks, conditions, work that is done once, and which library is where |
| `left_behind` | what a thread leaves behind. Without a word: slots with a function (`FlsAlloc`), who hears of a value and in which order, and before or after the program's own list. `values`: the same as the program ends. `lock`, `once` and `address`: a thread that is gone has a small lock or has begun some work, or nobody will wake a sleeper, and the program wants it as it ends. The program starts itself for these three (`watch`), and says so if that never ends. Its words `returns`, `stops` and `back` have no recording. For `stops` Windows doesn't say the same each time, and the other two didn't end within 60 seconds |
| `left_to_run` | one of two that sleep for a condition or a small lock is suspended before the wake: is it for the other one? With `watch`, whether a program ends whose only thread has ended itself, and what its slots hear of that |
| `condition_waits` | how a thread waits for a condition with a critical section, also if it has entered twice, and with a small lock that it shares |
| `node_prints` | what Node's program calls until `node -p` has printed its answer: random bytes the old way (`CryptGenRandom`), a provider of events, its own stack, `timeGetTime`, how much memory there is, the user's language, a table for code that it has written itself, memory that doesn't matter any more (`MEM_RESET`), a key that isn't there, what its handles may do, a thread that ends with its library, and its processors. `gone`: a provider and a way to random bytes are used after they were given back. `pipes`: what both ends of a pipe may do, and which modes they take. `names`: memory that has a name |
| `node_reads` | what Node's program asks once its script comes from a file: what a handle says of its file (`FileAllInformation`) and of the volume below it. `folder`: what is in a folder, as libuv lists it. `pipes`: what the ends of a pipe say of themselves. `zone`: the time zone and the user's country, as ICU asks. `memory`: how much memory the program has, and what it has read and written |
| `node_spends` | what Node's program asks for a date, for what it has used, and for names: a list that threads share (`InterlockedPushEntrySList`), the day that a count of time means, the time of the process, and the processor. `title`: the title of a console, for a program without one. `host`: the machine's name. `path`: the whole path of an open file. Two belong to exceptions and threads: `depth`, how much of the stack an exception takes before the first handler, and `elsewhere`, what a thread has in its registers that was put elsewhere while it waited |
| `own_code` | code that a program has written itself, with a table of its functions (`RtlAddGrowableFunctionTable`): who is found in it, which ranges can have a table beside another one, and how a stack is walked, an exception is raised and a frame is left with such code in the middle. With a word, one more question that may end the program. `gone`: the memory goes back while its table is still there. `three`: a table with three functions. `short`: a range that ends before its function does. `empty`, `within`, `backwards`, `odd`, `many` and `none`: a second table with something odd about it |
| `step_edges` | unwind data of version 2, step by step through an epilogue. `three`: a version that nobody has. `changes`: a handler changes registers of the frame that stays. `jumps`: `RtlRestoreContext` with the code for a long jump. `parts`: whom `RtlLookupFunctionEntry` finds in a later part of a function. Its words `depth` and `elsewhere` say something else in each run, so they have no recording, and `node_spends` asks the same in another way |
| `late_wakes` | work that is done once (`InitOnceExecuteOnce`) and says itself that it's done. `failed` and `denies`: it says one thing and returns the other. `leaves`: an exception leaves the work. `end`: the program ends while a thread sleeps for a condition, and a function of the program uses the condition once more |
| `text_flags` | which flags `MultiByteToWideChar` and `WideCharToMultiByte` take for the program's own code page, UTF-8 and Western European, with a good and a damaged text |
| `slot_frees` | who waits for a slot's function (`FlsAlloc`): `FlsFree` while a thread that ends stands in it, and a thread's end while `FlsFree` stands in it. And who hears of a value that is set after the function has run |
| `slot_leaves` | how a slot's function can be left, and what `FlsFree` does then. It starts itself with one of these words: `caught`, by an exception; `itself`, it gives its own slot back; `twice`, two threads give one slot back; `both`, two functions give back each other's slot; `over`, the program ends meanwhile. Its word `exits` isn't recorded: the function ends its thread and is called again until the stack is full, and how often that is differs from run to run |
| `slot_exits` | what happens if a slot's function ends its thread, the first few times that it's called: how often it hears the value, what its slot says, what a second slot hears, and whether `FlsFree` on another thread comes back. Its words: `returns`, never; `five`, five times; `zero` and `twelve`, the same with its slot set to that before; `meanwhile`, once, with `FlsFree` during the second call |
| `slot_sets` | a thread sets a slot while another one gives it back, and ends after that: does anybody hear of the value, and does the slot's next owner find it? |
| `slot_others` | whether `FlsFree` waits for a thread that ends and stands in another slot's function, and what happens if that function gives another slot back |
| `slot_ends` | what happens if a slot's function ends the whole program with `ExitProcess`, the first three times that it's called. `main`: the first thread has the values and ends the program. `other`: another thread has them and returns |
| `library_names` | how libraries and functions are found by their names, and what each mistake is called |
| `more_answers` | what else a Go program asks: all of its environment at once, a line for a console, how errors are reported, what the CPU can do, a thread's priority, a timer without a name from the function for short letters (`CreateWaitableTimerA`), which Windows it is, and libraries by their whole paths. With a word it ends with `RaiseFailFastException`, and the exit code is the answer |
| `small_answers` | small things that a Go program asks before its first line: error mode, kinds of handles, control handlers, and what a process is told about the machine |
| `thread_stops` | what another thread can do to a suspended one: which parts of its registers a question fills in, which a change touches, what is refused, and calling a function in the middle of a loop, as a Go program does. With `wait` it moves a thread that is in a wait. With `vectors` it asks about the upper halves of the long vector registers, so the machine needs a CPU with AVX |
| `handler_edges` | the settings with which a handler begins, a handler that fails or raises an exception itself, and a program that goes on, or lands, where it can't. With a word it ends in that way. Its word `fails-too` isn't recorded: a handler fails each time until the stack is full, and the program ended with `0xc0000094` in 10 of 20 runs and with `0xc0000005` in the others |
| `completion_port` | a completion port without a file: the order of its packets, several at once, a time limit, and what each mistake is called |
| `completion_port_threads` | the same with several threads: who wakes, and what a thread hears whose port is closed |
| `full_job` | what a program hears if there is no room for another program or thread. **A job for one program:** two children join, the first ends, and a third one joins; for each, whether it goes on. **This program in a job for two:** a child starts, a second one and the same once more, then three threads with stacks of different kinds, and after the first child's end another one while that one's handle is still open. **A job with 64 MiB for each program:** it takes all of it, page after page, and asks for the same three threads, before, with nothing left and with 4 MiB back. The cases whose answer is known are the first one that joins, the first child, and the threads while there is memory. Microsoft's page says that a program which is one too many is ended as it joins, so only children join a full job. Nobody leaves a job, so the last one comes last. A thread without memory is the one question that could end the program: if the output ends before "one MiB after the other", that is the reason, and an answer too. It starts only itself, and a child ends by itself after a minute. It takes about ten seconds and writes no file. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `j`, `p` or `t` |
| `socket_options` | a TCP socket before anybody connects, with the options of libuv and Go: which family, kind and protocol go together; what each option says at a new socket for IPv4 and IPv6, and at one that listens; what `getsockopt` says with too little room and with too much; what `setsockopt` takes, with lengths from 0 to 8, and what the option is then; an option and a level that nobody knows; which options a socket takes once it's bound and once it listens, `SO_REUSEADDR` and `SO_EXCLUSIVEADDRUSE` one after the other, `listen` without a port and again; which lengths and families `bind` takes, and `getsockname`; `ioctlsocket`; and `WSAEnumProtocolsW`, as Go calls it and with too little room. The cases whose answer is known are a new TCP socket, its kind, which is 1, and a good address. **Nobody ever connects, and nothing is sent.** A socket is bound to 127.0.0.1 or ::1 only, and no line has a port. The numbers and services in the list of protocols, and the sizes of the buffers, may be facts about the one image. It starts nothing, writes no file and takes no time. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `k`, `d`, `l`, `s`, `u`, `b`, `a`, `i` or `e` |
| `memory_limits` | three things, and Node's own tests need the first and the last. **16 TiB of memory,** which fit into a program's addresses and which no machine has: reserved, committed at once, committed where they are reserved, in part and all again, past the end of a region, with other protections, and from the heap. What is behind the error is asked too: whether the pages that were there before still are, and with which protection. **The limit of a job,** for each program and for all together: what counts, and what is given back. **Names of blanks and points** (`" "`, `". "`, `".\\ "` and others): a file and a folder with such a name, its attributes, and the whole path. The cases whose answer is known are a reservation that is there, a first page that can be committed afterwards, 64 of 256 MiB in the job, error 3 for no name at all, and `C:\` for a point. It touches only one page, starts nothing and writes no file. The exact limit isn't asked, because a page file may grow. With a letter behind its name it asks only one part: `m`, `n` or `j` |
| `node_again` | four small things that Node needs. **`WideCharToMultiByte`** with a place for "was a letter replaced", for UTF-8 under each of its numbers. **`FormatMessageA`** beside the W form: into the program's own room, into a block that the function gives, and for a text of the program's with something put in. **`OpenProcess` by number:** a grandchild, the one that started the caller, the child of another child, numbers right behind a program's, and a program that has ended while somebody still has a handle of it. **`NtQueryInformationProcess`** for a program's number and its maker's. **`OpenFileMappingW`** for names that nobody has. The cases whose answer is known are 0 for "replaced" in a good text, the numbers of letters of the W form, an exit code of 259 while a program runs, and 5 for a program that is told to end. It starts only itself, three times, writes no file, and never prints the words of Windows or a number of a program. It ends with 9 if something can't be asked, and says what. Then it's no recording. With a letter behind its name it asks only one part: `c`, `w`, `p` or `m` |
| `node_pipes` | the rest of what libuv needs for a child's pipes. **Items:** `QueueUserWorkItem` without a flag and with the one that libuv gives (for a long time): in which thread, 70 that wait at once, one that waits for another, and 2,000 short ones. **A read of 0 bytes** at a child's side and at an end of `CreatePipe`: cancelled with `CancelSynchronousIo` while it waits, after it and before it. **`FlushFileBuffers`** at both, until all is read or the other side goes. **What an end says of itself:** `GetNamedPipeHandleStateA` beside the W form, the rights, the name and the local information, also while a read waits there. **What may end a program comes last,** each asked by a program of its own: wrong handles, 13 other flags, an item that ends its thread, one that reads where nothing is, a program that ends while items wait, and an item without a function. The cases whose answer is known are an item that runs in another thread, a state of 0 for a pipe with a name, 1168 for a thread that waits for something else, and 5 for a program that is told to end. It starts only itself, 32 times, writes no file, and never prints a name, a path or a number of a program or a thread. It ends with 9 if something can't be asked, and says what. Then it's no recording. **A code of 9 behind a question isn't one either.** With a letter behind its name it asks only one part: `q`, `c`, `f`, `s`, `b` or `x`. `l` isn't in the recording: it asks for 600 items at once, to see a limit. **A person ran `node_pipes.exe l` by hand,** three times on the same Windows, and it said the same each time: `queued 600, so many run at once 600, in so many threads 600`, then `over 600, and each ran once yes`, with the code 0. The page's 512 didn't show. A test compares ours with these lines |
| `waits_called` | **no recording, and nobody needs one.** It asks our own kernel what `child_ends` asks behind the point where that one stops here. Its lines have to be those of `child_ends.json` |
| `starts_one` | **no recording, and nobody needs one.** It starts one file as its own line says, and ends as that one does. `other_files` has asked Windows about each of these starts |
| `clock_steps` | **no recording, a person runs it once and reads it.** It measures how often the clock moves in the page that every program can read, and how far: alone, with every CPU busy, and with a period of 1 ms if this Windows has that. It takes about a minute |
| `image_ends` | **no recording, a person runs it once and reads it.** It starts a file whose last list has no end before the image's end, again and again, and says how each of them ends. Without a word that's the import directory, and with the word `names` a list of names. It takes up to twenty minutes |

**What is easily misread in these recordings**
- Some answers are facts about the one image that all of them come from, and no rules of Windows: the version `10.0.26100`, `C:\` as the current folder, that there are no German words for an error, how many characters the English ones have, and which libraries lie in the system's folder.
- `more_answers`: "a library that nobody has loaded" was there already. The program itself had loaded it a moment before, by its whole path. So the lines below that one say nothing about a new library.
- `pipes_and_words`: "error 50" after a read on another thread that worked. The thread never sets its last error before the read, and a new thread on Windows begins with 50 (`thread_rules.json`). So it's most likely left over from there, and `ReadFile` has set nothing.
- `pipes_and_words` says at its top that it prints only how long the words are and how they end. There is one line more: with little room, it prints the first character that Windows left there, `0x54`.
- `clock_steps`: with every CPU busy, the longest step was about 26 ms. The thread that measures shares its CPU then, and sees nothing while it waits for its turn. So this doesn't show that the clock stood still.
- `start_files`, and "an empty file" and "a text" in `start_rules`: "error 777" is no error of Windows'. The program sets its last error before each call, and here Windows starts nothing and leaves that number as it was. So with 0 before, a program hears that nothing went wrong. It does that in our image for twelve files that are no programs. Only a library says 193, and a program for no subsystem 129. An "error 5" there is such a number from before too, and no "access denied".
- `end_asks-heap`: "error 777" is the number from before too. It stands beside a call that worked.
- `entry_points`: Windows has threads of its own in each new program, and the libraries hear of those too. How many there are is luck, so the program leaves out what they heard. The program's own new thread is told to the libraries in an order that isn't always the same: in 19 of 20 runs it varied within 40 starts, and in one it didn't. So these lines are sorted by letter, and nothing is said about that order. The two questions that begin with "forty times" say the orders at the program's start, at a thread's end and at the program's end: a small letter is an entry point, and a large one a function in a `.tls` list. "The program returns" can take minutes, because the program lives until Windows' own threads have gone. It ends with the number of its last thread, and which one that is is luck: 8 in 18 of 20 runs, and 0 in two that took two and a half minutes. So the program writes one sentence for these two numbers, and any other number as it is.
- `odd_unwinds`: whose number a frame hears depends on who was before it. With `takes`, frame 2 hears 0x80000029 and frame 1 0xe0000001, because frame 2 has changed the record between the two.
- `ends_inside returns` has no recording: Windows has two answers. A first version waited for each program's end. In 14 of 20 runs the program lived more than two minutes longer than in the others, and its own `.tls` function heard of the end, as the last line. In 6 it ended at once, and that function heard nothing. The version that we keep ends a program after three seconds and starts it again until its own thread is the last, at most 40 times. For the first question that never came in 8 of 20 runs, and for the second in 13. Which other thread is there then, nobody knows. `docs/windows.md` has both answers.
- `fails_inside`: several files hear in no fixed order that a thread begins, so those lines are sorted by the file's letter. If one fails then, only the program's end is told.

**For the next recordings**
- A library that really nobody has loaded: asked first, before any path.
- With little room for the words of an error: only whether something is there, and not what.
- `GetModuleHandleW` with the name of the program's own `.exe` file, `FreeLibrary` with an address where no library begins, and `LoadLibraryExW` with a mixture of the flags that say where to look.

Our own libraries can't run all of them yet. `crates/carrick-nt/tests/windows/` has those that they do.

`cargo test --no-fail-fast -p carrick-conformance-nt --test programs` verifies that every committed receipt matches the program in `programs/` and its source, and `cargo test --no-fail-fast -p carrick-nt --test windows` checks Carrick's kernel against the recordings. If a test fails after a new recording, Windows is right and our kernel must be updated to match.

### 4.3 Live Capture Run
Execute against the Windows oracle VM:
```bash
cargo run -p carrick-conformance-nt --bin carrick-oracle-capture -- \
  --host administrator@<oracle-vm-host-or-ip> \
  --binary programs/hello_console.exe \
  --source crates/carrick-conformance-nt/fixtures/hello_console/src/main.rs \
  --output tests/oracle/receipts/hello_console.json \
  --timeout 30
```

The harness will:
1. Compute the local SHA-256 hash of `hello_console.exe`.
2. Stage the executable and `scripts/oracle_runner.ps1` to `C:\carrick-oracle\` on the Windows host via SCP.
3. Invoke `oracle_runner.ps1` over SSH:
   - Staging is isolated under `C:\carrick-oracle\runs\<run-id>` and granted `BUILTIN\Users` (`*S-1-5-32-545:(OI)(CI)RX`) permissions via `icacls`, ensuring the container's `ContainerUser` account can read and execute the binary through the bind mount.
   - Executes `docker run --name carrick-oracle-<id> --rm -v "C:\carrick-oracle\runs\<id>:C:\app:ro" <pinned-image> C:\app\hello_console.exe`.
   - Distinguishes infrastructure failures (exit 125, HCS create/exec errors) from guest program exits: emits an `infra_error` field on container runtime failures and prevents bogus receipt recording.
   - Captures stdout raw/base64, stderr raw/base64, and exit code.
   - Guarantees zero persistent state by removing containers and the temporary run directory in a PowerShell `finally` block.
4. Verify the remote binary SHA-256 matches the local binary.
5. Save the formatted JSON receipt to `tests/oracle/receipts/hello_console.json`.

---

## 5. Fallback: Manual SSH & PowerShell Execution

If running without the Rust CLI harness, the director can run the underlying steps manually:

```bash
# 1. Create remote directory
ssh administrator@<oracle-vm> "powershell -Command New-Item -ItemType Directory -Path C:\carrick-oracle -Force"

# 2. Copy binary and runner script
scp programs/hello_console.exe scripts/oracle_runner.ps1 administrator@<oracle-vm>:C:\carrick-oracle\

# 3. Run capture script over SSH
ssh administrator@<oracle-vm> "powershell -NoProfile -ExecutionPolicy Bypass -File C:\carrick-oracle\oracle_runner.ps1 -ExePath C:\carrick-oracle\hello_console.exe -TimeoutSeconds 30" > tests/oracle/receipts/hello_console.json

# 4. Clean up remote directory
ssh administrator@<oracle-vm> "powershell -Command Remove-Item -Path C:\carrick-oracle\runs -Recurse -Force -ErrorAction SilentlyContinue"
```

---

## 6. Verification & Commit

Once `tests/oracle/receipts/hello_console.json` is generated:

```bash
# Verify receipt matches schema and comparator passes
cargo test --no-fail-fast -p carrick-conformance-nt

# Commit receipt (NT-003)
git add tests/oracle/receipts/hello_console.json
git commit -m "test(oracle): commit baseline observation for hello_console"
```
