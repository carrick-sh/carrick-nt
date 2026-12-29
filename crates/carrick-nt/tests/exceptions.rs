//! What a program finds when one of its instructions fails, and how it goes on from there, with a few instructions of our own and no file.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How, LaunchSpec, Machine, Output};
use carrick_arch::PAGE;
use carrick_conformance_nt::{
    programs::{EXCEPTIONS, HELLO_CONSOLE, Kept, root},
    receipt::OracleReceipt,
};
use carrick_nt::{Parameters, Program};
use carrick_nt_abi::{
    NtStatus,
    exception::{ExceptionRecord, Float, MachineFrame, Registers, Told, UpperHalves},
};
use carrick_pe_loader::{ImportSymbol, PeHeaders, RawImport, parse_import_directory};
use carrick_wire::{Cursor, bytes_of};
use common::*;
use ours::*;
use std::{fmt::Write, mem::offset_of};

// Its argument is the address of its data. It gives every register a value that no other has, and each arithmetic flag one too. Whatever
// comes behind it finds them.
code!(
    fills,
    "ldmxcsr [rcx + 512]",
    "fldcw [rcx + 516]",
    "fld1",
    "vmovdqu ymm0, [rcx]",
    "vmovdqu ymm1, [rcx + 32]",
    "vmovdqu ymm2, [rcx + 64]",
    "vmovdqu ymm3, [rcx + 96]",
    "vmovdqu ymm4, [rcx + 128]",
    "vmovdqu ymm5, [rcx + 160]",
    "vmovdqu ymm6, [rcx + 192]",
    "vmovdqu ymm7, [rcx + 224]",
    "vmovdqu ymm8, [rcx + 256]",
    "vmovdqu ymm9, [rcx + 288]",
    "vmovdqu ymm10, [rcx + 320]",
    "vmovdqu ymm11, [rcx + 352]",
    "vmovdqu ymm12, [rcx + 384]",
    "vmovdqu ymm13, [rcx + 416]",
    "vmovdqu ymm14, [rcx + 448]",
    "vmovdqu ymm15, [rcx + 480]",
    "movabs rax, 0x7a00000000000000",
    "movabs rcx, 0x7a00000000000001",
    "movabs rdx, 0x7a00000000000002",
    "movabs rbx, 0x7a00000000000003",
    "movabs rbp, 0x7a00000000000005",
    "movabs rsi, 0x7a00000000000006",
    "movabs rdi, 0x7a00000000000007",
    "movabs r8, 0x7a00000000000008",
    "movabs r9, 0x7a00000000000009",
    "movabs r10, 0x7a0000000000000a",
    "movabs r11, 0x7a0000000000000b",
    "movabs r12, 0x7a0000000000000c",
    "movabs r13, 0x7a0000000000000d",
    "movabs r14, 0x7a0000000000000e",
    "movabs r15, 0x7a0000000000000f",
    "cmp eax, eax",
);
const NUMBERED: u64 = 0x7a00_0000_0000_0000;
/// Rounds down, and all exceptions masked. A new program has 0x1f80.
const MXCSR: u32 = 0x3f80;
/// Rounds up, with 53 bits, and all exceptions masked. A new program has 0x027f.
const CONTROL_WORD: u16 = 0x0a7f;
/// What the vector register of this number has.
fn vector(number: usize) -> [u64; 4] {
    [0, 1, 2, 3].map(|word| 0x7600_0000_0000_0000 + (number * 4 + word) as u64)
}
fn data() -> Vec<u8> {
    let mut data: Vec<u8> = (0..16)
        .flat_map(|number| bytes_of(&vector(number)).to_vec())
        .collect();
    data.extend(bytes_of(&MXCSR));
    data.extend(bytes_of(&CONTROL_WORD));
    data
}

// It writes what it has found to its error output, and ends with the exception's code. The first store faults if the stack isn't straight.
code!(
    says_what_it_heard,
    "mov rbx, rcx",
    "sub rsp, 0x60",
    "movaps [rsp + 0x50], xmm0",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], rbx",
    "mov qword ptr [rsp + 0x38], 1688",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 12",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "mov r10d, [rbx]",
    "mov eax, 5",
    "syscall",
    "ud2",
);
// The assembler texts here have these places as numbers.
const _: () = {
    assert!(size_of::<Told>() == 1688);
    assert!(offset_of!(Told, record) == 0);
    assert!(offset_of!(Told, upper) == 160 && offset_of!(Told, context) == 416);
};
fn hears(code: &[u8], hears: &[u8], entry: u64) -> LaunchSpec {
    program_that_hears(code, hears, entry, THREAD, &data(), 1)
}
/// It runs these instructions, and says what it has heard then.
fn told(machine: &Machine, code: &[u8]) -> (Told, End) {
    let output = run(machine, hears(code, says_what_it_heard(), DATA));
    let bytes = output.stderr.bytes;
    let told = Cursor::new(&bytes).take();
    let told = told.unwrap_or_else(|| panic!("nobody has told it: {:?}", output.end));
    assert_eq!(bytes.len(), size_of::<Told>());
    (told, output.end)
}

code!(reads_0, "xor eax, eax", "cmp eax, eax", "mov al, [rax]");
code!(
    writes_8,
    "xor eax, eax",
    "cmp eax, eax",
    "mov [rax + 8], al"
);
// The page with the program's code is one that it can't write to.
code!(
    writes_code,
    "mov eax, 0x10005",
    "cmp eax, eax",
    "mov [rax], al"
);
code!(runs_data, "mov eax, 0x10000000", "jmp rax");
code!(
    reads_high,
    "movabs rax, 0xffff800000000010",
    "mov al, [rax]"
);
code!(reads_nowhere, "movabs rax, 0x800000000000", "mov al, [rax]");
code!(
    reads_oddly,
    "mov eax, 0x10000001",
    "movaps xmm0, xmmword ptr [rax]"
);
code!(breaks, "int3");
code!(breaks_in_two, ".byte 0xcd, 3");
code!(interrupts, "int 0x80");
code!(isnt_code, "ud2");
code!(divides, "xor ecx, ecx", "cmp eax, eax", "div ecx");
code!(steps, "pushfq", "or qword ptr [rsp], 0x100", "popfq", "nop");

/// Each case is one that `exceptions.exe` has asked real Windows about, and what the program finds here is printed as it prints it.
#[test]
fn a_program_hears_what_has_happened() {
    let receipt = root().join("tests/oracle/receipts/exceptions.json");
    let receipt = OracleReceipt::from_file(receipt).expect("what Windows did");
    let recorded = receipt.execution.stdout_raw.replace("\r\n", "\n");
    alone(move || {
        let machine = machine(1);
        let code = CODE + fills().len() as u64;
        // The number is the length of the last instruction, which fails.
        for (name, its, last) in [
            ("read 0", reads_0(), 2),
            ("write 8", writes_8(), 3),
            ("write a read-only page", writes_code(), 2),
            ("run a page without code", runs_data(), 0),
            ("read the kernel's half", reads_high(), 2),
            ("read a place that no address has", reads_nowhere(), 2),
            ("aligned read at an odd place", reads_oddly(), 3),
            ("int3", breaks(), 1),
            ("int 3 in two bytes", breaks_in_two(), 2),
            ("int 0x80", interrupts(), 2),
            ("ud2", isnt_code(), 2),
            ("divide by 0", divides(), 2),
            ("one step", steps(), 1),
        ] {
            let (told, end) = told(&machine, &[fills(), its].concat());
            let at = code + its.len() as u64 - last;
            let place = |it: u64| {
                if it >= DATA {
                    return format!("page+{:#x}", it - DATA);
                }
                format!("at+{}", it.wrapping_sub(at).cast_signed())
            };
            let Told {
                record,
                context,
                interrupted,
                ..
            } = told;
            let its = context.registers;
            let mut says = format!("{name}: {:#x} flags {:#x} ", record.code, record.flags);
            let mut say = |what: std::fmt::Arguments<'_>| says.write_fmt(what).expect("a text");
            say(format_args!("eflags {:#x}\n", its.eflags));
            let [address, rip] = [record.address, its.rip].map(place);
            say(format_args!("  address {address} rip {rip}\n"));
            let arguments = &record.arguments[..record.count as usize];
            match arguments.len() {
                0 => say(format_args!("  no arguments")),
                1 => say(format_args!("  1 argument:")),
                more => say(format_args!("  {more} arguments:")),
            }
            for argument in arguments {
                match *argument {
                    it if it & !0xfff == DATA || it & !0xfff == CODE => {
                        say(format_args!(" page+{:#x}", it & 0xfff))
                    }
                    it => say(format_args!(" {it:#x}")),
                }
            }
            say(format_args!("\n"));
            let is_there = recorded.contains(&says);
            assert!(is_there, "Windows didn't say {says}, but {recorded}");
            let nothing = [0; 15];
            assert_eq!(
                record.arguments[arguments.len()..],
                nothing[arguments.len()..]
            );
            let ExceptionRecord { before, unused, .. } = record;
            assert_eq!((before, unused), (0, 0), "{name}");
            let want = MachineFrame {
                rip: its.rip,
                cs: its.cs.into(),
                eflags: its.eflags.into(),
                rsp: FIRST_SP,
                ss: its.ss.into(),
            };
            assert_eq!(interrupted, want, "{name}: the machine frame");
            let want = End {
                how: How::Faulted,
                code: record.code,
            };
            assert_eq!(end, want, "{name}");
        }
        nothing_is_left(machine);
    })
}

code!(
    says_its_segments,
    "xor eax, eax",
    "mov ax, cs",
    "xor edx, edx",
    "mov dx, ss",
    "shl eax, 16",
    "or edx, eax",
    "mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
#[test]
fn it_finds_what_was_in_its_registers() {
    alone(|| {
        let machine = machine(1);
        let (Told { context, upper, .. }, _) = told(&machine, &[fills(), isnt_code()].concat());
        let its = context.registers;
        let numbered = [
            its.rax, its.rcx, its.rdx, its.rbx, its.rsp, its.rbp, its.rsi, its.rdi, its.r8, its.r9,
            its.r10, its.r11, its.r12, its.r13, its.r14, its.r15,
        ];
        for (number, is) in (0..).zip(numbered) {
            let want = if number == 4 {
                FIRST_SP
            } else {
                NUMBERED + number
            };
            assert_eq!(is, want, "general register {number}: {is:#x}");
        }
        assert_eq!(its.parts, Registers::ALL_PARTS);
        assert_eq!((its.home, its.debug), ([0; 6], [0; 6]));
        let Float {
            fcw,
            ftw,
            fsw,
            mxcsr,
            st: [first, ..],
            xmm,
            ..
        } = context.float;
        assert_eq!((its.mxcsr, mxcsr), (MXCSR, MXCSR), "MXCSR");
        assert_eq!(fcw, CONTROL_WORD);
        // The one register that is in use is the last of eight, and it has a 1.
        assert_eq!((ftw, fsw >> 11 & 7), (1 << 7, 7));
        assert_eq!((first.mantissa, first.exponent_sign), (1 << 63, 0x3fff));
        for (number, (low, high)) in xmm.into_iter().zip(upper.0).enumerate() {
            assert_eq!(
                [low, high].concat(),
                vector(number),
                "vector register {number}"
            );
        }
        assert_eq!(bytes_of(&context.rest), [0; 560]);

        let output = run(&machine, program(says_its_segments(), DATA, THREAD, &[]));
        let segments = u32::from(its.cs) << 16 | u32::from(its.ss);
        assert_eq!(output.end.code, segments, "its code and stack segment");

        // Nobody has touched a vector register in this one.
        let (Told { context, upper, .. }, _) = told(&machine, isnt_code());
        let float = context.float;
        assert_eq!((float.fcw, float.fsw, float.ftw), (0x027f, 0, 0));
        assert_eq!((float.mxcsr, context.registers.mxcsr), (0x1f80, 0x1f80));
        assert_eq!(
            (float.xmm, upper),
            ([[0; 2]; 16], UpperHalves([[0; 2]; 16]))
        );
        nothing_is_left(machine);
    })
}

// It changes one of each kind, forgets everything that it has itself, and lets the program go on behind the instruction that failed.
code!(
    chooses,
    "add qword ptr [rcx + 664], 2",
    "sub qword ptr [rcx + 568], 64",
    // The carry flag, and two that a handler can't change.
    "or dword ptr [rcx + 484], 0x44001",
    "not qword ptr [rcx + 632]",
    "xor word ptr [rcx + 672], 0x0c00",
    // The first of the two places for `mxcsr` counts, and the second one doesn't.
    "xor dword ptr [rcx + 468], 0x6000",
    "xor dword ptr [rcx + 696], 0x2000",
    "not qword ptr [rcx + 880]",
    "not qword ptr [rcx + 240]",
    "lea r10, [rcx + 416]",
    "lea rdx, [rcx + 160]",
    "vzeroall",
    "fninit",
    "xor ebx, ebx",
    "xor ebp, ebp",
    "xor esi, esi",
    "xor edi, edi",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "xor r12d, r12d",
    "xor r13d, r13d",
    "xor r14d, r14d",
    "xor r15d, r15d",
    "mov eax, 4",
    "syscall",
    "ud2",
);
const _: () = {
    const REGISTERS: usize = 416;
    const FLOAT: usize = REGISTERS + size_of::<Registers>();
    assert!(REGISTERS + offset_of!(Registers, rip) == 664);
    assert!(REGISTERS + offset_of!(Registers, rsp) == 568);
    assert!(REGISTERS + offset_of!(Registers, eflags) == 484);
    assert!(REGISTERS + offset_of!(Registers, r12) == 632);
    assert!(REGISTERS + offset_of!(Registers, mxcsr) == 468);
    assert!(FLOAT + offset_of!(Float, fcw) == 672 && FLOAT + offset_of!(Float, mxcsr) == 696);
    assert!(FLOAT + offset_of!(Float, xmm) + 3 * 16 == 880);
};
// It fails, and then writes all of its registers to its error output and ends with 77.
code!(
    says_its_registers,
    "ud2",
    "pushfq",
    "push r15",
    "push r14",
    "push r13",
    "push r12",
    "push r11",
    "push r10",
    "push r9",
    "push r8",
    "push rdi",
    "push rsi",
    "push rbp",
    "push rsp",
    "push rbx",
    "push rdx",
    "push rcx",
    "push rax",
    "sub rsp, 0x210",
    "vmovdqu [rsp], ymm0",
    "vmovdqu [rsp + 32], ymm1",
    "vmovdqu [rsp + 64], ymm2",
    "vmovdqu [rsp + 96], ymm3",
    "vmovdqu [rsp + 128], ymm4",
    "vmovdqu [rsp + 160], ymm5",
    "vmovdqu [rsp + 192], ymm6",
    "vmovdqu [rsp + 224], ymm7",
    "vmovdqu [rsp + 256], ymm8",
    "vmovdqu [rsp + 288], ymm9",
    "vmovdqu [rsp + 320], ymm10",
    "vmovdqu [rsp + 352], ymm11",
    "vmovdqu [rsp + 384], ymm12",
    "vmovdqu [rsp + 416], ymm13",
    "vmovdqu [rsp + 448], ymm14",
    "vmovdqu [rsp + 480], ymm15",
    "mov qword ptr [rsp + 512], 0",
    "mov qword ptr [rsp + 520], 0",
    "stmxcsr [rsp + 512]",
    "fnstcw [rsp + 520]",
    "mov rbx, rsp",
    "sub rsp, 0x68",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], rbx",
    "mov qword ptr [rsp + 0x38], 664",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 12",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2",
);
#[test]
fn it_goes_on_with_what_a_handler_chose() {
    alone(|| {
        let machine = machine(1);
        let code = [fills(), says_its_registers()].concat();
        let Output { end, stderr, .. } = run(&machine, hears(&code, chooses(), DATA));
        assert_eq!(end, DONE);
        let mut from = Cursor::new(&stderr.bytes);
        let vectors: [[u64; 4]; 16] = from.take().expect("the vector registers");
        let [mxcsr, control]: [u64; 2] = from.take().expect("how it computes");
        let general: [u64; 16] = from.take().expect("the general registers");
        let flags: u64 = from.take().expect("the flags");
        for (number, is) in vectors.into_iter().enumerate() {
            let [mut low, more, mut high, last] = vector(number);
            if number == 3 {
                low = !low
            }
            if number == 5 {
                high = !high
            }
            assert_eq!(is[..2], [low, more], "the lower half of {number}");
            assert_eq!(is[2..], [high, last], "the upper half of {number}");
        }
        assert_eq!(mxcsr, u64::from(MXCSR ^ 0x6000), "the other mxcsr");
        assert_eq!(control, u64::from(CONTROL_WORD ^ 0x0c00));
        for (number, is) in (0..).zip(general) {
            let want = match number {
                // The flags and eleven registers were pushed before it.
                4 => FIRST_SP - 64 - 12 * 8,
                12 => !(NUMBERED + number),
                _ => NUMBERED + number,
            };
            assert_eq!(is, want, "general register {number}: {is:#x}");
        }
        assert_eq!(flags, 0x247, "flags that a handler can't change");
        nothing_is_left(machine);
    })
}

code!(has_another_stack, "mov rsp, [rcx]", "ud2");
code!(breaks_without_a_stack, "mov rsp, [rcx]", "int 0x29", "ud2");
#[test]
fn without_a_stack_it_ends_with_the_last_code() {
    alone(|| {
        let machine = machine(1);
        let end = End {
            how: How::Faulted,
            code: NtStatus::STATUS_ILLEGAL_INSTRUCTION.as_u32(),
        };
        const NEEDS: u64 = size_of::<Told>() as u64;
        for (what, sp) in [
            ("nothing is there", 0x5000_0000),
            ("address 0", 0),
            ("its lowest place is below 0", NEEDS - 1),
            ("below the lowest page of a program", NEEDS + 8),
            ("the kernel's half", 1 << 63),
            ("no address", 1 << 47),
            ("the highest number", u64::MAX),
            ("half of it is below the stack", STACK + NEEDS / 2),
            ("nobody may write there", CODE + PAGE as u64),
        ] {
            let (code, hears) = (has_another_stack(), says_what_it_heard());
            let what_it_is = program_that_hears(code, hears, DATA, THREAD, bytes_of(&sp), 1);
            let says = run(&machine, what_it_is);
            assert_eq!(says.end, end, "another code: {what}");
            assert_eq!(says.stderr.bytes, b"", "{what}");
        }
        // Only our `ntdll` knows that `int 0x29` is more than a bad address, and it can't begin here.
        let nowhere = bytes_of(&0x5000_0000u64);
        let hears_of_it = says_what_it_heard();
        let what = program_that_hears(
            breaks_without_a_stack(),
            hears_of_it,
            DATA,
            THREAD,
            nowhere,
            1,
        );
        let bad = End {
            how: How::Faulted,
            code: NtStatus::STATUS_ACCESS_VIOLATION.as_u32(),
        };
        assert_eq!(run(&machine, what).end, bad, "`int 0x29` without a stack");
        // The program fails once. Its handler fails in another way each time that it's told, until the stack is used up.
        let output = run(&machine, hears(isnt_code(), divides(), DATA));
        let last = End {
            how: How::Faulted,
            code: NtStatus::STATUS_INTEGER_DIVIDE_BY_ZERO.as_u32(),
        };
        assert_eq!(output.end, last, "a handler that fails too");
        nothing_is_left(machine);
    })
}

const GOES_ON: u64 = 4;
#[test]
fn registers_that_arent_there_are_refused() {
    alone(|| {
        let machine = machine(1);
        const NOWHERE: u64 = 0x5000_0000;
        const VIOLATION: u64 = NtStatus::STATUS_ACCESS_VIOLATION.as_u32() as u64;
        let end = DATA + (DATA_PAGES * PAGE) as u64;
        let all = [
            (NOWHERE, ROOM),
            (0, ROOM),
            (1 << 63, ROOM),
            (u64::MAX - 100, ROOM),
            // All registers but the last are there.
            (end - 664, ROOM),
            (ROOM, NOWHERE),
            (ROOM, u64::MAX),
            (ROOM, end - 248),
        ]
        .map(|(context, upper)| Asks {
            number: GOES_ON,
            first: [context, upper, 0, 0],
            ..Asks::default()
        });
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers, [VIOLATION; 8]);
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

// Its argument is the address of a `CONTEXT`, with the upper halves behind it.
code!(
    goes_on,
    "mov r10, rcx",
    "lea rdx, [rcx + 1232]",
    "mov eax, 4",
    "syscall",
    "ud2",
);
code!(
    ends_well,
    "mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2"
);
/// Whatever a program writes there, it's only the program that suffers.
#[test]
fn any_registers_are_the_programs_own_trouble() {
    alone(|| {
        let machine = machine(1);
        let code = [goes_on(), ends_well()].concat();
        // Any numbers will do, and these are the same in each run.
        let mut last = 0x9e37_79b9_7f4a_7c15_u64;
        let mut any = || {
            last ^= last << 13;
            last ^= last >> 7;
            last ^= last << 17;
            last
        };
        const WORDS: usize = (1232 + 256) / 8;
        let rip = offset_of!(Registers, rip) / 8;
        for round in 0..64 {
            let mut words: [u64; WORDS] = std::array::from_fn(|_| match round {
                0 => u64::MAX,
                1 => 0,
                _ => any(),
            });
            let output = |words: &[u64; WORDS]| {
                run(&machine, program(&code, DATA, THREAD, bytes_of(words))).end
            };
            let end = output(&words);
            assert_eq!(end.how, How::Faulted, "it went on at nowhere: {end:?}");
            // With a good place to go on, everything else may be as it is. But one of the flags stops it after each instruction, and then
            // it's told of that on a stack that isn't there.
            words[rip] = CODE + goes_on().len() as u64;
            words[8] &= !(0x100 << 32);
            assert_eq!(output(&words), DONE, "round {round}");
        }
        nothing_is_left(machine);
    })
}

// A function whose frame lies on a page that nobody may read. The thread's block says that this page belongs to its stack, so the search for
// a handler looks there.
code!(
    has_a_frame_nowhere,
    "push rbp",
    "mov rbp, rsp",
    "mov rbp, gs:[0x10]",
    "sub rbp, 0x1000",
    "mov gs:[0x10], rbp",
    "ud2",
);
/// `UNWIND_INFO` of [`has_a_frame_nowhere`]: version 1, four bytes of prologue, two codes, and `rbp` has the frame. The codes are "the frame
/// pointer is set" and "`rbp` was pushed".
const ITS_UNWIND_DATA: [u8; 8] = [1, 4, 2, 5, 4, 0x03, 1, 0x50];
/// A program that is nothing but this function. It keeps the imports of the kept program that it's made from.
fn a_program_of_one_function(kept: &Kept, code: &[u8], unwind: &[u8]) -> Vec<u8> {
    let mut file = kept.read();
    let number = |file: &[u8], at: usize| -> u32 {
        Cursor::new(&file[at..]).take().expect("it has four bytes")
    };
    let place = |its: u32| usize::try_from(its).expect("a place");
    let heads = place(number(&file, 0x3c));
    // "Optional Header": the entry point lies 16 bytes behind its beginning, and the exception table is the fourth directory of those at 112.
    let entry = number(&file, heads + 24 + 16);
    let directory = heads + 24 + 112 + 3 * 8;
    // The first section follows, and it's the one with the code: how far it is in memory, and where it lies in the file.
    let section = heads + 24 + 240;
    let [lies, len, from] = [12, 16, 20].map(|at| number(&file, section + at));
    let mut its = code.to_vec();
    its.resize(code.len().next_multiple_of(4), 0xcc);
    let data = entry + u32::try_from(its.len()).expect("it's short");
    its.extend(unwind);
    let table = data + u32::try_from(unwind.len()).expect("it's short");
    let end = entry + u32::try_from(code.len()).expect("it's short");
    its.extend([entry, end, data].iter().flat_map(bytes_of));
    assert!(entry >= lies && place(entry - lies) + its.len() <= place(len));
    let at = place(from + entry - lies);
    file[at..][..its.len()].copy_from_slice(&its);
    let its = [table, 12];
    let its: Vec<u8> = its.iter().flat_map(bytes_of).copied().collect();
    file[directory..][..8].copy_from_slice(&its);
    file
}
/// Another thread may take a page away while our `ntdll` looks for a handler. No test can make them meet, but this is the same: a page that
/// should be there isn't. The search is over then, and the program ends with what has really happened. Before, `ntdll` had an exception of its own
/// there, and another one while it looked for a handler of that, and so on.
#[test]
fn a_search_may_come_to_a_page_that_isnt_there() {
    alone(|| {
        let file =
            a_program_of_one_function(&HELLO_CONSOLE, has_a_frame_nowhere(), &ITS_UNWIND_DATA);
        let machine = machine(1);
        let what = Program::new(&file).and_then(|its| its.launch(&Parameters::default()));
        let what = what.expect("it can start");
        let end = run(&machine, what).end;
        let how = How::Faulted;
        let code = NtStatus::STATUS_ILLEGAL_INSTRUCTION.as_u32();
        assert_eq!(end, End { how, code }, "it hears of the search itself");
        nothing_is_left(machine);
    })
}

// It asks to hear of each step, and sets the flag that stops the CPU after each instruction. Then it calls `RaiseException`, so the CPU goes
// through our `ntdll` in steps too, while that looks for the frame's handler. The two addresses are put in later.
code!(
    steps_through_a_raise,
    "sub rsp, 0x28",
    "mov ecx, 1",
    "lea rdx, [rip + 9f]",
    "movabs rax, 0x7a7a7a7a00000001",
    "call [rax]",
    "pushfq",
    "or dword ptr [rsp], 0x100",
    "popfq",
    "mov ecx, 0xe0001234",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "movabs rax, 0x7a7a7a7a00000002",
    "call [rax]",
    // `rax` has what the frame's handler has put there.
    "mov edx, eax",
    "cmp qword ptr gs:[0x28], 1000",
    "ja 2f",
    "mov edx, 78",
    "2: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    ".p2align 2, 0xcc",
    "9:",
);
// Its handler in the list counts each step, in a place of the thread's block that a program may use, and goes on in steps. It takes nothing
// else.
code!(
    counts_steps,
    "mov rax, [rcx]",
    "cmp dword ptr [rax], 0x80000004",
    "jne 2f",
    "inc qword ptr gs:[0x28]",
    "mov rax, [rcx + 8]",
    "or dword ptr [rax + 0x44], 0x100",
    "mov eax, -1",
    "ret",
    "2: xor eax, eax",
    "ret",
    ".p2align 2, 0xcc",
);
// The frame's handler: the program goes on behind its call, with 77 in `rax`.
code!(
    goes_on_with_77,
    "mov qword ptr [r8 + 0x78], 77",
    "xor eax, eax",
    "ret",
);
/// A program may step through itself, and then its CPU also stops at each instruction with which our `ntdll` looks whether a word is there.
/// That isn't a word that nobody can read. The frame's handler is found all the same.
#[test]
fn a_program_that_steps_finds_its_frames_handler() {
    alone(|| {
        let file = EXCEPTIONS.read();
        let heads = PeHeaders::parse(&file).expect("good heads");
        let imports = parse_import_directory(&heads, &file).expect("good imports");
        let place_of = |name: &str| {
            let is = |one: &&RawImport| one.symbol == ImportSymbol::Named(name.to_owned());
            let its = imports.iter().find(is).expect("it calls that");
            heads.optional.image_base + u64::from(its.iat_rva.0)
        };
        let mut code = steps_through_a_raise().to_vec();
        for (number, name) in [
            (0x7a7a_7a7a_0000_0001u64, "AddVectoredExceptionHandler"),
            (0x7a7a_7a7a_0000_0002, "RaiseException"),
        ] {
            let at = code.windows(8).position(|its| its == bytes_of(&number));
            let at = at.expect("the text has this number");
            code[at..][..8].copy_from_slice(bytes_of(&place_of(name)))
        }
        code.extend(counts_steps());
        let handler = heads.optional.address_of_entry_point.0 + code.len() as u32;
        code.extend(goes_on_with_77());
        // `UNWIND_INFO`: version 1 with a handler for exceptions, four bytes of prologue, and one code, for 0x28 bytes of the stack.
        let mut unwind = vec![1 | 1 << 3, 4, 1, 0, 4, 0x42, 0, 0];
        unwind.extend(bytes_of(&handler));
        let file = a_program_of_one_function(&EXCEPTIONS, &code, &unwind);
        let machine = machine(1);
        let what = Program::new(&file).and_then(|its| its.launch(&Parameters::default()));
        let what = what.expect("it can start");
        let end = run(&machine, what).end;
        let how = How::Exited;
        assert_eq!(end, End { how, code: 77 }, "nobody asks its frame");
        nothing_is_left(machine);
    })
}

// Its instruction fails with nothing on its stack. The first handler puts how far its stack pointer is below the one of the instruction into r12
// of the registers that it is shown, and says "go on". The handler that hears of that does the same with r13. The program ends with both, 16 bits
// each.
file!(
    room_for_a_handler_file,
    [
        50 "AddVectoredExceptionHandler",
        51 "AddVectoredContinueHandler",
        52 "ExitProcess",
    ],
    "sub rsp, 0x28",
    "mov ecx, 1",
    "lea rdx, [rip + 21f]",
    "call qword ptr [rip + 50f]",
    "mov ecx, 1",
    "lea rdx, [rip + 22f]",
    "call qword ptr [rip + 51f]",
    "ud2",
    "shl r13d, 16",
    "lea ecx, [r13 + r12]",
    "call qword ptr [rip + 52f]",
    "ud2",
    // The registers are behind the record. In them, rsp is at 0x98, r12 at 0xd8, r13 at 0xe0 and rip at 0xf8.
    "21: mov rdx, [rcx + 8]",
    "mov rax, [rdx + 0x98]",
    "sub rax, rsp",
    "mov [rdx + 0xd8], rax",
    "add qword ptr [rdx + 0xf8], 2",
    "mov eax, -1",
    "ret",
    "22: mov rdx, [rcx + 8]",
    "mov rax, [rdx + 0x98]",
    "sub rax, rsp",
    "mov [rdx + 0xe0], rax",
    "xor eax, eax",
    "ret",
);
// The same on a stack that the program has made itself, which isn't the one in the thread's block. The first handler says "go on searching", so no frame
// is found. The handler that hears of that ends the program with both counts.
file!(
    room_on_another_stack_file,
    [
        50 "AddVectoredExceptionHandler",
        51 "AddVectoredContinueHandler",
        52 "ExitProcess",
        53 "VirtualAlloc",
    ],
    "sub rsp, 0x28",
    "mov ecx, 1",
    "lea rdx, [rip + 21f]",
    "call qword ptr [rip + 50f]",
    "mov ecx, 1",
    "lea rdx, [rip + 22f]",
    "call qword ptr [rip + 51f]",
    // 64 KiB: `MEM_COMMIT | MEM_RESERVE`, `PAGE_READWRITE`.
    "xor ecx, ecx",
    "mov edx, 0x10000",
    "mov r8d, 0x3000",
    "mov r9d, 4",
    "call qword ptr [rip + 53f]",
    "lea rsp, [rax + 0x10000]",
    "ud2",
    "21: mov rdx, [rcx + 8]",
    "mov rax, [rdx + 0x98]",
    "sub rax, rsp",
    "mov [rdx + 0xd8], rax",
    "xor eax, eax",
    "ret",
    "22: mov rdx, [rcx + 8]",
    "mov rcx, [rdx + 0x98]",
    "sub rcx, rsp",
    "shl ecx, 16",
    "add ecx, [rdx + 0xd8]",
    "sub rsp, 0x28",
    "call qword ptr [rip + 52f]",
    "ud2",
);
/// Handlers out of the lists run on the stack of whoever has the exception, and that may be short. A program built by Go keeps 4 KiB of each such
/// stack free for all of this: what the kernel writes, our own frames, and what its handler takes before it goes to another stack. In Go 1.27.5 that is
/// 344 bytes (`sigtramp` in `runtime/sys_windows_amd64.s`, and the frame of `sigtrampgo` in a program that it has built), and some more for a call.
#[test]
fn a_handler_needs_little_of_the_stack() {
    const GO_KEEPS: u32 = 4096;
    const ITS_HANDLER: u32 = 400;
    alone(|| {
        let machine = machine(1);
        for (which, file) in [
            ("one of them goes on", room_for_a_handler_file()),
            ("nobody takes it", room_on_another_stack_file()),
        ] {
            let what = Program::new(file).expect("it can start");
            let what = what.launch(&Parameters::default()).expect("it can start");
            let end = run(&machine, what).end;
            assert_eq!(end.how, How::Exited, "{which}");
            let (first, then) = (end.code & 0xffff, end.code >> 16);
            println!("{which}: {first} and {then} bytes");
            assert!(first > 1000 && then > 1000, "{first} and {then} bytes");
            let most = first.max(then);
            assert!(
                most <= GO_KEEPS - ITS_HANDLER,
                "{which}: the first handler is {first} bytes further down, and the next {then}"
            );
        }
        nothing_is_left(machine);
    })
}

code!(
    fails_with_a_frame,
    "sub rsp, 0x28",
    "ud2",
    ".p2align 2, 0xcc"
);
// The frame's handler keeps in its frame how far below that it begins, and asks the next one. When it hears that the program ends, it does the same
// again and ends it with both counts, 16 bits each.
code!(
    says_how_far_down_it_is,
    "mov rax, rdx",
    "sub rax, rsp",
    "test dword ptr [rcx + 4], 6",
    "jnz 2f",
    "mov [rdx + 0x20], rax",
    "mov eax, 1",
    "ret",
    "2: shl eax, 16",
    "add eax, [rdx + 0x20]",
    "mov edx, eax",
    "mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// The handler of a frame begins further down than one out of the lists, because the search for frames runs on the same stack. When the program ends,
/// it's further still. `docs/windows.md` has both numbers.
#[test]
fn a_frames_handler_needs_more_of_the_stack() {
    alone(|| {
        let file = EXCEPTIONS.read();
        let heads = PeHeaders::parse(&file).expect("good heads");
        let mut code = fails_with_a_frame().to_vec();
        let handler = heads.optional.address_of_entry_point.0 + code.len() as u32;
        code.extend(says_how_far_down_it_is());
        // As above, and its handler hears of both passes.
        let mut unwind = vec![1 | 3 << 3, 4, 1, 0, 4, 0x42, 0, 0];
        unwind.extend(bytes_of(&handler));
        let file = a_program_of_one_function(&EXCEPTIONS, &code, &unwind);
        let machine = machine(1);
        let what = Program::new(&file).and_then(|its| its.launch(&Parameters::default()));
        let end = run(&machine, what.expect("it can start")).end;
        assert_eq!(end.how, How::Exited);
        let (searched, ended) = (end.code & 0xffff, end.code >> 16);
        println!("{searched} and {ended} bytes");
        assert!(
            (4000..=6200).contains(&searched) && (4000..=8500).contains(&ended),
            "it begins {searched} bytes further down, and {ended} at the end"
        );
        nothing_is_left(machine);
    })
}
