# Where we differ from Windows

A program sees something else here than on real Windows, and it's meant to be so. Each line has its reason. Whatever isn't on this page and still differs is a mistake.

## Exceptions
- **A list of vectored handlers has room for 32.** The same holds for continue handlers. Microsoft's pages name no limit. Our library has no memory of its own yet that could grow.
- **The search for a handler ends after about four million steps.** A step is a handler, a frame, or one unwind code. A full stack of 8 MiB with the smallest frames needs a quarter of that. Otherwise a program with damaged unwind data, or with a handler that puts in a new one each time, would never end. The program then ends with the exception's own code. A program file can ask for a larger stack. If that is full of small frames, the search can end early with nothing damaged.
- **An epilogue has sixteen pops at most.** There are no more registers. Whatever pops more is a part of the function's body for us, and its handler is asked.
- **The upper halves of the vector registers lie in a place of our own.** `CONTEXT` has no room for them. Our kernel writes them beside it and takes them back from there. Real Windows has a form of its own for them, which programs can ask for. We don't have that yet.
- **A stack that is used up is an ordinary bad address.** Windows has a code for it, `0xc00000fd`, and leaves the handlers some room. Our stacks don't grow yet.
- **A few codes are less exact than on Windows.** The kernel doesn't know whether a division was by 0 or its result was too large, nor which floating-point error it was, nor that the instruction was `hlt`. A floating-point error comes without arguments, and Windows gives one for x87 and two for SSE. Our `ntdll` will find out, once it asks the program's handlers.
- **`int 0x29` looks like a bad address.** A program says with it that it's broken, and Windows ends it at once. The core under us doesn't tell us which interrupt it was.

## Not asked yet
We chose these, and real Windows may do something else.
- While a program leaves its frames, an answer that no page describes ends it. So does a frame to land in that isn't there.
- A handler can't change where the program lands, nor with which registers. The program has to say so when it takes the exception.
- If a handler fails too, and so on until the stack is used up, the program ends with the code of the last exception.
- A handler begins with the program's own settings for x87 and SSE. If an x87 error is still pending, it's pending for the handler too.
- `CONTEXT` has the data segments as the CPU has them here. They are 0 unless the program has loaded one.
- A program may go on at an address that no address can have. It then hears of a bad address. Bits in `MXCSR` that the CPU doesn't know are left out.

## Asked, and not done yet
Real Windows has answered these (`handler_rules.exe`), and it does something else than our code. No program sees that yet, because our `ntdll` doesn't ask a program's handlers. Our code changes together with that.
- After a final exception, a handler of the list may say "go on", and the program does. Ours makes another exception of that.
- A frame may answer 2, and all frames above hear that the exception is nested. It may answer 3, and the same frame is asked again. Ours makes another exception of both.
- If a handler of the list changes the registers and asks the next one, the way up begins at the new ones. Ours begins at the old ones.
- With a stack pointer that isn't a multiple of 8, no frame is asked. Ours asks them.
- If there is no way up from a frame, the continue handlers still hear of the exception. Ours ends the program at once.
- `ContextFlags` says which registers count when the program goes on, and of the two places for `mxcsr` the first one does. A handler can't set the flags "nested task" and "alignment check". For ours all of `CONTEXT` counts, and the second place, and both flags can be set.
- A handler can change the debug registers, and sees them at the next exception. Ours always look as if they were 0.

## Program files
- **Each library and each function counts towards a limit of 4,096 imports.** The limit is our own.
- **A program whose list of names fills the image's last page, without a 0 behind it, is refused before it starts.** Windows starts it, and then its loader reads behind the image. Seen from outside, it matters which thread of the new program does that: if it's the first one, the program ends with `0xc0000005` at once, and if it's another one, the first one waits for more than a minute without computing. So this case isn't recorded.

Windows takes these (`image_rules.exe`), and our loader refuses them for now:
- A list that fills its section's last page and goes on in the next section.
- A table of relocations that ends in zeros that only memory has.
- An import directory that says its size is 0, and has entries. For us such a program has no imports.
- A section that says it has no size, and has bytes in the file.

And one that is the other way round: a place in the program's heads that the table of relocations names. Windows refuses a file that has to move then, and ours moves the place.
