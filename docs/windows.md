# Where we differ from Windows

A program sees something else here than on real Windows, and it's meant to be so. Each line has its reason. Whatever isn't on this page and still differs is a mistake.

## Exceptions
- **A list of vectored handlers has room for 32.** The same holds for continue handlers. Microsoft's pages name no limit. Our library has no memory of its own yet that could grow.
- **The search for a handler ends after about four million steps.** A step is a handler, a frame, or one unwind code. A full stack of 8 MiB with the smallest frames needs a quarter of that. Otherwise a program with damaged unwind data, or with a handler that puts in a new one each time, would never end. The program then ends with the exception's own code. A program file can ask for a larger stack. If that is full of small frames, the search can end early with nothing damaged.
- **An epilogue has sixteen pops at most.** There are no more registers. Whatever pops more is a part of the function's body for us, and its handler is asked.
- **The upper halves of the vector registers lie in a place of our own.** `CONTEXT` has no room for them. Our kernel writes them beside it and takes them back from there. Real Windows has a form of its own for them, which programs can ask for. We don't have that yet.
- **A stack that is used up is an ordinary bad address.** Windows has a code for it, `0xc00000fd`, and leaves the handlers some room. Our stacks don't grow yet.
- **The second pass has the same limit on its steps.** Some frames have already heard then that the program leaves them, so there is no way back, and the program ends.
- **A program can't leave all of its frames to end a thread.** Windows has `EXCEPTION_EXIT_UNWIND` for that. We have one thread, and it ends with the process.
- **`RtlVirtualUnwind` doesn't say where on the stack each register was.** Whoever gives it a last argument finds nothing new there. Nobody has asked for it yet.
- **A division through `fs`, `gs` or an address of 32 bits is always one by 0.** Windows says if the result was too large instead. The CPU says the same for both, and our library doesn't work out such an address.
- **`int 0x29` looks like a bad address.** A program says with it that it's broken, and Windows ends it at once. The core under us doesn't tell us which interrupt it was.

## Not asked yet
We chose these, and real Windows may do something else. `handler_rules.exe` and `unwinding.exe` ask about them.
- When a program goes on after an exception that is final, everybody hears of another one: first the list of handlers, and then the frames. Windows was only asked about the frames. All of these searches together have the one limit on steps above.
- If a frame's handler gives an answer that no page describes, that is another exception, `EXCEPTION_INVALID_DISPOSITION`, and it's final too. The same goes for 2 and 3, which Microsoft's header has for a dispatcher's own frames.
- The handlers that hear that the program goes on also hear it if a handler from the first list has said so.
- An exception that a handler from a list raises, or the filter, is a new one. No frame hears that it's nested.
- If one exception comes instead of another, its record leads to the first one of them.
- While a program leaves its frames, such an answer ends it. So does a frame to land in that isn't there.
- If a handler from the list changes the registers and asks the next one, the way up still begins at the old ones.
- If a frame lies outside of the stack, the program ends with the exception's own code. A stack pointer that isn't a multiple of 8 changes nothing.
- A handler can't change where the program lands, nor with which registers. The program has to say so when it takes the exception.
- If there is no way up from a frame, the filter for what nobody handles isn't asked. The program ends with the exception's own code.
- A handler that is put in front of the list while the list is asked isn't asked for this exception. One that is put at the end is.
- A jump to where `r8` to `r15` say doesn't end a function for us. Neither does `ff 25`, a jump to where a word further on in the code says. With the prefix `48` it does, and so does `48 ff 20`.
- `CONTEXT` has two places for `mxcsr`. When a program goes on, the one beside the vector registers counts.
- A handler can't change the segments or the debug registers. The debug registers always look as if they were 0.
- Whatever `ContextFlags` says, all of `CONTEXT` counts when the program goes on.
- If a handler fails too, and so on until the stack is used up, the program ends with the code of the last exception.
- A handler begins with the program's own settings for x87 and SSE. If an x87 error is still pending, it's pending for the handler too.
- `CONTEXT` has the data segments as the CPU has them here. They are 0 unless the program has loaded one.
- A program may go on at an address that no address can have. It then hears of a bad address. Bits in `MXCSR` that the CPU doesn't know are left out.

## Program files, not asked yet
`image_rules.exe` asks Windows about these.
- A place that the table of relocations names twice is moved twice.
- A place in the program's heads may be moved, too.
- A list that fills its section's last page and has no zero there is refused. It doesn't go on in the next section.
- The table of relocations must lie in the file with all its bytes. It can't end in zeros that only memory has.
- The size that the import directory says doesn't matter, unless it's 0. Then the program has no imports for us. Otherwise an empty entry ends the table.
- A program with a section that says it has no size, and has bytes in the file, can't start.
- Each library and each function counts towards a limit of 4,096 imports. The limit is our own.
