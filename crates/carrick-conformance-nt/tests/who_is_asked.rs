//! `exceptions.exe` and `unwinding.exe` have noted on real Windows who hears of an exception, in which order, and with which flags. Here is a
//! small program with the same frames, and a dispatcher as our `ntdll` will have it. Every exception is searched and every frame is left by
//! the library's code, and all of them have to hear the same.
//!
//! Its stack is real: whoever calls a function puts a frame there. So a handler that raises another exception has all frames of the first
//! one above it, those of the dispatcher too.
use carrick_conformance_nt::{programs::root, receipt::OracleReceipt};
use carrick_nt_abi::exception::ExceptionRecord;
use carrick_nt_user::{
    dispatch, land, leave_all, Another, Asked, CodeVa, Exception, Functions, HowFar, Image,
    Landing, Left, List, Lost, Module, Program, Register, Registers, Rva, Says, StackRange,
    StackVa, Turn, Vector, VectorRegister, Verdict, Way, WHOLE_STACK,
};
use carrick_wire::bytes_of;
use std::{
    collections::BTreeMap,
    ops::Bound,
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
    /// The dispatcher. It calls handlers out of a list itself, and the filter.
    Dispatches,
    /// It calls the handlers of frames from here, in the first pass and in the second one.
    Searches,
    Leaves,
}
use Runs::*;
const ALL: [Runs; 8] = [
    Main, Outer, Inner, Fails, Hears, Dispatches, Searches, Leaves,
];
impl Runs {
    /// What the program prints, and `None` for all that aren't one of its two frames.
    fn frame(self) -> Option<u32> {
        match self {
            Outer => Some(1),
            Inner => Some(2),
            Main | Fails | Hears | Dispatches | Searches | Leaves => None,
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
/// What the inner frame keeps on the stack, in this order, and gives back. `xmm6` is another one.
const KEPT: [Register; 8] = [
    Register::Rbp,
    Register::Rbx,
    Register::Rsi,
    Register::Rdi,
    Register::R12,
    Register::R13,
    Register::R14,
    Register::R15,
];
fn xmm6() -> VectorRegister {
    VectorRegister::new(6).expect("one of sixteen")
}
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
        let data = DATA + 0x40 * index;
        put(
            LIST + 12 * index,
            bytes_of(&[one.begins(), one.begins() + LONG, data]),
        );
        // Room of so many words. It was taken last, so its code comes first.
        let mut codes = vec![[4, 2 | (index as u8) << 4]];
        if one == Inner {
            // `xmm6` lies at the lowest place of this room.
            codes.splice(0..0, [[4, 8 | 6 << 4], [0, 0]]);
            let pushes = KEPT.iter().rev().map(|its| [4, (*its as u8) << 4]);
            codes.extend(pushes)
        }
        let count = codes.len() as u8;
        if codes.len() % 2 == 1 {
            codes.push([0, 0])
        }
        // "UNW_FLAG_EHANDLER" and "UNW_FLAG_UHANDLER", and a prologue of four bytes.
        let flags = if one.has_handler() { 3 } else { 0 };
        put(data, &[1 | flags << 3, 4, count, 0]);
        put(data + 4, codes.as_flattened());
        put(data + 4 + 2 * codes.len() as u32, bytes_of(&one.begins()))
    }
    memory
}

const STACK: u64 = 0x10_0000;
/// The numbers that `unwinding.exe` uses: 0x103 is `rbx` in frame 1.
fn given(who: u32, its: Register) -> u64 {
    let decimal = its as u64 / 10 * 16 + its as u64 % 10;
    u64::from(who) << 8 | decimal
}
const WORDS: usize = 0x1000;

/// What a handler does beside listening. Each happens once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Listens,
    RaisesWhenAsked,
    RaisesWhenLeft,
    GoesOn,
    /// A handler out of the list raises another exception, or the filter does.
    RaisesInTheList,
    RaisesInTheFilter,
    /// While it's left, the inner frame wants to land in the outer one.
    LandsWhenLeft,
}

/// The program goes on somewhere else, and whoever still waits for an answer never gets one. So nothing here returns either: it's thrown
/// up to where the scene began.
struct Landed(Registers);
struct Scene {
    stack: Vec<u64>,
    now: Registers,
    /// What the handlers see of them.
    shown: Registers,
    /// The exception that they hear of.
    code: u32,
    flags: u32,
    plan: Plan,
    /// The outer frame takes every exception. Otherwise it answers with this.
    outer_says: Option<i32>,
    filter_says: i32,
    outer: StackVa,
    /// Nobody has taken the exception, and the program leaves all frames.
    ends: bool,
    /// Whom the dispatcher was asking, by its own frame.
    searching: BTreeMap<StackVa, StackVa>,
    /// And whether that was for the program's end.
    leaving: BTreeMap<StackVa, (Registers, bool)>,
    /// The first ones, and those who hear that it goes on. The turns are their keys.
    lists: [BTreeMap<Turn, CodeVa>; 2],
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
            shown: now.clone(),
            now,
            code: 0,
            flags: 0,
            plan,
            outer_says: None,
            filter_says: GOES_ON,
            outer: StackVa(0),
            ends: false,
            searching: BTreeMap::new(),
            leaving: BTreeMap::new(),
            lists: [BTreeMap::new(), BTreeMap::new()],
            said: vec![],
            noted: vec![],
        };
        scene.calls(Main);
        scene.calls(Outer);
        scene.outer = scene.now.sp();
        scene
    }
    /// A call. The caller's registers come back, for its return.
    fn calls(&mut self, one: Runs) -> Registers {
        let before = self.now.clone();
        let StackVa(sp) = self.now.sp();
        let mut back = sp - 8;
        self.write(back, self.now.pc.0);
        if one == Inner {
            for its in KEPT {
                back -= 8;
                self.write(back, before.get(its))
            }
        }
        let sp = back - 8 * (u64::from(one as u32) + 1);
        if one == Inner {
            let its = before.vector(xmm6());
            self.write(sp, its.low);
            self.write(sp + 8, its.high)
        }
        self.now.set(Register::Rsp, sp);
        self.now.pc = one.inside();
        // Both frames of the program put numbers of their own in all of these.
        if let Some(who) = one.frame() {
            for its in KEPT {
                self.now.set(its, given(who, its))
            }
            let low = u64::from(who) << 8 | 0x16;
            self.now.set_vector(xmm6(), Vector { low, high: !low })
        }
        before
    }
    fn write(&mut self, at: u64, what: u64) {
        self.stack[((at - STACK) / 8) as usize] = what
    }
    fn range(&self) -> StackRange {
        StackRange {
            from: StackVa(STACK),
            to: StackVa(STACK + 8 * WORDS as u64),
        }
    }
    /// An instruction fails here, or somebody raises an exception. If nobody takes it, the program is over.
    fn fails(&mut self, code: u32, flags: u32) -> Verdict {
        let before = self.calls(Fails);
        let was = (self.code, self.flags);
        (self.code, self.flags) = (code, flags);
        let shown = std::mem::replace(&mut self.shown, self.now.clone());
        self.calls(Dispatches);
        let exception = Exception {
            may_go_on: flags & FINAL == 0,
        };
        let mut from = self.now.clone();
        let verdict = dispatch(exception, &mut from, &[module()], self.range(), self);
        if verdict == Verdict::NobodyTookIt {
            self.ends = true;
            assert_eq!(leave_all(from, &[module()], self.range(), self), Ok(()));
            resume_unwind(Box::new(verdict))
        }
        if verdict == Verdict::NobodyTookItAgain {
            resume_unwind(Box::new(verdict))
        }
        (self.code, self.flags) = was;
        self.shown = shown;
        self.now = before;
        verdict
    }
    /// The outer frame has taken the exception, and says so from its handler.
    fn lands(&mut self, frame: StackVa) -> ! {
        let mut registers = self.now.clone();
        self.calls(Dispatches);
        self.ends = false;
        let to = Landing {
            frame,
            at: CodeVa(LANDS),
            value: RETURNED,
        };
        let found = land(
            &mut registers,
            Way::Lands(to),
            &[module()],
            self.range(),
            self,
        );
        found.expect("a way to the outer frame");
        let record = ExceptionRecord {
            code: self.code,
            flags: 0,
            before: 0,
            address: 0,
            count: 0,
            unused: 0,
            arguments: [0; 15],
        };
        to.lands(&record, &mut registers);
        resume_unwind(Box::new(Landed(registers)))
    }
    fn was_leaving(&self, dispatcher: StackVa) -> Says<'_> {
        match &self.leaving[&dispatcher] {
            (there, true) => Says::WasEnding(there, HowFar::default()),
            (there, false) => Says::WasUnwinding(there, HowFar::default()),
        }
    }
    /// The handler of both frames. It runs in a frame of its own.
    fn hears(&mut self, who: u32, frame: StackVa, flags: u32) -> i32 {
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
            (2, Plan::LandsWhenLeft, true) => self.lands(self.outer),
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
        answer
    }
    /// A handler out of the list, or the filter, does it if that is the plan. It says how that has ended.
    fn raises(&mut self, plan: Plan) -> Option<Verdict> {
        (self.plan == plan).then(|| {
            self.plan = Plan::Listens;
            let before = self.calls(Hears);
            let ended = self.fails(SECOND, RAISED);
            self.now = before;
            ended
        })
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
    fn registers(&self) -> Registers {
        self.shown.clone()
    }
    fn read(&mut self, StackVa(at): StackVa) -> Option<u64> {
        self.stack.get(((at - STACK) / 8) as usize).copied()
    }
    fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
        let [first, later] = &self.lists;
        let its = match list {
            List::First => first,
            List::Continue => later,
        };
        let from = after.map_or(Bound::Unbounded, Bound::Excluded);
        let next = its.range((from, Bound::Unbounded)).next();
        next.map(|(turn, handler)| (*turn, *handler))
    }
    fn ask(&mut self, CodeVa(number): CodeVa) -> i32 {
        self.noted.push(number as u32);
        if let Some(ended) = self.raises(Plan::RaisesInTheList) {
            assert_eq!(ended, Verdict::GoesOn)
        }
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
                let before = self.calls(Searches);
                self.searching.insert(self.now.sp(), its.established);
                let flags = self.flags | its.flags();
                let answer = self.hears(who, its.established, flags);
                self.now = before;
                Says::Answer(answer)
            }
            None if Runs::at(its.at) == Searches => {
                Says::WasAsking(self.searching[&its.established])
            }
            None => self.was_leaving(its.established),
        }
    }
    fn ask_left(&mut self, its: &Left<'_, '_>, _: &mut Registers) -> Says<'_> {
        let runs = Runs::at(its.registers.pc);
        match runs.frame() {
            Some(who) => {
                assert_eq!(
                    its.registers.sp(),
                    its.established,
                    "another frame's registers"
                );
                assert_eq!(its.lands_here, who == 1 && !self.ends);
                let before = self.calls(Leaves);
                let ends = its.way == Way::Ends;
                self.leaving
                    .insert(self.now.sp(), (its.registers.clone(), ends));
                let answer = self.hears(who, its.established, its.flags());
                self.now = before;
                Says::Answer(answer)
            }
            None if runs == Searches => Says::WasAsking(self.searching[&its.established]),
            None => self.was_leaving(its.established),
        }
    }
    fn ask_filter(&mut self) -> Option<i32> {
        self.noted.push(FILTER);
        let before = self.calls(Searches);
        self.searching.insert(self.now.sp(), WHOLE_STACK);
        if let Some(ended) = self.raises(Plan::RaisesInTheFilter) {
            // The program is over, and nobody comes back from here.
            resume_unwind(Box::new(ended))
        }
        self.now = before;
        Some(self.filter_says)
    }
    fn instead(&mut self, what: Another, _: &Registers) {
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
    let where_it_goes_on = |title: &str| -> String {
        let its = recorded.lines().skip_while(|line| *line != title);
        let its = its.skip_while(|line| !line.starts_with("  goes on: "));
        its.take(2).collect::<Vec<_>>().join("\n")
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
        let has = |which| landed.get(which);
        let far = landed.sp().0.wrapping_sub(outer.sp().0).cast_signed();
        let says = format!(
            "  goes on: rax {:#x} rbx {:#x} rbp {:#x} rsi {:#x} rdi {:#x} rsp body 1 {far:+#x}\n    \
             r12 {:#x} r13 {:#x} r14 {:#x} r15 {:#x} xmm6 {:#x}",
            has(Register::Rax),
            has(Register::Rbx),
            has(Register::Rbp),
            has(Register::Rsi),
            has(Register::Rdi),
            has(Register::R12),
            has(Register::R13),
            has(Register::R14),
            has(Register::R15),
            landed.vector(xmm6()).low,
        );
        assert_eq!(
            says,
            where_it_goes_on(title),
            "{title}: it goes on with other registers"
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
        first.extend([(Turn::of(1), CodeVa(1)), (Turn::of(2), CodeVa(2))]);
        later.insert(Turn::of(1), CodeVa(5));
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

/// A handler out of the list raises another exception, or the filter does. The first one is new for everybody (`handler_edges-list-raises.json`).
/// While the filter is asked, all frames have been. So the other one is nested for them, and nobody asks the filter again.
#[test]
fn an_exception_inside_a_listed_handler_is_a_new_one() {
    const NEW: u32 = 0x100 | RAISED;
    const NESTED: u32 = NEW | 0x10;
    let all = [1, 3, NEW, 3, NEW, FILTER];
    let second = [&all[..], &[5]].concat();
    let of_the_list = [&all[..1], &second, &all[1..], &[5]].concat();
    let of_the_filter = [&all[..], &[1, 3, NESTED, 3, NESTED, 5]].concat();
    for (plan, verdict, expected) in [
        (Plan::RaisesInTheList, Verdict::GoesOn, of_the_list),
        (
            Plan::RaisesInTheFilter,
            Verdict::Lost(Lost::Nested),
            of_the_filter,
        ),
    ] {
        let mut scene = Scene::new(plan);
        scene.outer_says = Some(FRAME_ASKS_ON);
        let [first, later] = &mut scene.lists;
        first.insert(Turn::of(1), CodeVa(1));
        later.insert(Turn::of(1), CodeVa(5));
        scene.calls(Inner);
        let ended = catch_unwind(AssertUnwindSafe(|| scene.fails(FIRST, RAISED)));
        let ended = ended.unwrap_or_else(|ended| *ended.downcast().expect("no other panic"));
        assert_eq!(scene.noted, expected, "{plan:?}: others were asked");
        assert_eq!(ended, verdict, "{plan:?}");
    }
}

/// Nobody takes an exception. While the program leaves the inner frame, its handler raises another one, and if nobody takes that either, it's over
/// (`handler_ends-raises-when-left.json`). Or it lands in the outer frame after all. Nobody has asked Windows about that.
#[test]
fn a_handler_does_more_than_listen_at_the_end() {
    const NEW: u32 = 0x100 | RAISED;
    const LEFT: u32 = 0x100 | LEAVES;
    let nobody = [3, NEW, 3, NEW, FILTER];
    // The frame that was being left hears that somebody has been there before.
    let again = [3, LEFT | 0x40];
    let raises = [&nobody[..], &[3, LEFT], &nobody].concat();
    let lands = [&nobody[..], &[3, LEFT], &again, &[3, LEFT | 0x20]].concat();
    for (plan, expected) in [(Plan::RaisesWhenLeft, raises), (Plan::LandsWhenLeft, lands)] {
        let mut scene = Scene::new(plan);
        scene.outer_says = Some(FRAME_ASKS_ON);
        scene.filter_says = ASKS_ON;
        scene.calls(Inner);
        let ended = catch_unwind(AssertUnwindSafe(|| scene.fails(FIRST, RAISED)));
        let ended = ended.expect_err("the program is over, or it goes on elsewhere");
        assert_eq!(scene.noted, expected, "{plan:?}: others were asked");
        match plan {
            Plan::LandsWhenLeft => {
                let Landed(landed) = *ended.downcast().expect("it has landed");
                assert_eq!((landed.pc, landed.sp()), (CodeVa(LANDS), scene.outer));
            }
            _ => assert_eq!(ended.downcast_ref(), Some(&Verdict::NobodyTookItAgain)),
        }
    }
}
