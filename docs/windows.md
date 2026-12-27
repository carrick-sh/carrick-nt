# Where we differ from Windows

A program sees something else here than on real Windows, and it's meant to be so. Each line has its reason. Whatever isn't on this page and still differs is a mistake.

## Exceptions
- **A list of vectored handlers has room for 32.** The same holds for continue handlers. Microsoft's pages name no limit. Our library has no memory of its own yet that could grow.
- **The search for a handler ends after about four million steps.** A step is a handler, a frame, or one unwind code. A full stack of 8 MiB with the smallest frames needs a quarter of that. Otherwise a program with damaged unwind data, or with a handler that puts in a new one each time, would never end. The program then ends with the exception's own code.
- **The upper halves of the vector registers lie in a place of our own.** `CONTEXT` has no room for them. Our kernel writes them beside it and takes them back from there. Real Windows has a form of its own for them, which programs can ask for. We don't have that yet.
- **A stack that is used up is an ordinary bad address.** Windows has a code for it, `0xc00000fd`, and leaves the handlers some room. Our stacks don't grow yet.
- **A few codes are less exact than on Windows.** The kernel doesn't know whether a division was by 0 or its result was too large, nor which floating-point error it was, nor that the instruction was `hlt`. Our `ntdll` will find out, once it asks the program's handlers.
- **`int 0x29` looks like a bad address.** A program says with it that it's broken, and Windows ends it at once. The core under us doesn't tell us which interrupt it was.

## Not asked yet
We chose these, and real Windows may do something else.
- If there is no way up from a frame, the filter for what nobody handles isn't asked. The program ends with the exception's own code.
- A handler that is put in front of the list while the list is asked isn't asked for this exception. One that is put at the end is.
- A jump to where `r8` to `r15` say doesn't end a function for us. Neither does `ff 25`, a jump to where a word further on in the code says. With the prefix `48` it does, and so does `48 ff 20`.
- `CONTEXT` has two places for `mxcsr`. When a program goes on, the one beside the vector registers counts.
- A handler can't change the segments or the debug registers. The debug registers always look as if they were 0.
- Whatever `ContextFlags` says, all of `CONTEXT` counts when the program goes on.

## Program files, not asked yet
- A place that the table of relocations names twice is moved twice.
- A place in the program's heads may be moved, too.
- A list that fills its section's last page and has no zero there is refused. It doesn't go on in the next section.
- The table of relocations must lie in the file with all its bytes. It can't end in zeros that only memory has.
- The size that the import directory says doesn't matter. An empty entry ends the table.
- Each library and each function counts towards a limit of 4,096 imports. The limit is our own.
