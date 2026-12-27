//! `exceptions.exe` and `unwinding.exe` have noted on real Windows who hears of an exception, in which order, and with which flags. Here is a
//! small program with the same frames, and a dispatcher as our `ntdll` will have it. Every exception is searched and every frame is left by
//! the library's code, and all of them have to hear the same.
//!
//! Its stack is real: whoever calls a function puts a frame there. So a handler that raises another exception has all frames of the first
//! one above it, those of the dispatcher too.
use carrick_conformance_nt::{programs::root, receipt::OracleReceipt};
use carrick_nt_user::{
    dispatch, land, Another, Asked, CodeVa, End, Exception, Functions, Handlers, Image, Landing,
    Left, List, Module, Program, Register, Registers, Rva, Says, StackRange, StackVa, Turn,
    Verdict,
};
use carrick_wire::bytes_of;
use std::{
    collections::BTreeMap,
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
    sync::LazyLock,
};

fn recorded(name: &str) -> String {
    let receipt = root().join("tests/oracle/receipts").join(name);
    let receipt = OracleReceipt::from_file(receipt).expect("what Windows did");
    let said = receipt.decode_stdout().expect("its bytes");
    String::from_utf8(said).expect("the program prints a text")
}

/// The functions of the program and of its `ntdll`. Each takes a word more of the stack than the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Runs {
    Main,
    Outer,
    Inner,
    /// It fails, or it raises an exception.
    Fails,
    /// A handler while it runs.
    Hears,
    /// The dispatcher calls handlers from here, in the first pass and in the second one.
    Searches,
    Leaves,
}
use Runs::*;
const ALL: [Runs; 7] = [Main, Outer, Inner, Fails, Hears, Searches, Leaves];
impl Runs {
    /// What the program prints, and `None` for all that aren't one of its two frames.
    fn frame(self) -> Option<u32> {
        match self {
            Outer => Some(1),
            Inner => Some(2),
            Main | Fails | Hears | Searches | Leaves => None,
        }
    }
    fn has_handler(self) -> bool {
        self.frame().is_some() || matches!(self, Searches | Leaves)
    }
    fn begins(self) -> u32 {
        CODE + LONG * self as u32
    }
    fn inside(self) -> CodeVa {
        CodeVa(BASE + u64::from(self.begins() + LONG / 2))
    }
    fn at(CodeVa(at): CodeVa) -> Runs {
        let found = ALL.into_iter().find(|one| {
            let begins = BASE + u64::from(one.begins());
            (begins..begins + u64::from(LONG)).contains(&at)
        });
        found.expect("a place in the program")
    }
}
const BASE: u64 = 0x1_4000_0000;
const LIST: u32 = 0x100;
const DATA: u32 = 0x400;
const CODE: u32 = 0x1000;
const LONG: u32 = 0x40;
/// Where the outer frame goes on, and what it finds in `rax` then.
const LANDS: u64 = BASE + CODE as u64 + LONG as u64 + 0x30;
const RETURNED: u64 = 0x77;

fn module() -> Module<'static> {
    static MEMORY: LazyLock<Vec<u8>> = LazyLock::new(memory);
    let list = Functions {
        at: Rva(LIST),
        len: 12 * ALL.len() as u32,
    };
    Module::new(CodeVa(BASE), Image::in_memory(&MEMORY), list).expect("a list")
}
fn memory() -> Vec<u8> {
    let mut memory = vec![0; 0x2000];
    let mut put = |at: u32, what: &[u8]| {
        let at = at as usize;
        memory[at..at + what.len()].copy_from_slice(what)
    };
    for (index, one) in (0..).zip(ALL) {
        let data = DATA + 0x20 * index;
        put(
            LIST + 12 * index,
            bytes_of(&[one.begins(), one.begins() + LONG, data]),
        );
        // "UNW_FLAG_EHANDLER" and "UNW_FLAG_UHANDLER", a prologue of four bytes, and one code: room of so many words.
        let flags = if one.has_handler() { 3 } else { 0 };
        put(
            data,
            &[1 | flags << 3, 4, 1, 0, 4, 2 | (index as u8) << 4, 0, 0],
        );
        put(data + 8, bytes_of(&one.begins()))
    }
    memory
}

const STACK: u64 = 0x10_0000;
const WORDS: usize = 0x1000;

/// What a handler does beside listening. Each happens once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Listens,
    RaisesWhenAsked,
    RaisesWhenLeft,
    GoesOn,
}

/// The program goes on somewhere else, and whoever still waits for an answer never gets one. So nothing here returns either: it's thrown
/// up to where the scene began.
struct Landed(Registers);
struct Scene {
    stack: Vec<u64>,
    now: Registers,
    /// The exception that they hear of.
    code: u32,
    flags: u32,
    plan: Plan,
    /// The outer frame takes every exception. Otherwise it answers with this.
    outer_says: Option<i32>,
    /// Whom the dispatcher was asking, by its own frame.
    searching: BTreeMap<StackVa, StackVa>,
    leaving: BTreeMap<StackVa, Registers>,
    lists: [Handlers; 2],
    said: Vec<String>,
    /// The same as numbers, as `exceptions.exe` notes them.
    noted: Vec<u32>,
}
impl Scene {
    fn new(plan: Plan) -> Scene {
        let mut now = Registers::new(CodeVa(0));
        now.set(Register::Rsp, STACK + 8 * WORDS as u64);
        let mut scene = Scene {
            stack: vec![0; WORDS],
            now,
            code: 0,
            flags: 0,
            plan,
            outer_says: None,
            searching: BTreeMap::new(),
            leaving: BTreeMap::new(),
            lists: [Handlers::new(), Handlers::new()],
            said: vec![],
            noted: vec![],
        };
        scene.calls(Main);
        scene.calls(Outer);
        scene
    }
    /// A call. The caller's registers come back, for its return.
    fn calls(&mut self, one: Runs) -> Registers {
        let before = self.now.clone();
        let StackVa(sp) = self.now.sp();
        let back = sp - 8;
        self.stack[((back - STACK) / 8) as usize] = self.now.pc.0;
        self.now
            .set(Register::Rsp, back - 8 * (u64::from(one as u32) + 1));
        self.now.pc = one.inside();
        before
    }
    fn range(&self) -> StackRange {
        StackRange {
            from: StackVa(STACK),
            to: StackVa(STACK + 8 * WORDS as u64),
        }
    }
    /// An instruction fails here, or somebody raises an exception.
    fn fails(&mut self, code: u32, flags: u32) -> Verdict {
        let before = self.calls(Fails);
        let was = (self.code, self.flags);
        (self.code, self.flags) = (code, flags);
        let registers = self.now.clone();
        self.calls(Searches);
        let exception = Exception {
            registers: &registers,
            may_go_on: flags & FINAL == 0,
        };
        let verdict = dispatch(exception, &[module()], self.range(), self);
        (self.code, self.flags) = was;
        self.now = before;
        verdict
    }
    /// The outer frame has taken the exception, and says so from its handler.
    fn lands(&mut self, frame: StackVa) -> ! {
        let mut registers = self.now.clone();
        self.calls(Leaves);
        let to = Landing {
            frame,
            at: CodeVa(LANDS),
            value: RETURNED,
        };
        let found = land(&mut registers, to, &[module()], self.range(), self);
        found.expect("a way to the outer frame");
        resume_unwind(Box::new(Landed(registers)))
    }
    /// The handler of both frames. It runs in a frame of its own.
    fn hears(&mut self, who: u32, frame: StackVa, flags: u32) -> Says<'_> {
        let before = self.calls(Hears);
        self.said.push(format!(
            "  frame {who} hears {:#010x} flags {flags:#x}",
            self.code
        ));
        self.noted.extend([3, 0x100 | flags]);
        let leaves = flags & LEAVES != 0;
        let mut answer = FRAME_ASKS_ON;
        let plan = std::mem::replace(&mut self.plan, Plan::Listens);
        match (who, plan, leaves) {
            (2, Plan::RaisesWhenAsked, false) | (2, Plan::RaisesWhenLeft, true) => {
                self.said.push("  frame 2 raises another".into());
                self.fails(SECOND, RAISED);
            }
            (2, Plan::GoesOn, false) => {
                self.said.push("  frame 2 says: go on".into());
                answer = FRAME_GOES_ON
            }
            _ => self.plan = plan,
        }
        if who == 1 && !leaves {
            match self.outer_says {
                Some(says) => answer = says,
                None => {
                    self.said.push("  frame 1 takes it".into());
                    self.lands(frame)
                }
            }
        }
        self.now = before;
        Says::Answer(answer)
    }
}
const RAISED: u32 = 0x80;
const FINAL: u32 = 1;
const LEAVES: u32 = 2;
const FIRST: u32 = 0xe000_0001;
const SECOND: u32 = 0xe000_0002;
const FRAME_GOES_ON: i32 = 0;
const FRAME_ASKS_ON: i32 = 1;
const GOES_ON: i32 = -1;
const ASKS_ON: i32 = 0;
const FILTER: u32 = 4;

impl Program for Scene {
    fn read(&mut self, StackVa(at): StackVa) -> Option<u64> {
        self.stack.get(((at - STACK) / 8) as usize).copied()
    }
    fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
        let [first, later] = &self.lists;
        match list {
            List::First => first.next(after),
            List::Continue => later.next(after),
        }
    }
    fn ask(&mut self, CodeVa(number): CodeVa) -> i32 {
        self.noted.push(number as u32);
        ASKS_ON
    }
    fn ask_frame(&mut self, its: &Asked<'_, '_>) -> Says<'_> {
        match Runs::at(its.at).frame() {
            Some(who) => {
                // A handler of Windows' hears where the frame's caller is.
                let outside = if who == 2 { Outer } else { Main };
                assert_eq!(
                    Runs::at(its.caller.pc),
                    outside,
                    "frame {who} has another caller"
                );
                self.searching.insert(self.now.sp(), its.established);
                let flags = self.flags | its.flags();
                self.hears(who, its.established, flags)
            }
            None if Runs::at(its.at) == Searches => {
                Says::WasAsking(self.searching[&its.established])
            }
            None => Says::WasUnwinding(&self.leaving[&its.established]),
        }
    }
    fn ask_left(&mut self, its: &Left<'_, '_>) -> Says<'_> {
        let runs = Runs::at(its.registers.pc);
        match runs.frame() {
            Some(who) => {
                assert_eq!(
                    its.registers.sp(),
                    its.established,
                    "another frame's registers"
                );
                assert_eq!(its.lands_here, who == 1);
                self.leaving.insert(self.now.sp(), its.registers.clone());
                self.hears(who, its.established, its.flags())
            }
            None if runs == Searches => Says::WasAsking(self.searching[&its.established]),
            None => Says::WasUnwinding(&self.leaving[&its.established]),
        }
    }
    fn ask_filter(&mut self) -> Option<i32> {
        self.noted.push(FILTER);
        Some(GOES_ON)
    }
    fn instead(&mut self, what: Another) {
        assert_eq!(what, Another::MayNotGoOn);
        (self.code, self.flags) = (0xc000_0025, RAISED | FINAL)
    }
}

/// `unwinding.exe`: two frames, and the outer one takes the exception. Its handlers also raise others in the middle of it.
#[test]
fn both_passes_go_as_on_windows() {
    let recorded = recorded("unwinding.json");
    let about_frames = |title: &str| -> Vec<String> {
        let its = recorded.lines().skip_while(|line| *line != title).skip(1);
        let its = its.take_while(|line| line.starts_with(' '));
        its.filter(|line| line.starts_with("  frame "))
            .map(str::to_owned)
            .collect()
    };
    let fault = 0xc000_0005;
    for (title, code, flags, plan) in [
        ("raised, and frame 1 takes it", FIRST, RAISED, Plan::Listens),
        ("a fault, and frame 1 takes it", fault, 0, Plan::Listens),
        (
            "another one while frame 2 is asked",
            FIRST,
            RAISED,
            Plan::RaisesWhenAsked,
        ),
        (
            "another one while frame 2 is unwound",
            FIRST,
            RAISED,
            Plan::RaisesWhenLeft,
        ),
        (
            "frame 2 goes on, and it can't",
            FIRST,
            RAISED | FINAL,
            Plan::GoesOn,
        ),
    ] {
        let expected = about_frames(title);
        assert!(!expected.is_empty(), "no recording of {title:?}");
        let mut scene = Scene::new(plan);
        let outer = scene.now.clone();
        scene.calls(Inner);
        let landed = catch_unwind(AssertUnwindSafe(|| scene.fails(code, flags)));
        assert_eq!(scene.said, expected, "{title}: Windows says something else");
        let landed = landed.expect_err("somebody has taken it");
        let Landed(landed) = *landed.downcast().expect("no other panic");
        assert_eq!(landed.pc, CodeVa(LANDS), "{title}");
        assert_eq!(landed.get(Register::Rax), RETURNED, "{title}");
        assert_eq!(
            landed.sp(),
            outer.sp(),
            "{title}: it goes on in another frame"
        );
    }
}

/// `exceptions.exe`: everybody that a program can have, and it goes on because the filter says so, or a frame.
#[test]
fn everybody_is_asked_in_the_order_of_windows() {
    let recorded = recorded("exceptions.json");
    for (title, frame_says) in [
        ("asked, and the last one goes on: ", FRAME_ASKS_ON),
        ("asked, and the frame goes on: ", FRAME_GOES_ON),
    ] {
        let expected = recorded.lines().find_map(|line| line.strip_prefix(title));
        let expected = expected.expect("this question was asked");
        let mut scene = Scene::new(Plan::Listens);
        scene.outer_says = Some(frame_says);
        let [first, later] = &mut scene.lists;
        for added in [
            first.add(CodeVa(1), End::Front),
            first.add(CodeVa(2), End::Back),
            later.add(CodeVa(5), End::Front),
        ] {
            added.expect("room for it");
        }
        assert_eq!(scene.fails(FIRST, RAISED), Verdict::GoesOn);
        // The program says so when it goes on.
        scene.noted.push(6);
        assert_eq!(
            format!("{:x?}", scene.noted),
            expected,
            "asked in another order"
        );
    }
}
