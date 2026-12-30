//! One step up from every place in the functions of our own programs. LLVM wrote both their code and their unwind data. This test follows
//! the code, and the unwinder reads the data, and both have to find the same caller.
//!
//! It follows each function from its first byte to its last, and doesn't jump. After an epilogue the function goes on as before it.
use carrick_conformance_nt::programs::ALL;
use carrick_nt_abi::{exception::Context, GuestVa};
use carrick_nt_user::{
    CodeVa, Functions, Handles, Image, LandingFrame, Module, Register, Registers, StackVa, Steps,
    Vector, VectorRegister,
};
use carrick_pe_loader::{PeHeaders, PeLoader, StubExportProvider};
use carrick_wire::{bytes_of, Cursor};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};

/// Where the caller goes on, and the stack pointer as the function begins.
const BACK: u64 = 0x7ff6_1234_5678;
const SP: u64 = 0x1000_0008;
/// "x64 calling convention": what a function has to give back.
const KEPT: [Register; 8] = [
    Register::Rbx,
    Register::Rbp,
    Register::Rsi,
    Register::Rdi,
    Register::R12,
    Register::R13,
    Register::R14,
    Register::R15,
];
const NAMES: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];
fn register(name: &str) -> Option<Register> {
    let number = NAMES.iter().position(|one| *one == name)?;
    Some(Register::ALL[number])
}
/// `xmm6` to `xmm15`: the others belong to nobody.
fn vector(name: &str) -> Option<VectorRegister> {
    let number: u8 = name.strip_prefix("xmm")?.parse().ok()?;
    VectorRegister::new(number).filter(|_| number >= 6)
}
fn number(text: &str) -> Option<u64> {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

fn tool() -> PathBuf {
    let told = Command::new("rustc")
        .args(["--print", "target-libdir"])
        .output();
    let libdir = String::from_utf8(told.expect("ask the compiler").stdout).expect("a path");
    Path::new(libdir.trim()).join("../bin/llvm-objdump")
}
/// Every instruction of a file by its address, as text.
fn instructions(tool: &Path, file: &Path) -> BTreeMap<u64, String> {
    let out = Command::new(tool)
        .args(["-d", "-M", "intel", "--no-show-raw-insn"])
        .arg(file)
        .output();
    let out = out.unwrap_or_else(|why| panic!("no {}: {why}", tool.display()));
    assert!(out.status.success(), "llvm-objdump can't read {file:?}");
    let said = String::from_utf8(out.stdout).expect("text");
    let line = |line: &str| {
        let (at, what) = line.trim_start().split_once(':')?;
        let at = u64::from_str_radix(at, 16).ok()?;
        let what: Vec<_> = what.split_whitespace().collect();
        (!what.is_empty()).then(|| (at, what.join(" ")))
    };
    said.lines().filter_map(line).collect()
}

/// The CPU, as far as a frame needs one.
#[derive(Clone)]
struct Machine {
    now: Registers,
    stack: BTreeMap<u64, u64>,
    frame: Option<Register>,
    /// What the function has kept on the stack, and so may use.
    kept: Vec<Register>,
    kept_vectors: Vec<VectorRegister>,
    /// What it has lost by giving back room that it got with a `push`: `push rax` and `pop rcx` are shorter than two sums. The caller
    /// doesn't expect such a register back, and nothing says what was in it.
    lost: Vec<Register>,
    /// How much room the function asks for, if that is too much for one instruction.
    rax: u64,
}
impl Machine {
    fn called() -> Machine {
        let mut now = Registers::new(CodeVa(0));
        for (index, which) in (0..).zip(Register::ALL) {
            now.set(which, 0xaaaa_0000 + index)
        }
        for index in 0..16 {
            let low = 0xbbbb_0000 + u64::from(index);
            let which = VectorRegister::new(index).expect("one of sixteen");
            now.set_vector(which, Vector { low, high: !low })
        }
        now.set(Register::Rsp, SP);
        Machine {
            now,
            stack: [(SP, BACK)].into(),
            frame: None,
            kept: vec![],
            kept_vectors: vec![],
            lost: vec![],
            rax: 0,
        }
    }
    /// Whether these are the caller's.
    fn is_the_caller(&self, registers: &Registers) -> bool {
        let mut its = Machine::called().now;
        its.pc = CodeVa(BACK);
        its.set(Register::Rsp, SP + 8);
        for which in &self.lost {
            its.set(*which, registers.get(*which))
        }
        *registers == its
    }
    fn sp(&self) -> u64 {
        self.now.sp().0
    }
    /// `[rsp + 0x20]`, or the same with the frame's register, or `None` for all others.
    fn address(&self, text: &str) -> Option<u64> {
        let (_, text) = text.split_once('[')?;
        let mut words = text.strip_suffix(']')?.split(' ');
        let base = register(words.next()?)?;
        if base != Register::Rsp && Some(base) != self.frame {
            return None;
        }
        let base = self.now.get(base);
        match (words.next(), words.next().and_then(number), words.next()) {
            (None, None, None) => Some(base),
            (Some("+"), Some(far), None) => Some(base + far),
            (Some("-"), Some(far), None) => Some(base - far),
            _ => None,
        }
    }
    /// Says whether the function ends here.
    fn run(&mut self, what: &str, in_prologue: bool) -> bool {
        let (name, rest) = what.split_once(' ').unwrap_or((what, ""));
        let (to, from) = rest.split_once(", ").unwrap_or((rest, ""));
        let sp = self.sp();
        match (name, to) {
            ("push", _) => {
                let which = register(to).expect("a whole register");
                self.now.set(Register::Rsp, sp - 8);
                self.stack.insert(sp - 8, self.now.get(which));
                self.kept.push(which)
            }
            // The flags belong to nobody.
            ("pushfq", _) => self.now.set(Register::Rsp, sp - 8),
            ("popfq", _) => self.now.set(Register::Rsp, sp + 8),
            ("pop", _) => {
                let which = register(to).expect("a whole register");
                self.now.set(which, self.stack[&sp]);
                self.now.set(Register::Rsp, sp + 8)
            }
            ("sub", "rsp") => {
                let bytes = if from == "rax" {
                    self.rax
                } else {
                    number(from).expect("a number")
                };
                self.now.set(Register::Rsp, sp - bytes)
            }
            ("add", "rsp") => {
                let bytes = number(from).expect("a number");
                self.now.set(Register::Rsp, sp + bytes)
            }
            ("lea", "rsp") => {
                let at = self.address(from).expect("the frame");
                self.now.set(Register::Rsp, at)
            }
            (_, "rsp") if !matches!(name, "cmp" | "test" | "call") => {
                panic!("it doesn't know what {what} does")
            }
            ("mov", "eax") if in_prologue => self.rax = number(from).unwrap_or(0),
            ("lea" | "mov", _)
                if in_prologue && register(to).is_some_and(|to| KEPT.contains(&to)) =>
            {
                let which = register(to).expect("one of them");
                let at = if from == "rsp" {
                    Some(sp)
                } else {
                    self.address(from)
                };
                if let Some(at) = at {
                    self.now.set(which, at);
                    self.frame = Some(which)
                }
            }
            ("mov", _) if in_prologue && to.contains('[') => {
                if let (Some(at), Some(which)) = (self.address(to), register(from)) {
                    self.stack.insert(at, self.now.get(which));
                    self.kept.push(which)
                }
            }
            ("movaps" | "movups" | "movdqa" | "movdqu", _) if in_prologue && to.contains('[') => {
                if let (Some(at), Some(which)) = (self.address(to), vector(from)) {
                    let its = self.now.vector(which);
                    self.stack.extend([(at, its.low), (at + 8, its.high)]);
                    self.kept_vectors.push(which)
                }
            }
            // It gets its own value back, or loads something else that nobody else can see.
            ("mov", _) => {
                let its = self.address(from).and_then(|at| self.stack.get(&at));
                if let (Some(its), Some(which)) = (its, register(to)) {
                    let its = *its;
                    self.now.set(which, its)
                }
            }
            ("movaps" | "movups" | "movdqa" | "movdqu", _) => {
                let its = self.address(from).and_then(|at| {
                    let low = *self.stack.get(&at)?;
                    let high = *self.stack.get(&(at + 8))?;
                    Some(Vector { low, high })
                });
                if let (Some(its), Some(which)) = (its, vector(to)) {
                    self.now.set_vector(which, its)
                }
            }
            ("ret", _) => return true,
            ("jmp", _) => return sp == SP,
            _ => {}
        }
        false
    }
    /// The function uses whatever it has kept.
    fn uses_its_registers(&mut self) {
        for which in KEPT {
            if self.kept.contains(&which) && self.frame != Some(which) {
                self.now.set(which, 0xdead_0000 + self.now.get(which))
            }
        }
        for which in self.kept_vectors.clone() {
            self.now.set_vector(which, Vector::default())
        }
    }
}

/// `unwinding.exe` has functions that nobody ever calls. They are written by hand to ask Windows about one place in them, and these
/// don't give everything back, or end with a jump that isn't the end of a function for Windows or for us. Each is named by a place in
/// it. `one_step_up` holds the answers about them.
const NEVER_CALLED: &[(&str, &[u32])] = &[
    ("unwinding.exe", &[0x1080, 0x10c0, 0x10cd, 0x10da, 0x1121]),
    // They move to a stack that no unwind code knows about.
    ("handler_rules.exe", &[0x1022, 0x1035]),
    // It asks `RtlCaptureContext` about registers that it has set by hand, and moves the stack to a multiple of 16 for that.
    ("rust_names.exe", &[0x1e33]),
];

/// How many places were looked at, and what was wrong at the others.
#[derive(Default)]
struct Found {
    functions: usize,
    places: usize,
    wrong: Vec<String>,
}
fn look_at(tool: &Path, name: &str, path: &Path, found: &mut Found) {
    let file = std::fs::read(path).expect("a kept program");
    let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
    let plan = loader.load(&file).expect("a good program");
    let mut memory = vec![0; usize::try_from(plan.total_virtual_size).expect("small")];
    plan.apply_to_buffer(&file, &mut memory).expect("it fits");
    let heads = PeHeaders::parse(&file).expect("good heads");
    let list = heads.data_directory(3).expect("a directory");
    let base = heads.optional.image_base;
    let functions = Functions {
        at: list.virtual_address,
        len: list.size,
    };
    let module = Module::new(CodeVa(base), Image::in_memory(&memory), functions);
    let module = module.expect("a list of functions");
    let code = instructions(tool, path);
    let word = |at: u32| {
        let its = memory[at as usize..].first_chunk().expect("a word");
        u32::from_le_bytes(*its)
    };
    for index in 0..list.size / 12 {
        let entry = list.virtual_address.0 + 12 * index;
        let [begins, ends, data] = [0, 4, 8].map(|more| word(entry + more));
        let prologue = u32::from(memory[data as usize + 1]);
        // The one that began the function has its other parts. And nobody has called a function that the CPU began, so it has no caller of
        // the kind that is compared here.
        let codes = &memory[data as usize + 4..][..2 * usize::from(memory[data as usize + 2])];
        let interrupted = codes.last_chunk().is_some_and(|[_, kind]| kind & 15 == 10);
        if memory[data as usize] >> 3 & 4 != 0 || interrupted {
            continue;
        }
        let mut left_out = NEVER_CALLED
            .iter()
            .filter(|(program, _)| *program == name)
            .flat_map(|(_, places)| *places);
        if left_out.any(|at| (begins..ends).contains(at)) {
            continue;
        }
        found.functions += 1;
        let mut machine = Machine::called();
        let mut body: Option<Machine> = None;
        let its = base + u64::from(begins)..base + u64::from(ends);
        for (at, what) in code.range(its) {
            let into = (at - base) as u32 - begins;
            if into >= prologue && body.is_none() {
                machine.uses_its_registers();
                body = Some(machine.clone())
            }
            machine.now.pc = CodeVa(*at);
            // What it takes from the stack isn't its caller's, but for what every function gives back.
            let popped = what.strip_prefix("pop ").and_then(register);
            let read = what.strip_prefix("mov ").and_then(|rest| {
                let (to, from) = rest.split_once(", ")?;
                machine.address(from).and(register(to))
            });
            let taken = popped.or(read);
            machine
                .lost
                .extend(taken.filter(|which| !KEPT.contains(which)));
            let mut registers = machine.now.clone();
            let mut read = |StackVa(at)| machine.stack.get(&at).copied();
            let steps = &mut Steps::for_a_search();
            let up = module.unwind(&mut registers, Handles::Exceptions, steps, &mut read);
            found.places += 1;
            let is_known = ENDS_THAT_NOBODY_KNOWS.contains(&(name, *at));
            let is_right = up.is_ok() && machine.is_the_caller(&registers);
            if is_right == is_known {
                let why = up.err().map_or(String::new(), |why| format!(": {why}"));
                found.wrong.push(format!("{name}, {at:#x}, {what}{why}"))
            }
            if machine.run(what, into < prologue) {
                machine = body.clone().unwrap_or(machine)
            }
        }
    }
}

/// Here LLVM has made a call the last thing of a function, and jumps through a word at a register and a bit further (`jmp [rax + 8]`). "x64 exception handling" doesn't take that for an epilogue, so nobody
/// finds the caller, on Windows neither. It's a place where only an exception from outside could come.
const ENDS_THAT_NOBODY_KNOWS: [(&str, u64); 2] = [
    ("own_code.exe", 0x1_4000_2673),
    ("own_code.exe", 0x1_4000_2674),
];
#[test]
fn both_find_the_same_caller() {
    let tool = tool();
    let mut found = Found::default();
    for kept in ALL {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../programs")
            .join(kept.file);
        look_at(&tool, kept.file, &path, &mut found)
    }
    println!("{} places in {} functions", found.places, found.functions);
    assert!(found.functions > 0, "nobody has looked at anything");
    assert!(
        found.wrong.is_empty(),
        "another caller at {} of {} places: {:#?}",
        found.wrong.len(),
        found.places,
        found.wrong
    );
}

/// Our `ntdll` calls a function for the program before that goes on. An exception that comes out of there goes up to the frame in which the program
/// lands. Its registers lie where the unwind data of our function says, and all that the frame's function has to keep are right there.
///
/// Our `ntdll` has other functions that the CPU seems to have begun, and only one leads there.
#[test]
fn a_landing_can_be_found_from_the_function_that_is_called_first() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs/ntdll.dll");
    let file = std::fs::read(path).expect("our library");
    let loader = PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32));
    let plan = loader.load(&file).expect("a good library");
    let mut memory = vec![0; usize::try_from(plan.total_virtual_size).expect("small")];
    plan.apply_to_buffer(&file, &mut memory).expect("it fits");
    let heads = PeHeaders::parse(&file).expect("good heads");
    let list = heads.data_directory(3).expect("a directory");
    let functions = Functions {
        at: list.virtual_address,
        len: list.size,
    };
    let base = CodeVa(heads.optional.image_base);
    let module = Module::new(base, Image::in_memory(&memory), functions);
    let module = module.expect("a list of functions");

    let mut lands = Machine::called().now;
    lands.pc = CodeVa(BACK);
    let none = vec![0; size_of::<Context>()];
    let none: Context = Cursor::new(&none).take().expect("zeros");
    let frame = LandingFrame::new(&lands, &none, GuestVa(1));
    const AT: u64 = 0x2000_0000;
    /// Three instructions of three bytes: the stack, the argument, and the call.
    const BEHIND_ITS_CALL: u64 = 9;
    let mut read = |StackVa(at)| {
        let place = usize::try_from(at.checked_sub(AT)?).ok()?;
        Cursor::starting(bytes_of(&frame), place)?.take()
    };
    let mut leads_there = |begins: u32| {
        let mut registers = Registers::new(CodeVa(base.0 + u64::from(begins) + BEHIND_ITS_CALL));
        registers.set(Register::Rsp, AT);
        let steps = &mut Steps::for_a_search();
        let up = module.unwind(&mut registers, Handles::Exceptions, steps, &mut read);
        let same = |which: Register| registers.get(which) == lands.get(which);
        up.is_ok()
            && registers.pc == lands.pc
            && registers.sp() == lands.sp()
            && KEPT.into_iter().all(same)
            && (6..16).all(|number| {
                let which = VectorRegister::new(number).expect("one of sixteen");
                registers.vector(which) == lands.vector(which)
            })
    };
    let all = 0..list.size / 12;
    let begins = all.map(|index| {
        let at = usize::try_from(list.virtual_address.0 + 12 * index).expect("a place");
        let mut from = Cursor::starting(&memory, at).expect("a function");
        from.take::<u32>().expect("where it begins")
    });
    let count = begins.filter(|begins| leads_there(*begins)).count();
    assert_eq!(count, 1, "nobody comes to the landing, or too many do");
}
