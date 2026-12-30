//! `RtlCaptureStackBackTrace` on a stack of words that we fill. No function here has unwind data, so each frame is a return address and nothing else. How a frame with more is left is in `unwind.rs`.
use carrick_nt_abi::{FunctionTable, GuestVa};
use carrick_nt_user::{
    CodeVa, Functions, Image, Module, Register, Registers, Rva, StackRange, StackVa, Trace, Wanted,
    traces,
};
use carrick_wire::bytes_of;
use std::cell::RefCell;

const STACK: u64 = 0x10_0000;
/// Return addresses, from the innermost one on.
const CALLS: [u64; 4] = [0x1_0000_1000, 0x1_0000_2000, 0x1_0000_3000, 0x1_0000_4000];
/// What the program gets of this stack, with its first word at `STACK`.
fn traced(words: &[u64], skips: u32, room: u32) -> (Vec<u64>, Trace) {
    traced_with(&[], words, skips, room)
}
fn traced_with<const N: usize>(
    modules: &[Module<'_>; N],
    words: &[u64],
    skips: u32,
    room: u32,
) -> (Vec<u64>, Trace) {
    let mut from = Registers::new(CodeVa(0x7ff0_0000));
    from.set(Register::Rsp, STACK);
    let stack = StackRange {
        from: StackVa(STACK),
        to: StackVa(STACK + 0x1000),
    };
    let mut read = |StackVa(at)| {
        let nth = usize::try_from((at - STACK) / 8).expect("small");
        words.get(nth).copied()
    };
    let mut found = Vec::new();
    let wanted = Wanted { skips, room };
    let its = traces(
        from,
        wanted,
        modules,
        stack,
        &mut read,
        |nth, CodeVa(at)| {
            assert_eq!(usize::from(nth), found.len(), "another place");
            found.push(at)
        },
    );
    assert_eq!(usize::from(its.count), found.len(), "another count");
    (found, its)
}
/// The thread's first function returns to 0.
fn whole() -> Vec<u64> {
    CALLS.into_iter().chain([0, 0x7777]).collect()
}
#[test]
fn a_program_sees_who_has_called_it() {
    let (found, its) = traced(&whole(), 0, 60);
    assert_eq!(found, CALLS);
    let sum = CALLS.iter().fold(0u32, |all, at| {
        all.wrapping_add(u32::try_from(at & 0xffff_ffff).expect("the lower half"))
    });
    assert_eq!(its.sum, sum);
    assert_eq!(
        traced(&whole(), 0, 60).1,
        its,
        "the same way has another sum"
    );
}
#[test]
fn a_program_says_which_part_it_wants() {
    for skips in 0..=5u32 {
        for room in 0..=5u32 {
            let (from, room_for) = (skips as usize, room as usize);
            let expected: Vec<_> = CALLS.into_iter().skip(from).take(room_for).collect();
            let (found, _) = traced(&whole(), skips, room);
            assert_eq!(
                found, expected,
                "without the first {skips}, and room for {room}"
            )
        }
    }
    let (none, its) = traced(&whole(), 1000, 60);
    assert_eq!((none, its), (Vec::new(), Trace::default()));
    assert_eq!(traced(&whole(), u32::MAX, u32::MAX).1, Trace::default());
}
/// Nobody can read there, or the stack leads out of itself. What was found until then counts.
#[test]
fn a_damaged_stack_ends_it() {
    assert_eq!(traced(&CALLS, 0, 60).0, CALLS);
    assert_eq!(traced(&[], 0, 60).0, [0; 0]);
    let full = vec![CALLS[0]; 0x200];
    assert_eq!(traced(&full, 0, u32::MAX).0.len(), full.len());
}
/// This function says that its frame is where `rbp` points, and returns to itself. So its caller has the same frame, again and again.
#[test]
fn a_stack_that_goes_round_ends_it() {
    const BASE: u64 = 0x1_4000_0000;
    const CODE: u32 = 0x1000;
    let mut memory = vec![0; 0x2000];
    let entry: [u32; 3] = [CODE, CODE + 0x40, 0x200];
    memory[0x100..0x10c].copy_from_slice(bytes_of(&entry));
    // Room for a word, and then `rbp` is the stack pointer.
    memory[0x200..0x208].copy_from_slice(&[1, 4, 2, 5, 4, 3, 2, 2]);
    let list = Functions {
        at: Rva(0x100),
        len: 12,
    };
    let module = Module::new(CodeVa(BASE), Image::in_memory(&memory), list).expect("a list");
    let inside = BASE + u64::from(CODE) + 0x20;
    let mut from = Registers::new(CodeVa(inside));
    from.set(Register::Rsp, STACK);
    from.set(Register::Rbp, STACK + 0x10);
    let stack = StackRange {
        from: StackVa(STACK),
        to: StackVa(STACK + 0x1000),
    };
    let wanted = Wanted { skips: 0, room: 60 };
    let its = traces(
        from,
        wanted,
        &[module],
        stack,
        &mut |_| Some(inside),
        |_, CodeVa(at)| assert_eq!(at, inside),
    );
    assert_eq!(its.count, 1, "it went round");
}
thread_local! {
    /// What a program has written itself, from [`WRITTEN`] on: a list with one function, and what is said of it.
    static ITS: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
}
const WRITTEN: u64 = 0x2_0000_0000;
/// Windows says where the code goes on, and nothing of whoever has called that.
#[test]
fn a_program_sees_nobody_behind_its_own_code() {
    let mut memory = vec![0; 0x1000];
    let entry = [0x400u32, 0x800, 0x200].map(u32::to_le);
    memory[0x100..0x10c].copy_from_slice(bytes_of(&entry));
    // Version 1, and nothing that the function has to give back.
    memory[0x200] = 1;
    ITS.replace(memory);
    let far = |far| GuestVa::new(WRITTEN + far);
    let table = FunctionTable::new(far(0x100), 1, (far(0), far(0x1000)));
    let reads = |CodeVa(at)| {
        let at = usize::try_from(at.checked_sub(WRITTEN)?).ok()?;
        ITS.with_borrow(|all| all.get(at).copied())
    };
    let inside = WRITTEN + 0x500;
    let module = Module::written(&table, CodeVa(inside), reads).expect("its function");
    let calls = [CALLS[0], inside, CALLS[1], CALLS[2], 0];
    let (found, _) = traced_with(&[module], &calls, 0, 60);
    assert_eq!(found, calls[..2], "it goes on")
}
