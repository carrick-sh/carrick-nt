# Where we differ from Windows

A program sees something else here than on real Windows, and it's meant to be so. Each line has its reason. Whatever isn't on this page and still differs is a mistake.

## Exceptions
- **A list of vectored handlers has room for 32.** The same holds for continue handlers. Microsoft's pages name no limit. Our library has no memory of its own yet that could grow.
- **The search for a handler ends after about four million steps.** A step is a handler, a frame, or one unwind code. A full stack of 8 MiB with the smallest frames needs a quarter of that. Otherwise a program with damaged unwind data, or with a handler that puts in a new one each time, would never end. The program then ends with the exception's own code.

## Not asked yet
We chose these, and real Windows may do something else. `handler_rules.exe` and `unwinding.exe` ask about them.
- If there is no way up from a frame, the filter for what nobody handles isn't asked. The program ends with the exception's own code.
- A handler that is put in front of the list while the list is asked isn't asked for this exception. One that is put at the end is.
- A jump to where `r8` to `r15` say doesn't end a function for us. Neither does `ff 25`, a jump to where a word further on in the code says. With the prefix `48` it does, and so does `48 ff 20`.

## Program files, not asked yet
`image_rules.exe` asks Windows about these.
- A place that the table of relocations names twice is moved twice.
- A place in the program's heads may be moved, too.
- A list that fills its section's last page and has no zero there is refused. It doesn't go on in the next section.
- The table of relocations must lie in the file with all its bytes. It can't end in zeros that only memory has.
- The size that the import directory says doesn't matter, unless it's 0. Then the program has no imports for us. Otherwise an empty entry ends the table.
- A program with a section that says it has no size, and has bytes in the file, can't start.
- Each library and each function counts towards a limit of 4,096 imports. The limit is our own.
