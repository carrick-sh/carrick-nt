//! `unwinding.exe` has asked real Windows for one step up from many places. The unwinder reads the same file and gets the same registers and
//! the same stack, and it has to say the same.
use carrick_conformance_nt::{
    programs::{root, UNWINDING},
    receipt::OracleReceipt,
};
use carrick_nt_user::{
    CodeVa, Functions, Handles, Image, Module, Register, Registers, Rva, StackVa, Steps, Vector,
    VectorRegister,
};
use carrick_pe_loader::{PeHeaders, PeLoader, StubExportProvider};
use std::fmt::{self, Display, Write};

/// The questions in the program's order, and where in the file each one is. They are the labels of the program's assembler text.
const ANY: [(&str, u32); 52] = [
    ("pushes, at its first byte", 0x1000),
    ("pushes, after one", 0x1001),
    ("pushes, inside", 0x1003),
    ("pushes, before its first pop", 0x1004),
    ("pushes, before its last pop", 0x1006),
    ("pushes, before ret", 0x1007),
    ("small, inside", 0x100f),
    ("small, before its add", 0x1010),
    ("small, before ret", 0x1017),
    ("large, inside", 0x101f),
    ("huge, inside", 0x102f),
    ("frame, at its first byte", 0x1038),
    ("frame, after the push", 0x1039),
    ("frame, before rbp is set", 0x103d),
    ("frame, inside", 0x1042),
    ("frame, before its lea", 0x1043),
    ("frame, before its pop", 0x1047),
    ("saves, before the first", 0x104d),
    ("saves, after rdi", 0x1052),
    ("saves, inside", 0x1057),
    ("saves far away, inside", 0x107f),
    ("chained, inside", 0x109a),
    ("jumps, before its jmp", 0x10a3),
    ("ends with jmp rax, before its add", 0x10ae),
    ("ends with jmp rax, before its pop", 0x10b2),
    ("ends with jmp rax, before its jmp", 0x10b3),
    ("the same without a prefix, before its pop", 0x10c0),
    ("the same without a prefix, before its jmp", 0x10c1),
    ("ends with jmp [rax], before its pop", 0x10cd),
    ("ends with jmp [rax], before its jmp", 0x10ce),
    ("ends with jmp [r10], before its pop", 0x10da),
    ("ends with jmp [r10], before its jmp", 0x10db),
    ("the same with a wide prefix, before its pop", 0x10e8),
    ("the same with a wide prefix, before its jmp", 0x10e9),
    ("later part with a frame, at its first byte", 0x10f7),
    ("later part with a frame, inside", 0x10fb),
    ("leaf", 0x1115),
    ("machine frame", 0x1089),
    ("machine frame with a code", 0x108e),
    ("ends with jmp r9, before its pop", 0x1121),
    ("ends with jmp r9, before its jmp", 0x1122),
    ("jmp r9 with a wide prefix, before its pop", 0x112f),
    ("jmp r9 with a wide prefix, before its jmp", 0x1130),
    ("ends with jmp [rip + 0], before its pop", 0x113d),
    ("ends with jmp [rip + 0], before its jmp", 0x113e),
    ("jmp [rip + 0] with a wide prefix, before its pop", 0x114e),
    ("jmp [rip + 0] with a wide prefix, before its jmp", 0x114f),
    ("jmp [rax] with a wide prefix, before its pop", 0x1160),
    ("jmp [rax] with a wide prefix, before its jmp", 0x1161),
    ("room by a push, inside", 0x1165),
    ("room by a push, before its pop", 0x1166),
    ("room by a push, before ret", 0x1167),
];
const FOR_A_HANDLER: [(&str, u32); 9] = [
    ("handles, right behind its prologue", 0x1103),
    ("handles, further inside", 0x1104),
    ("handles, at its first byte", 0x10fe),
    ("handles, inside its prologue", 0x10ff),
    ("handles, before its pop", 0x1109),
    ("cleans, inside", 0x110f),
    ("room by a push, inside", 0x1165),
    ("room by a push, before its pop", 0x1166),
    ("room by a push, before ret", 0x1167),
];

/// Where the stack pointer is, and which words of the stack are there: from so many below it to so many above.
const TOP: u64 = 0x1000_0800;
const BELOW: i64 = 0x100;
const ABOVE: i64 = 0x3_0000 - BELOW;
/// Each word says which one it is.
const WORD: u64 = 0x5ac4_0000_0000_0000;
fn read(StackVa(at): StackVa) -> Option<u64> {
    let word = at.wrapping_sub(TOP).cast_signed().div_euclid(8);
    let is_there = (-BELOW..ABOVE).contains(&word);
    is_there.then(|| WORD | (word + BELOW).cast_unsigned())
}
/// As the program prints it.
struct Held(u64);
impl Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 & 0xffff_0000_0000_0000 == WORD {
            let word = (self.0 & 0xffff_ffff).cast_signed() - BELOW;
            return write!(f, "s[{word:#x}]");
        }
        let far = self.0.wrapping_sub(TOP).cast_signed();
        if far.unsigned_abs() < 0x18_0000 {
            return write!(f, "rsp{far:+#x}");
        }
        write!(f, "{:#x}", self.0)
    }
}
const NAMES: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];

struct Program {
    memory: Vec<u8>,
    base: CodeVa,
    functions: Functions,
}
impl Program {
    fn read() -> Program {
        let file = UNWINDING.read();
        let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
        let plan = loader.load(&file).expect("a good program");
        let mut memory = vec![0; usize::try_from(plan.total_virtual_size).expect("small")];
        plan.apply_to_buffer(&file, &mut memory).expect("it fits");
        let heads = PeHeaders::parse(&file).expect("good heads");
        let list = heads.data_directory(3).expect("a directory");
        let functions = Functions {
            at: list.virtual_address,
            len: list.size,
        };
        let base = CodeVa(heads.optional.image_base);
        Program {
            memory,
            base,
            functions,
        }
    }
    /// One step up, as the program prints it.
    fn line(&self, question: &str, at: u32, handles: Handles) -> String {
        let image = Image::in_memory(&self.memory);
        let module = Module::new(self.base, image, self.functions).expect("a list");
        if module.function(Rva(at)).is_none() {
            return format!("{question}: no entry");
        }
        let mut registers = Registers::new(CodeVa(self.base.0 + u64::from(at)));
        for (number, which) in (0x1000..).zip(Register::ALL) {
            registers.set(which, number)
        }
        registers.set(Register::Rsp, TOP);
        registers.set(Register::Rbp, TOP + 0x100);
        for number in 0..16 {
            let which = VectorRegister::new(number).expect("one of sixteen");
            registers.set_vector(which, Vector::default())
        }
        let before = registers.clone();
        let steps = &mut Steps::for_a_search();
        let frame = module.unwind(&mut registers, handles, steps, &mut { read });
        let frame = frame.unwrap_or_else(|why| panic!("{question}: {why}"));
        let mut line = format!(
            "{question}: rip {} frame {}",
            Held(registers.pc.0),
            Held(frame.established.0)
        );
        let mut say = |what: fmt::Arguments<'_>| line.write_fmt(what).expect("a text");
        for (name, which) in NAMES.iter().zip(Register::ALL) {
            let is = registers.get(which);
            if is != before.get(which) {
                say(format_args!(" {name} {}", Held(is)))
            }
        }
        for number in [6, 15] {
            let which = VectorRegister::new(number).expect("one of sixteen");
            let Vector { low, high } = registers.vector(which);
            if (low, high) != (0, 0) {
                say(format_args!(" xmm{number} {} {}", Held(low), Held(high)))
            }
        }
        if let Some((_, _, data)) = frame.handler {
            // Both functions have the same handler, and its data says which one it was.
            let data = self.memory[data.0 as usize..]
                .first_chunk()
                .expect("a word");
            let data = u32::from_le_bytes(*data);
            say(format_args!(" handler, ours: true, data {data:#x}"))
        }
        line
    }
}

#[test]
fn one_step_up_is_as_on_windows() {
    let program = Program::read();
    let receipt = root().join("tests/oracle/receipts/unwinding.json");
    let receipt = OracleReceipt::from_file(receipt).expect("what Windows did");
    // The bytes, because the text beside them is only for people to read.
    let recorded = receipt.decode_stdout().expect("its bytes");
    let recorded = String::from_utf8(recorded).expect("the program prints a text");
    let recorded: Vec<_> = recorded
        .lines()
        .take_while(|line| *line != "raised, and frame 1 takes it")
        .collect();
    let mut ours = vec!["one step up".to_owned()];
    // Without a handler asked for, Windows says none.
    let plain = |(question, at)| {
        let line = program.line(question, at, Handles::Unwinding);
        assert!(!line.contains("handler"), "nobody asked for one: {line}");
        line
    };
    ours.extend(ANY.map(plain));
    for (handles, name) in [
        (Handles::Exceptions, "for exceptions"),
        (Handles::Unwinding, "for unwinding"),
    ] {
        ours.push(format!("asked for a handler {name}"));
        let asks = |(question, at)| program.line(question, at, handles);
        ours.extend(FOR_A_HANDLER.map(asks))
    }
    let other: Vec<_> = ours
        .iter()
        .zip(&recorded)
        .filter(|(ours, recorded)| ours != recorded)
        .collect();
    assert!(other.is_empty(), "Windows says something else: {other:#?}");
    assert_eq!(ours.len(), recorded.len(), "a question is missing");
}
