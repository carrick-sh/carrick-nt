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

## Windows has answered, and we differ for now
None of these is meant to stay. Each is recorded, and no test compares our libraries with these recordings yet.

**Handling an exception** (`handler_rules.exe`). No program sees this so far, because our `ntdll` doesn't ask a program's handlers.

| Question | Windows | We |
|---|---|---|
| A handler of the list says "go on" after a final exception | The program goes on, and nobody hears of a second exception | Everybody hears of a second one |
| A frame answers 2 | The next frame hears that the exception is nested (flags `0x90`), the filter isn't asked, and the program ends with its own code | Another exception, `0xc0000026` |
| A frame answers 3 | The same frame is asked again, and then the filter | Another exception, `0xc0000026` |
| The first of the list moves the registers and asks the next one | The way up begins at the new place | It begins at the old one |
| The stack pointer is odd by 4 | No frame is asked | That changes nothing |
| The program ends after an answer 2, or on a stack that isn't its own | The continue handlers are asked before that | They aren't |
| `mxcsr` has two places | The one among the general registers counts | The one beside the vector registers counts |
| Only the control registers are said to count | The others stay as they were | All of `CONTEXT` counts |
| A handler sets the flags "nested task" and "alignment check" | They stay off | They are set |
| A handler sets the debug registers | It finds them again at the next exception | They are always 0 |

**Program files** (`image_rules.exe`)

| File | Windows | We |
|---|---|---|
| A list of names, or the import directory, fills its page, or goes on in the next section | It runs | It's refused |
| The relocations end in zeros that only memory has | It runs | It's refused |
| The import directory says that its size is 0 | It runs, and has all its functions | It starts without them, and fails at its first call |
| A section says that it has no size, and has bytes in the file | It runs | It's refused |
| A relocation in the heads, or an empty block behind the relocations | A library is refused with error 998. A program starts, and isn't moved | It's loaded, and if it has to move, the place in the heads is moved too |
| The import directory fills the image's last page | The program ends with `0xc0000005` | It's refused before it starts |
| A list of names fills the image's last page | Not always the same, see below | It's refused before it starts |

The last one isn't recorded. Windows starts such a program, and its loader reads behind the image. Seen from outside, it matters which thread of the new program does that. If it's the first one, the program ends with `0xc0000005` at once. If it's another one, the first one waits for more than a minute without computing.

## Limits of our own
- Each library and each function that a program file names counts towards a limit of 4,096 imports.
