//! One step up from frames that we make ourselves. A small machine here runs a prologue, step by step, with registers that we know, and
//! the unwinder has to give them back. So what is right comes from the machine, and not from another unwinder.
//!
//! Every function begins at `BEGINS`, and each step of its prologue counts as an instruction of four bytes.
use carrick_nt_abi::{FunctionTable, GuestVa};
use carrick_nt_user::{
    BadUnwind, CodeVa, Frame, Functions, Handles, Image, Module, Register, Registers, Rva, StackVa,
    Steps, Vector, VectorRegister,
};
use carrick_wire::bytes_of;
use std::{cell::RefCell, collections::BTreeMap};

const BASE: u64 = 0x1_4000_0000;
const LIST: u32 = 0x100;
const DATA: u32 = 0x200;
const BEGINS: u32 = 0x1000;
const ENDS: u32 = 0x1200;
const MEMORY: usize = 0x2000;
/// Where the caller goes on.
const BACK: u64 = 0x7ff6_1234_5678;
/// The stack pointer as the function begins.
const SP: u64 = 0x1000_0008;

/// One step of a prologue.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Push(Register),
    Room(u32),
    Frame(Register, u8),
    Save(Register, u32),
    SaveVector(u8, u32),
    /// The CPU does this one before the first instruction.
    Interrupt {
        code: bool,
    },
}
use Step::{Frame as SetFrame, Interrupt, Push, Room, Save, SaveVector};
fn vector(number: u8) -> VectorRegister {
    VectorRegister::new(number).expect("one of sixteen")
}
fn number(which: Register) -> u8 {
    let found = Register::ALL.iter().position(|one| *one == which);
    u8::try_from(found.expect("one of sixteen")).expect("one of sixteen")
}

/// The CPU, as far as a prologue needs one.
#[derive(Clone)]
struct Machine {
    now: Registers,
    stack: BTreeMap<u64, u64>,
    /// What the function has kept, and so may use.
    kept: Vec<Register>,
    kept_vectors: Vec<u8>,
    frame: Option<Register>,
}
impl Machine {
    /// Right after the call.
    fn called() -> Machine {
        let mut now = Registers::new(CodeVa(BASE + u64::from(BEGINS)));
        for which in Register::ALL {
            now.set(which, 0xaaaa_0000 + u64::from(number(which)));
        }
        for which in 0..16 {
            let low = 0xbbbb_0000 + u64::from(which);
            now.set_vector(vector(which), Vector { low, high: !low })
        }
        now.set(Register::Rsp, SP);
        Machine {
            now,
            stack: [(SP, BACK)].into(),
            kept: vec![],
            kept_vectors: vec![],
            frame: None,
        }
    }
    fn sp(&self) -> u64 {
        self.now.sp().0
    }
    fn push(&mut self, what: u64) {
        let sp = self.sp() - 8;
        self.now.set(Register::Rsp, sp);
        self.stack.insert(sp, what);
    }
    fn run(&mut self, step: Step) {
        match step {
            Push(which) => {
                self.push(self.now.get(which));
                self.kept.push(which)
            }
            Room(bytes) => self.now.set(Register::Rsp, self.sp() - u64::from(bytes)),
            SetFrame(which, sixteens) => {
                self.now.set(which, self.sp() + 16 * u64::from(sixteens));
                self.frame = Some(which)
            }
            Save(which, above) => {
                let at = self.sp() + u64::from(above);
                self.stack.insert(at, self.now.get(which));
                self.kept.push(which)
            }
            SaveVector(which, above) => {
                let at = self.sp() + u64::from(above);
                let its = self.now.vector(vector(which));
                self.stack.extend([(at, its.low), (at + 8, its.high)]);
                self.kept_vectors.push(which)
            }
            Interrupt { code } => {
                // It comes instead of the call, so it finds the stack as it was before that.
                let before = self.sp() + 8;
                self.now.set(Register::Rsp, before);
                for its in [0x2b, before, 0x246, 0x33, BACK] {
                    self.push(its)
                }
                if code {
                    self.push(0xc0de)
                }
            }
        }
    }
    /// The function uses whatever it has kept.
    fn uses_its_registers(&mut self) {
        for which in self.kept.clone() {
            if self.frame != Some(which) {
                self.now.set(which, 0xdead)
            }
        }
        for which in self.kept_vectors.clone() {
            let (low, high) = (0xdead, 0xdead);
            self.now.set_vector(vector(which), Vector { low, high })
        }
    }
}
/// The step that sets the frame register, if one does.
fn frame_of(steps: &[Step]) -> Option<(Register, u8)> {
    steps.iter().find_map(|step| {
        if let SetFrame(which, sixteens) = step {
            Some((*which, *sixteens))
        } else {
            None
        }
    })
}
/// What the caller has when the function is back. Only the register that says where the frame was is lost if nobody has kept it.
fn caller(steps: &[Step]) -> Registers {
    let mut its = Machine::called().now;
    its.pc = CodeVa(BACK);
    its.set(Register::Rsp, SP + 8);
    let kept = |which| steps.contains(&Push(which));
    let lost = frame_of(steps).filter(|(which, _)| !kept(*which));
    if let Some((which, _)) = lost {
        let mut machine = Machine::called();
        steps.iter().for_each(|step| machine.run(*step));
        its.set(which, machine.now.get(which))
    }
    its
}

/// The codes for these steps, as "struct UNWIND_CODE" has them: the last step comes first.
fn codes(steps: &[Step]) -> Vec<u8> {
    let mut all = Vec::new();
    for (index, step) in steps.iter().enumerate().rev() {
        let is_first = matches!(step, Interrupt { .. });
        let behind = if is_first { 0 } else { end_of(index) };
        let mut code = |kind: u8, info: u8| all.extend([behind, kind | info << 4]);
        let far = |bytes: u32, by: u32| u16::try_from(bytes / by).ok();
        match *step {
            Push(which) => code(0, number(which)),
            Room(bytes @ 8..=128) => code(2, u8::try_from(bytes / 8 - 1).expect("it's small")),
            Room(bytes) => match far(bytes, 8) {
                Some(short) => {
                    code(1, 0);
                    all.extend(bytes_of(&short))
                }
                None => {
                    code(1, 1);
                    all.extend(bytes_of(&bytes))
                }
            },
            SetFrame(..) => code(3, 0),
            Save(which, above) => match far(above, 8) {
                Some(short) => {
                    code(4, number(which));
                    all.extend(bytes_of(&short))
                }
                None => {
                    code(5, number(which));
                    all.extend(bytes_of(&above))
                }
            },
            SaveVector(which, above) => match far(above, 16) {
                Some(short) => {
                    code(8, which);
                    all.extend(bytes_of(&short))
                }
                None => {
                    code(9, which);
                    all.extend(bytes_of(&above))
                }
            },
            Interrupt { code: has } => code(10, has.into()),
        }
    }
    all
}
/// Where the instruction of this step ends.
fn end_of(index: usize) -> u8 {
    u8::try_from(4 * (index + 1)).expect("a short prologue")
}
fn put(memory: &mut [u8], at: u32, what: &[u8]) {
    let at = at as usize;
    memory[at..at + what.len()].copy_from_slice(what)
}
fn entry(memory: &mut [u8], place: u32, begins: u32, ends: u32, data: u32) {
    for (at, word) in (LIST + 12 * place..).step_by(4).zip([begins, ends, data]) {
        put(memory, at, bytes_of(&word))
    }
}
/// `more` is what follows the codes: a handler, or the entry where it goes on.
fn data(memory: &mut [u8], at: u32, flags: u8, steps: &[Step], more: &[u32]) {
    let codes = codes(steps);
    let frame = frame_of(steps).map(|(which, sixteens)| number(which) | sixteens << 4);
    let count = u8::try_from(codes.len() / 2).expect("a short prologue");
    let prologue = steps.len().checked_sub(1).map_or(0, end_of);
    let mut all = vec![1 | flags << 3, prologue, count, frame.unwrap_or(0)];
    all.extend(codes);
    all.resize(all.len().next_multiple_of(4), 0);
    all.extend(more.iter().flat_map(bytes_of));
    put(memory, at, &all)
}
/// An image with one function, and nothing but `nop` in it.
fn image_of(steps: &[Step], flags: u8, more: &[u32]) -> Vec<u8> {
    let mut memory = vec![0; MEMORY];
    put(&mut memory, BEGINS, &[0x90; (ENDS - BEGINS) as usize]);
    entry(&mut memory, 0, BEGINS, ENDS, DATA);
    data(&mut memory, DATA, flags, steps, more);
    memory
}
fn functions(count: u32) -> Functions {
    Functions {
        at: Rva(LIST),
        len: 12 * count,
    }
}
thread_local! {
    /// What the program has written itself, from `BASE` on.
    static WRITTEN: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
}
fn reads(CodeVa(at): CodeVa) -> Option<u8> {
    let at = usize::try_from(at.checked_sub(BASE)?).ok()?;
    WRITTEN.with_borrow(|all| all.get(at).copied())
}
/// The same memory, but the program has written it itself and has a table for it.
fn written(memory: &[u8], count: u32, at: u32) -> Option<Module<'static>> {
    WRITTEN.replace(memory.to_vec());
    let end = BASE + memory.len() as u64;
    let list = GuestVa::new(BASE + u64::from(LIST));
    let table = FunctionTable::new(list, count, (GuestVa::new(BASE), GuestVa::new(end)));
    Module::written(&table, CodeVa(BASE + u64::from(at)), reads)
}
type Stepped = Result<(Registers, Frame), BadUnwind>;
/// Whoever writes the same code itself has the same way up.
fn is_as_written(
    memory: &[u8],
    count: u32,
    from: &Registers,
    handles: Handles,
    image: &Stepped,
    mut read: impl FnMut(StackVa) -> Option<u64>,
) {
    let at = u32::try_from(from.pc.0 - BASE).expect("in the image");
    let mut registers = from.clone();
    let steps = &mut Steps::for_a_search();
    let Some(module) = written(memory, count, at) else {
        let list = Module::new(CodeVa(BASE), Image::in_memory(memory), functions(count));
        let its = list.expect("a list").function(Rva(at));
        return assert_eq!(its, None, "nobody finds the function at {at:#x}");
    };
    let found = module.unwind(&mut registers, handles, steps, &mut read);
    let found = found.map(|frame| (registers, frame));
    assert_eq!(
        found, *image,
        "another way up from code that it has written, at {at:#x}"
    )
}
/// One step up, with `count` functions in the list.
fn up_with(
    memory: &[u8],
    count: u32,
    machine: &Machine,
    at: u32,
    handles: Handles,
) -> Result<(Registers, Frame), BadUnwind> {
    let module =
        Module::new(CodeVa(BASE), Image::in_memory(memory), functions(count)).expect("a list");
    let mut registers = machine.now.clone();
    registers.pc = CodeVa(BASE + u64::from(at));
    let mut read = |StackVa(at)| machine.stack.get(&at).copied();
    let from = registers.clone();
    let steps = &mut Steps::for_a_search();
    let found = module.unwind(&mut registers, handles, steps, &mut read);
    let found = found.map(|frame| (registers, frame));
    is_as_written(memory, count, &from, handles, &found, read);
    found
}
fn up(memory: &[u8], machine: &Machine, at: u32) -> Result<(Registers, Frame), BadUnwind> {
    up_with(memory, 1, machine, at, Handles::Exceptions)
}

/// A step after which nothing may be moved by the one before it.
fn moves(step: &Step) -> bool {
    matches!(step, Push(_) | Room(_) | Interrupt { .. })
}
/// "Unwind procedure" allows these orders: the CPU's own frame comes first, then what moves the stack pointer, then the frame register,
/// and what is saved goes into room that is there.
fn makes_sense(steps: &[Step]) -> bool {
    let later = steps.get(1..).unwrap_or_default();
    let begins_right = !later.iter().any(|step| matches!(step, Interrupt { .. }));
    let settled = steps.iter().position(|step| !moves(step));
    let mut after = settled.map_or(&[][..], |at| &steps[at..]).iter();
    let one_frame = steps
        .iter()
        .filter(|step| matches!(step, SetFrame(..)))
        .count()
        < 2;
    begins_right && !after.any(moves) && one_frame
}
/// Each code, in each of its forms, and with registers of both kinds of number.
const EACH: [Step; 17] = [
    Push(Register::Rbx),
    Push(Register::R15),
    Room(8),
    Room(0x80),
    Room(0x88),
    Room(0x7_fff8),
    Room(0x8_0000),
    SetFrame(Register::Rbp, 0),
    SetFrame(Register::R13, 15),
    Save(Register::Rdi, 0x10),
    Save(Register::R12, 0x7_fff8),
    Save(Register::R14, 0x8_0000),
    SaveVector(6, 0x20),
    SaveVector(15, 0xf_fff0),
    SaveVector(7, 0x10_0000),
    Interrupt { code: false },
    Interrupt { code: true },
];
/// What is saved needs room. None of these reaches into another's.
fn with_room(steps: &[Step]) -> Vec<Step> {
    let mut steps = steps.to_vec();
    let saves = steps
        .iter()
        .position(|it| matches!(it, Save(..) | SaveVector(..)));
    let settled = steps.iter().position(|step| !moves(step));
    if let (Some(_), Some(settled)) = (saves, settled) {
        steps.insert(settled, Room(0x20_0000))
    }
    steps
}
fn check(steps: &[Step]) {
    let memory = image_of(steps, 0, &[]);
    let mut machine = Machine::called();
    steps.iter().for_each(|step| machine.run(*step));
    machine.uses_its_registers();
    let established = machine.sp();
    if machine.frame.is_some() {
        // From now on only the frame register knows where it was.
        machine.now.set(Register::Rsp, established - 0x1230)
    }
    let (found, frame) = up(&memory, &machine, ENDS - 1)
        .unwrap_or_else(|why| panic!("no way up from {steps:x?}: {why}"));
    assert_eq!(found, caller(steps), "wrong registers after {steps:x?}");
    assert_eq!(frame.established, StackVa(established), "{steps:x?}");
    assert_eq!(frame.handler, None);
}

#[test]
fn each_code_alone() {
    check(&[]);
    for step in EACH {
        check(&with_room(&[step]))
    }
}
#[test]
fn each_code_beside_each_other() {
    let mut pairs = 0;
    for first in EACH {
        for second in EACH {
            let steps = [first, second];
            if makes_sense(&steps) && first != second {
                check(&with_room(&steps));
                pairs += 1
            }
        }
    }
    assert!(pairs > EACH.len() * 4, "only {pairs} pairs make sense");
}

const ALL_KINDS: [Step; 7] = [
    Push(Register::Rbp),
    Push(Register::R12),
    Push(Register::Rbx),
    Room(0x58),
    SetFrame(Register::Rbp, 2),
    Save(Register::Rsi, 0x40),
    SaveVector(8, 0x10),
];
#[test]
fn a_prologue_that_has_run_halfway() {
    let memory = image_of(&ALL_KINDS, 1, &[0x1100, 0x1234]);
    let mut machine = Machine::called();
    for done in 0..=ALL_KINDS.len() {
        let at = BEGINS + 4 * u32::try_from(done).expect("few");
        let (found, frame) = up(&memory, &machine, at)
            .unwrap_or_else(|why| panic!("no way up after {done} steps: {why}"));
        let mut want = caller(&ALL_KINDS);
        // Nobody has touched what isn't kept yet.
        want.set(Register::Rbp, Machine::called().now.get(Register::Rbp));
        assert_eq!(found, want, "wrong registers after {done} steps");
        assert_eq!(frame.established, machine.now.sp(), "after {done} steps");
        let is_inside = done == ALL_KINDS.len();
        assert_eq!(frame.handler.is_some(), is_inside, "after {done} steps");
        if let Some(step) = ALL_KINDS.get(done) {
            machine.run(*step);
            let kept = machine.clone();
            machine.uses_its_registers();
            // A register can still be saved with its old value only as long as nobody uses it.
            if matches!(step, Push(Register::Rbp)) {
                machine.now = kept.now
            }
        }
    }
}

/// One instruction of an epilogue, and what the CPU does there.
#[derive(Clone, Copy, Debug)]
enum Back {
    Add,
    Lea,
    Pop(Register),
}
/// An epilogue ends with one of these.
const LAST: [&[u8]; 10] = [
    &[0xc3],
    &[0xc2, 8, 0],
    // rep ret
    &[0xf3, 0xc3],
    // To far behind the function, and to its own beginning.
    &[0xe9, 0, 0x10, 0, 0],
    &[0xeb, 0x80],
    // jmp [rip + 0], the only one of these that needs no prefix.
    &[0xff, 0x25, 0, 0, 0, 0],
    // jmp [rip + 0], jmp [r10], jmp rax and jmp r9, each with the prefix that Windows wants to see.
    &[0x48, 0xff, 0x25, 0, 0, 0, 0],
    &[0x49, 0xff, 0x22],
    &[0x48, 0xff, 0xe0],
    &[0x49, 0xff, 0xe1],
];
#[test]
fn an_epilogue_that_has_run_halfway() {
    let pushes = [Push(Register::R14), Push(Register::Rdi)];
    let small: (&[Step], &[u8], Back) = (&[Room(0x28)], &[0x48, 0x83, 0xc4, 0x28], Back::Add);
    let large: (&[Step], &[u8], Back) = (
        &[Room(0x1_0000)],
        &[0x48, 0x81, 0xc4, 0, 0, 1, 0],
        Back::Add,
    );
    let by_frame: (&[Step], &[u8], Back) = (
        &[Room(0x28), SetFrame(Register::Rbp, 1)],
        &[0x48, 0x8d, 0x65, 0x18],
        Back::Lea,
    );
    // `r12` needs one more byte than the others, and `r13` is one of the upper eight.
    let by_r12: (&[Step], &[u8], Back) = (
        &[Room(0x28), SetFrame(Register::R12, 1)],
        &[0x49, 0x8d, 0x64, 0x24, 0x18],
        Back::Lea,
    );
    let by_r13: (&[Step], &[u8], Back) = (
        &[Room(0x28), SetFrame(Register::R13, 1)],
        &[0x49, 0x8d, 0xa5, 0x18, 0, 0, 0],
        Back::Lea,
    );
    let mut tried = 0;
    for (room, gives_back, back) in [small, large, by_frame, by_r12, by_r13] {
        for last in LAST {
            let steps = [&pushes[..], room].concat();
            let mut memory = image_of(&steps, 1, &[0x1100, 0]);
            // The last function that the short jump reaches is this one itself, so it begins 128 bytes before that.
            let instructions: [(&[u8], Option<Back>); 4] = [
                (gives_back, Some(back)),
                (&[0x5f], Some(Back::Pop(Register::Rdi))),
                (&[0x41, 0x5e], Some(Back::Pop(Register::R14))),
                (last, None),
            ];
            let before_last = gives_back.len() + 3;
            let from = BEGINS + 0x80 - 2 - u32::try_from(before_last).expect("short");
            let mut machine = Machine::called();
            steps.iter().for_each(|step| machine.run(*step));
            machine.uses_its_registers();
            let mut at = from;
            for (bytes, _) in instructions {
                put(&mut memory, at, bytes);
                at += u32::try_from(bytes.len()).expect("short")
            }
            let mut at = from;
            for (bytes, back) in instructions {
                let (found, frame) = up(&memory, &machine, at).expect("one step up");
                let said = format!("{bytes:x?} of {steps:x?} with {last:x?}");
                assert_eq!(found, caller(&steps), "wrong registers before {said}");
                assert_eq!(frame.handler, None, "a handler before {said}");
                // With a frame pointer, Windows says where the return address is.
                let established = match machine.frame {
                    Some(_) => StackVa(caller(&steps).sp().0 - 8),
                    None => machine.now.sp(),
                };
                assert_eq!(
                    frame.established, established,
                    "another frame before {said}"
                );
                match back {
                    Some(Back::Add) => {
                        let Some(Room(bytes)) = room.first() else {
                            panic!("no room")
                        };
                        let sp = machine.sp() + u64::from(*bytes);
                        machine.now.set(Register::Rsp, sp)
                    }
                    Some(Back::Lea) => {
                        let frame = machine.frame.expect("a frame");
                        machine
                            .now
                            .set(Register::Rsp, machine.now.get(frame) + 0x18)
                    }
                    Some(Back::Pop(which)) => {
                        let sp = machine.sp();
                        machine.now.set(which, machine.stack[&sp]);
                        machine.now.set(Register::Rsp, sp + 8)
                    }
                    None => {}
                }
                at += u32::try_from(bytes.len()).expect("short");
                tried += 1
            }
        }
    }
    assert_eq!(tried, 5 * LAST.len() * 4);
}
/// These begin like an epilogue and go on in the function. So all of the prologue is still to undo, and the handler is asked.
#[test]
fn what_only_looks_like_an_epilogue() {
    let steps = [Push(Register::Rbx), Room(0x20)];
    for code in [
        &[0x48, 0x83, 0xc4, 0x20, 0x90, 0xc3][..],
        &[0x5b, 0x90],
        // To the instruction behind it, near and far.
        &[0xeb, 0],
        &[0xe9, 0, 0, 0, 0],
        // Another register than the frame's.
        &[0x48, 0x8d, 0x65, 0x20, 0xc3],
        // The same jumps without that prefix, and jmp [rax + 0].
        &[0x41, 0xff, 0xe1],
        &[0x41, 0xff, 0x22],
        &[0xff, 0xe0],
        &[0x48, 0xff, 0x60, 0],
        // call [rip + 0]
        &[0xff, 0x15, 0, 0, 0, 0],
    ] {
        let mut memory = image_of(&steps, 1, &[0x1100, 0]);
        put(&mut memory, BEGINS + 0x40, code);
        let mut machine = Machine::called();
        steps.iter().for_each(|step| machine.run(*step));
        machine.uses_its_registers();
        let (found, frame) = up(&memory, &machine, BEGINS + 0x40).expect("one step up");
        assert_eq!(found, caller(&steps), "{code:x?}");
        assert!(frame.handler.is_some(), "{code:x?} isn't an epilogue");
    }
}

/// There are sixteen registers, so an epilogue has no more pops than that.
#[test]
fn an_epilogue_has_sixteen_pops_at_most() {
    let steps = [Push(Register::Rbx), Room(0x100)];
    for pops in [16, 17] {
        let mut memory = image_of(&steps, 1, &[0x1100, 0]);
        put(&mut memory, BEGINS + 0x40, &vec![0x5b; pops]);
        put(&mut memory, BEGINS + 0x40 + pops as u32, &[0xc3]);
        let mut machine = Machine::called();
        steps.iter().for_each(|step| machine.run(*step));
        // Every word says how far it is from the stack pointer.
        for word in 0..32 {
            machine.stack.insert(machine.sp() + 8 * word, word);
        }
        let (found, frame) = up(&memory, &machine, BEGINS + 0x40).expect("one step up");
        let is_epilogue = pops == 16;
        assert_eq!(frame.handler.is_none(), is_epilogue, "with {pops} pops");
        if is_epilogue {
            assert_eq!(found.pc, CodeVa(16));
            assert_eq!(found.get(Register::Rbx), 15);
        }
    }
}

/// Without a distance, the number of `rbp` or `r13` means a place behind the instruction. So this isn't the way back from a frame.
#[test]
fn an_address_in_the_code_is_no_frame() {
    for (frame, code) in [
        (Register::Rbp, [0x48, 0x8d, 0x25, 0, 0, 0, 0, 0xc3]),
        (Register::R13, [0x49, 0x8d, 0x25, 0, 0, 0, 0, 0xc3]),
    ] {
        let steps = [Push(frame), Room(0x20), SetFrame(frame, 0)];
        let mut memory = image_of(&steps, 1, &[0x1100, 0]);
        put(&mut memory, BEGINS + 0x40, &code);
        let mut machine = Machine::called();
        steps.iter().for_each(|step| machine.run(*step));
        let (found, frame) = up(&memory, &machine, BEGINS + 0x40).expect("one step up");
        assert_eq!(found, caller(&steps), "{code:x?}");
        assert!(frame.handler.is_some(), "{code:x?} isn't an epilogue");
    }
}

#[test]
fn a_chain_is_undone_to_its_first_part() {
    let (first, second) = (
        [Push(Register::Rbx), Room(0x40)],
        [Save(Register::Rsi, 0x30)],
    );
    let middle = BEGINS + 0x80;
    let mut memory = image_of(&first, 1, &[0x1100, 0]);
    entry(&mut memory, 0, BEGINS, middle, DATA);
    entry(&mut memory, 1, middle, ENDS, DATA + 0x40);
    data(
        &mut memory,
        DATA + 0x40,
        4,
        &second,
        &[BEGINS, middle, DATA],
    );
    let mut machine = Machine::called();
    first.iter().for_each(|step| machine.run(*step));
    let up = |machine: &Machine, at| {
        up_with(&memory, 2, machine, at, Handles::Exceptions)
            .unwrap_or_else(|why| panic!("no way up through a chain: {why}"))
    };
    // The second part's own prologue hasn't run, and then it has.
    let (found, frame) = up(&machine, middle);
    assert_eq!(
        found,
        caller(&first),
        "wrong registers after the first part"
    );
    assert_eq!(frame.handler, None);
    machine.run(second[0]);
    machine.uses_its_registers();
    let (found, frame) = up(&machine, middle + 4);
    assert_eq!(found, caller(&first), "wrong registers after both parts");
    assert!(frame.handler.is_some());
}
/// The first part has set the frame pointer, and the later one only says that there is one. By then the function may have moved its stack
/// pointer, as with `alloca`.
#[test]
fn a_later_part_counts_from_the_frame_pointer() {
    let first = [Push(Register::Rbp), Room(0x60), SetFrame(Register::Rbp, 2)];
    let second = [Save(Register::Rsi, 0x40)];
    let middle = BEGINS + 0x80;
    let mut memory = image_of(&first, 0, &[]);
    entry(&mut memory, 0, BEGINS, middle, DATA);
    entry(&mut memory, 1, middle, ENDS, DATA + 0x40);
    let more = [BEGINS, middle, DATA];
    data(&mut memory, DATA + 0x40, 4, &second, &more);
    // The field for the frame is the same in both.
    memory[DATA as usize + 0x43] = memory[DATA as usize + 3];
    for lower in [0, 0x40] {
        let mut machine = Machine::called();
        first.iter().for_each(|step| machine.run(*step));
        let established = machine.now.sp();
        // The later part saves its register in the function's room, wherever the stack pointer is.
        let mut saved = machine.clone();
        saved.run(second[0]);
        for (machine, at) in [(machine, middle), (saved, middle + 4)] {
            let mut machine = machine;
            machine.run(Room(lower));
            machine.uses_its_registers();
            let up = up_with(&memory, 2, &machine, at, Handles::Exceptions);
            let (found, frame) = up.expect("one step up");
            let what = format!("{lower:#x} lower, at {at:#x}");
            assert_eq!(frame.established, established, "another frame, {what}");
            assert_eq!(found, caller(&first), "other registers, {what}");
        }
    }
}
#[test]
fn a_chain_without_an_end_is_refused() {
    let mut memory = image_of(&[], 4, &[BEGINS, ENDS, DATA]);
    let machine = Machine::called();
    let why = up(&memory, &machine, BEGINS + 0x80).expect_err("it goes round");
    assert_eq!(why, BadUnwind::Chain);
    // Another version, and codes that nobody has written down.
    memory[DATA as usize] = 3;
    assert_eq!(
        up(&memory, &machine, BEGINS + 0x80),
        Err(BadUnwind::Version)
    );
    for (kind, info) in [(0, 4), (1, 2), (6, 0), (7, 0), (10, 2), (11, 0), (15, 15)] {
        let mut memory = image_of(&[Push(Register::Rbx)], 0, &[]);
        memory[DATA as usize + 5] = kind | info << 4;
        let found = up(&memory, &machine, BEGINS + 0x80);
        assert_eq!(found, Err(BadUnwind::Code), "{kind} {info}");
    }
}
#[test]
fn a_handler_is_there_for_one_purpose_or_both() {
    const CODE: u32 = 0x1100;
    for flags in 0..4 {
        for steps in [
            &[][..],
            &[Push(Register::Rbx)],
            &[Room(0x100), Push(Register::Rbx)],
        ] {
            let memory = image_of(steps, flags, &[CODE, 0x1234]);
            let mut machine = Machine::called();
            steps.iter().for_each(|step| machine.run(*step));
            for (handles, flag) in [(Handles::Exceptions, 1), (Handles::Unwinding, 2)] {
                let found = up_with(&memory, 1, &machine, BEGINS + 0x80, handles);
                let (_, frame) = found.expect("one step up");
                assert_eq!(frame.handler.is_some(), flags & flag != 0);
                if let Some((function, CodeVa(code), Rva(data))) = frame.handler {
                    assert_eq!(function.begins, Rva(BEGINS));
                    assert_eq!(code, BASE + u64::from(CODE));
                    assert_eq!(&memory[data as usize..][..4], bytes_of(&0x1234_u32));
                }
            }
        }
    }
}
/// Its last code is in the last bytes of the image. Only an entry whose flags say that something follows needs more than that.
#[test]
fn unwind_data_may_end_with_the_image() {
    for steps in [&[][..], &[Room(0x100), Push(Register::Rbx)]] {
        let mut memory = image_of(steps, 0, &[]);
        let last = (MEMORY - 4 - codes(steps).len().next_multiple_of(4)) as u32;
        data(&mut memory, last, 0, steps, &[]);
        entry(&mut memory, 0, BEGINS, ENDS, last);
        let mut machine = Machine::called();
        steps.iter().for_each(|step| machine.run(*step));
        let (registers, _) = up(&memory, &machine, BEGINS + 0x80)
            .unwrap_or_else(|why| panic!("nothing has to follow: {why}"));
        assert_eq!(registers, caller(steps));
        // The same bytes, and the flags say that a handler or another entry follows.
        for flags in [1, 4] {
            data(&mut memory, last, flags, steps, &[]);
            let why = up(&memory, &machine, BEGINS + 0x80).expect_err("nothing is there");
            assert!(matches!(why, BadUnwind::Data(_)), "{why}");
        }
    }
}
/// It keeps nothing on the stack, so the return address is on top.
#[test]
fn a_function_without_an_entry() {
    let memory = image_of(&[], 0, &[]);
    let machine = Machine::called();
    for at in [0, BEGINS - 1, ENDS, 0x10_0000] {
        let (found, frame) = up(&memory, &machine, at).expect("one step up");
        assert_eq!(found, caller(&[]));
        assert_eq!((frame.established, frame.handler), (StackVa(SP), None));
    }
}
#[test]
fn every_address_finds_its_function() {
    // Between some of them there is a gap.
    let all: Vec<_> = (0..13)
        .map(|n| (0x1000 + n * 32, 0x1020 + n * 32 - n % 3))
        .collect();
    for count in 0..=all.len() {
        let mut memory = vec![0; MEMORY];
        for (place, (begins, ends)) in (0..).zip(&all) {
            entry(&mut memory, place, *begins, *ends, DATA)
        }
        let len = u32::try_from(count).expect("few");
        let module =
            Module::new(CodeVa(BASE), Image::in_memory(&memory), functions(len)).expect("a list");
        for at in 0xff0..0x1200 {
            let want = all[..count]
                .iter()
                .find(|(from, to)| (*from..*to).contains(&at));
            let found = module.function(Rva(at)).map(|it| (it.begins.0, it.ends.0));
            assert_eq!(found, want.copied(), "{at:#x} of {count}");
        }
    }
}
#[test]
fn a_table_has_a_range_and_a_count() {
    let its = |how_many, from, to| {
        Module::may_be_written(how_many, (GuestVa::new(from), GuestVa::new(to)))
    };
    assert!(its((1, 1), 1, 2) && its((0, 0), 1, 0x1000));
    assert!(!its((1, 1), 0x1000, 0x1000), "without a byte");
    assert!(!its((1, 1), 0x2000, 0x1000) && !its((2, 1), 0x1000, 0x2000));
}
/// A table's range counts, and not how far its functions go. And its memory can go while the table stays.
#[test]
fn a_table_has_only_its_range() {
    let memory = image_of(&[], 0, &[]);
    let whole = memory.len() as u32;
    WRITTEN.replace(memory);
    let looks = |to: u32, at: u32| {
        let ends = |far: u32| GuestVa::new(BASE + u64::from(far));
        let table = FunctionTable::new(ends(LIST), 1, (ends(0), ends(to)));
        let its = Module::written(&table, CodeVa(BASE + u64::from(at)), reads);
        its.map(|its| (its.base(), its.listed(Rva(at)).map(|(at, _)| at)))
    };
    let found = Some((CodeVa(BASE), Some(CodeVa(BASE + u64::from(LIST)))));
    assert_eq!(looks(whole, BEGINS + 0x40), found);
    assert_eq!(looks(BEGINS + 0x41, BEGINS + 0x40), found);
    assert_eq!(
        looks(BEGINS + 0x40, BEGINS + 0x40),
        None,
        "behind the range"
    );
    assert_eq!(looks(whole, BEGINS - 1), None, "before the function");
    WRITTEN.replace(vec![]);
    assert_eq!(looks(whole, BEGINS + 0x40), None, "its list is gone");
}
#[test]
fn a_stack_that_nobody_can_read_is_refused() {
    let steps = with_room(&ALL_KINDS);
    let memory = image_of(&steps, 0, &[]);
    let mut machine = Machine::called();
    steps.iter().for_each(|step| machine.run(*step));
    let all: Vec<_> = machine.stack.keys().copied().collect();
    for at in all {
        let mut machine = machine.clone();
        machine.stack.remove(&at);
        let found = up(&memory, &machine, BEGINS + 0x80);
        assert_eq!(found, Err(BadUnwind::Stack(StackVa(at))));
    }
}
/// `pop rbx`, `pop rbp`, `ret`, and what they undo.
const SHORT: ([Step; 2], [u8; 3]) = (
    [Push(Register::Rbp), Push(Register::Rbx)],
    [0x5b, 0x5d, 0xc3],
);
/// A function that has its epilogue at `epilogue`, and its unwind data at `data_at`.
fn short_one(epilogue: u32, data_at: u32, flags: u8, more: &[u32]) -> (Vec<u8>, Machine) {
    let (steps, last) = SHORT;
    let mut memory = image_of(&steps, 0, &[]);
    entry(&mut memory, 0, epilogue - 0x10, epilogue + 3, data_at);
    data(&mut memory, data_at, flags, &steps, more);
    put(&mut memory, epilogue, &last);
    let mut machine = Machine::called();
    steps.iter().for_each(|step| machine.run(*step));
    machine.uses_its_registers();
    (memory, machine)
}
/// A program that writes code itself may put it right behind what it says of it.
#[test]
fn code_may_be_close_to_its_data() {
    let its_caller = caller(&SHORT.0);
    // One of them, 0x20 away, and all up to where the longest data would end.
    for far in 0x20..0x220 {
        let (memory, machine) = short_one(BEGINS + far, BEGINS, 0, &[]);
        let mut machine = machine;
        for (at, popped) in [Register::Rbx, Register::Rbp].into_iter().enumerate() {
            let at = BEGINS + far + at as u32;
            let (found, _) = up(&memory, &machine, at).expect("one step up");
            assert_eq!(found, its_caller, "another caller {far:#x} behind the data");
            let sp = machine.sp();
            machine.now.set(popped, machine.stack[&sp]);
            machine.now.set(Register::Rsp, sp + 8);
        }
    }
    // The last byte of the data is the first one of the epilogue too: the handler's address ends with it. This is the case that holds the rule that code
    // comes only from the code's copy: since no copy is longer than it has to be, all others above are right without it.
    let handler = 0x5b90_9090;
    let (memory, machine) = short_one(BEGINS + 11, BEGINS, 1, &[handler]);
    let (found, _) = up(&memory, &machine, BEGINS + 11).expect("one step up");
    assert_eq!(found, its_caller, "another caller where both have a byte");
}
thread_local! {
    /// Every place that somebody has read, from `BASE` on.
    static ASKED: RefCell<Vec<u32>> = const { RefCell::new(vec![]) };
}
fn reads_and_notes(at: CodeVa) -> Option<u8> {
    let place = u32::try_from(at.0 - BASE).expect("in the image");
    ASKED.with_borrow_mut(|all| all.push(place));
    reads(at)
}
/// Behind both, a program can have memory that nobody may touch: a guard page would be used up.
#[test]
fn nobody_reads_behind_the_data_or_the_code() {
    let (code, data) = (BEGINS + 0x100, BEGINS);
    // Two codes, and with a handler its address. The last one goes on in an entry that has no codes.
    let first = [BEGINS, BEGINS + 1, DATA];
    for (flags, more, len) in [(0, &[][..], 8), (1, &[0x1100], 12), (4, &first, 20)] {
        let (mut memory, machine) = short_one(code, data, flags, more);
        put(&mut memory, DATA, &[1, 0, 0, 0]);
        WRITTEN.replace(memory);
        let place = |far: u32| GuestVa::new(BASE + u64::from(far));
        let table = FunctionTable::new(place(LIST), 1, (place(0), place(MEMORY as u32)));
        for at in [code, code + 2] {
            let pc = CodeVa(BASE + u64::from(at));
            let module = Module::written(&table, pc, reads_and_notes).expect("a function");
            ASKED.take();
            let mut registers = machine.now.clone();
            registers.pc = pc;
            let steps = &mut Steps::for_a_search();
            let mut read = |StackVa(at)| machine.stack.get(&at).copied();
            let found = module.unwind(&mut registers, Handles::Exceptions, steps, &mut read);
            assert!(found.is_ok(), "no way up from {at:#x}: {found:?}");
            let asked = ASKED.take();
            let (of_code, of_data): (Vec<u32>, Vec<u32>) =
                asked.iter().partition(|at| **at >= code);
            let ends = |all: &[u32]| all.iter().max().map(|last| last + 1);
            assert_eq!(ends(&of_data), Some(data + len), "behind the data");
            assert_eq!(ends(&of_code), Some(code + 3), "behind the function");
        }
    }
}
/// Version 2 says where the epilogues are, and nobody looks at the instructions. `step_edges.json` has what Windows makes of each.
#[test]
fn version_two_says_where_its_epilogues_are() {
    // Pushes `r12` first, so that one of the pops is longer. 0x20 before the end, and at the end.
    let steps = [Push(Register::R12), Push(Register::Rbx), Room(0x28)];
    let its_len = 4;
    let at_the_end: &[[u8; 2]] = &[[its_len, 1 << 4 | 6], [0x20, 6]];
    // Further than one byte can say: 0x120 before it. The last one only fills up.
    let far_away: &[[u8; 2]] = &[[its_len, 6], [0x20, 1 << 4 | 6], [0, 6]];
    let none: &[[u8; 2]] = &[[0, 6], [0, 6]];
    // `add rsp, 0x28`, and three that go on behind it.
    let looks_like_one = [0x48, 0x83, 0xc4, 0x28, 0x5b, 0x41, 0x5c, 0xc3];
    for (epilogues, begins) in [
        (at_the_end, &[ENDS - 4, ENDS - 0x20][..]),
        (far_away, &[ENDS - 0x120]),
        (none, &[]),
        (&[], &[]),
    ] {
        let mut memory = image_of(&steps, 0, &[]);
        let codes = [epilogues.concat(), codes(&steps)].concat();
        let count = u8::try_from(codes.len() / 2).expect("a few");
        put(&mut memory, DATA, &[2, end_of(2), count, 0]);
        put(&mut memory, DATA + 4, &codes);
        put(&mut memory, BEGINS + 0x40, &looks_like_one);
        let mut machine = Machine::called();
        steps.iter().for_each(|step| machine.run(*step));
        // In the body, and also where the instructions look like the end of one, only the whole prologue is undone.
        for at in [BEGINS + 0x20, BEGINS + 0x40, BEGINS + 0x44, ENDS - 0x21] {
            let found = up(&memory, &machine, at).map(|(found, _)| found);
            let its = Ok(caller(&steps));
            assert_eq!(found, its, "nobody has said that {at:#x} is an end");
        }
        for from in begins {
            let mut machine = machine.clone();
            machine.now.set(Register::Rsp, machine.sp() + 0x28);
            // `pop rbx` has one byte, `pop r12` two, and `ret` is the last one.
            for (far, popped) in [
                (0, Some(Register::Rbx)),
                (1, Some(Register::R12)),
                (3, None),
            ] {
                let found = up(&memory, &machine, from + far);
                let found = found.map(|(found, frame)| (found, frame.established));
                let its = Ok((caller(&steps), machine.now.sp()));
                assert_eq!(found, its, "{far} bytes into the end at {from:#x}");
                if let Some(popped) = popped {
                    let sp = machine.sp();
                    machine.now.set(popped, machine.stack[&sp]);
                    machine.now.set(Register::Rsp, sp + 8)
                }
            }
        }
    }
}
/// The place of a function's unwind data can have its lowest bit set. Then it says where another entry is, and that one counts.
#[test]
fn an_entry_can_be_said_elsewhere() {
    let steps = [Push(Register::Rbx), Room(0x28)];
    let mut memory = image_of(&steps, 0, &[]);
    // The second function is said where the first one is.
    entry(&mut memory, 1, ENDS, ENDS + 0x100, LIST | 1);
    let mut machine = Machine::called();
    steps.iter().for_each(|step| machine.run(*step));
    let at = ENDS + 0x40;
    let image = Module::new(CodeVa(BASE), Image::in_memory(&memory), functions(2));
    let image = image.expect("a list").listed(Rva(at));
    let first = Some(CodeVa(BASE + u64::from(LIST)));
    assert_eq!(image.map(|(at, _)| at), first, "the entry that counts");
    let its = written(&memory, 2, at)
        .expect("its function")
        .listed(Rva(at));
    assert_eq!(its, image, "the same in code that it has written");
    let (found, _) = up_with(&memory, 2, &machine, at, Handles::Exceptions).expect("one step up");
    assert_eq!(found, caller(&steps));
}
/// A program can ask for a step out of a function that is in no list.
#[test]
fn a_function_needs_no_list() {
    let (memory, machine) = short_one(BEGINS + 0x40, BEGINS, 0, &[]);
    WRITTEN.replace(memory.clone());
    let list = Module::new(CodeVa(BASE), Image::in_memory(&memory), functions(1)).expect("a list");
    let its = list.function(Rva(BEGINS + 0x40)).expect("a function");
    let module = Module::of_one(CodeVa(BASE), its, reads);
    let mut registers = machine.now.clone();
    registers.pc = CodeVa(BASE + u64::from(BEGINS + 0x40));
    let steps = &mut Steps::for_a_search();
    let mut read = |StackVa(at)| machine.stack.get(&at).copied();
    let frame = module.unwind_in(its, &mut registers, Handles::Exceptions, steps, &mut read);
    assert!(frame.is_ok(), "{frame:?}");
    assert_eq!(registers, caller(&SHORT.0));
}
/// Whatever is in an image, there is an answer, and it doesn't take long.
#[test]
fn each_changed_byte_gets_an_answer() {
    let steps = with_room(&ALL_KINDS);
    let mut memory = image_of(&steps, 3, &[0x1100, 0]);
    let epilogue = BEGINS + 0x40;
    put(
        &mut memory,
        epilogue,
        &[0x48, 0x8d, 0x65, 0, 0x5b, 0x41, 0x5c, 0x5d, 0xc3],
    );
    let mut machine = Machine::called();
    steps.iter().for_each(|step| machine.run(*step));
    let data = 4 + codes(&steps).len() + 12;
    let places = [
        (LIST, 12),
        (DATA, u32::try_from(data).expect("short")),
        (epilogue, 9),
    ];
    let mut answers = [0; 2];
    for at in places.into_iter().flat_map(|(from, len)| from..from + len) {
        let was = memory[at as usize];
        for value in 0..=u8::MAX {
            memory[at as usize] = value;
            let module =
                Module::new(CodeVa(BASE), Image::in_memory(&memory), functions(1)).expect("a list");
            for pc in [0, 6, 0x20, 0x40, 0x44, 0x48, 0x1ff] {
                let mut registers = machine.now.clone();
                registers.pc = CodeVa(BASE + u64::from(BEGINS + pc));
                let mut reads = 0;
                let mut read = |StackVa(at)| {
                    reads += 1;
                    Some(at ^ 0x5555)
                };
                let found = module.unwind(
                    &mut registers,
                    Handles::Exceptions,
                    &mut Steps::for_a_search(),
                    &mut read,
                );
                answers[usize::from(found.is_ok())] += 1;
                let found = found.map(|frame| (registers, frame));
                let mut from = machine.now.clone();
                from.pc = CodeVa(BASE + u64::from(BEGINS + pc));
                let read = |StackVa(at)| Some(at ^ 0x5555);
                is_as_written(&memory, 1, &from, Handles::Exceptions, &found, read);
                assert!(reads < 1 << 14, "it reads the stack {reads} times");
            }
        }
        memory[at as usize] = was
    }
    assert!(answers.iter().all(|some| *some > 0), "{answers:?}");
}
