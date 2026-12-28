//! The lists of handlers, as the kernel keeps them. Who is asked when, and what a program for Windows sees of it, `windows.rs` compares
//! with real Windows.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick_nt_abi::{End, List, NtServiceId, NtStatus, Turn};
use common::*;
use ours::*;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const NO_MORE: NtStatus = NtStatus::STATUS_NO_MORE_ENTRIES;
const NOT_THERE: NtStatus = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
const NONSENSE: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;

fn asks<const N: usize>(service: NtServiceId, of: [u64; N]) -> Asks {
    let mut first = [0; 4];
    first[..N].copy_from_slice(&of);
    Asks {
        number: service.as_u32().into(),
        first,
        ..Asks::default()
    }
}
/// The upper half of a word with 32 bits means nothing.
fn small(word: u32) -> u64 {
    0xdead_beef_0000_0000 | u64::from(word)
}
fn add(list: List, end: End, handler: u64) -> Asks {
    let its = [small(list.as_u32()), small(end.as_u32()), handler];
    asks(NtServiceId::AddsHandler, its)
}
fn remove(list: List, turn: Turn) -> Asks {
    let its = [small(list.as_u32()), turn.handle()];
    asks(NtServiceId::RemovesHandler, its)
}
fn next(list: List, after: Turn) -> Asks {
    let its = [small(list.as_u32()), after.handle()];
    asks(NtServiceId::NextHandler, its)
}
/// What a program has after these calls, each with the status that it should have. If it has another one, `or` says what is wrong.
fn made(or: &str, all: &[(Asks, NtStatus)]) -> Vec<[u64; 2]> {
    let machine = machine(2);
    let asks: Vec<_> = all.iter().map(|(asks, _)| *asks).collect();
    let found = found(&asks, run(&machine, calls(&asks)));
    assert_eq!(found.end, DONE);
    let status = |answer: &u64| NtStatus::from_raw(u32::try_from(*answer).expect("a status"));
    let answers: Vec<_> = found.answers.iter().map(status).collect();
    let expected: Vec<_> = all.iter().map(|(_, status)| *status).collect();
    assert_eq!(answers, expected, "{or}: {:x?}", found.more);
    nothing_is_left(machine);
    found.more
}
const NOBODY: Turn = Turn::NOBODY;
fn back(nth: u32) -> Turn {
    (0..nth).fold(NOBODY, |turn, _| turn.after().expect("few"))
}
fn front(nth: u32) -> Turn {
    (0..nth).fold(NOBODY, |turn, _| turn.before().expect("few"))
}

/// The pages about both functions: "the first handler to be called until a subsequent call" says the same, or the last one.
#[test]
fn handlers_are_asked_in_their_order() {
    alone(|| {
        for list in [List::First, List::Continue] {
            let other = match list {
                List::First => List::Continue,
                List::Continue => List::First,
            };
            let more = made(
                "asked in another order",
                &[
                    (next(list, NOBODY), NO_MORE),
                    (add(list, End::Back, 3), OK),
                    (add(list, End::Front, 2), OK),
                    (add(list, End::Back, 4), OK),
                    (add(list, End::Front, 1), OK),
                    (next(list, NOBODY), OK),
                    (next(list, front(2)), OK),
                    (next(list, front(1)), OK),
                    (next(list, back(1)), OK),
                    (next(list, back(2)), NO_MORE),
                    // The two lists have nothing to do with each other.
                    (next(other, NOBODY), NO_MORE),
                ],
            );
            let asked: Vec<_> = more[5..9].iter().map(|[_, handler]| *handler).collect();
            assert_eq!(asked, [1, 2, 3, 4], "asked in another order");
            let turns: Vec<_> = more[1..5].iter().map(|[turn, _]| Turn::of(*turn)).collect();
            assert_eq!(turns, [back(1), front(1), back(2), front(2)]);
        }
    })
}

/// A handler can take itself out, and put others in, while our `ntdll` has only its turn.
#[test]
fn a_list_may_change_while_it_is_asked() {
    alone(|| {
        let list = List::First;
        let more = made(
            "whose turn is next",
            &[
                (add(list, End::Back, 1), OK),
                (add(list, End::Back, 2), OK),
                (add(list, End::Back, 3), OK),
                (next(list, NOBODY), OK),
                // The one that runs takes itself out, and the next one too. It puts one in at each end.
                (remove(list, back(1)), OK),
                (remove(list, back(1)), NOT_THERE),
                (remove(list, back(2)), OK),
                (add(list, End::Front, 8), OK),
                (add(list, End::Back, 9), OK),
                (next(list, back(1)), OK),
                (next(list, back(3)), OK),
                (next(list, back(4)), NO_MORE),
                // The new one has a turn of its own. Whoever has the old one can't take it out.
                (remove(list, back(2)), NOT_THERE),
                (remove(List::Continue, back(3)), NOT_THERE),
            ],
        );
        let got = [more[3], more[9], more[10]];
        let expected =
            [(1, 1), (3, 3), (4, 9)].map(|(turn, handler)| [back(turn).handle(), handler]);
        assert_eq!(got, expected, "whose turn is next");
    })
}

#[test]
fn a_filter_replaces_the_one_before() {
    alone(|| {
        let set = |to| asks(NtServiceId::SetsFilter, [to]);
        let tell = asks(NtServiceId::TellsFilter, []);
        let more = made(
            "it isn't taken",
            &[
                (tell, OK),
                (set(7), OK),
                (tell, OK),
                (set(0), OK),
                (tell, OK),
            ],
        );
        let filters: Vec<_> = more.iter().map(|[filter, _]| *filter).collect();
        assert_eq!(filters, [0, 0, 7, 7, 0]);
    })
}

/// The kernel gets words. It takes none for a list, or for an end of one, that isn't.
#[test]
fn a_list_that_isnt_there_is_refused() {
    alone(|| {
        let bad = [
            asks(NtServiceId::AddsHandler, [2, 0, 1]),
            asks(NtServiceId::AddsHandler, [0, 2, 1]),
            asks(NtServiceId::RemovesHandler, [2, 1]),
            asks(NtServiceId::NextHandler, [u64::MAX, 0]),
        ];
        made("it's taken", &bad.map(|asks| (asks, NONSENSE)));
        // No turn comes after the highest one.
        let last = asks(NtServiceId::NextHandler, [0, i64::MAX as u64]);
        made(
            "whose turn is next",
            &[(add(List::First, End::Back, 1), OK), (last, NO_MORE)],
        );
    })
}

/// Both lists get their first handler here, and each has a turn of its own.
#[test]
fn a_handle_belongs_to_one_list() {
    alone(|| {
        let [first, later] = [List::First, List::Continue];
        made(
            "it was in the other list",
            &[
                (add(first, End::Back, 1), OK),
                (add(later, End::Back, 2), OK),
                (remove(later, back(1)), NOT_THERE),
                (remove(first, back(2)), NOT_THERE),
                (remove(first, back(1)), OK),
                (remove(later, back(2)), OK),
            ],
        );
    })
}

// It puts handlers into both lists until they are full. A list that is full says `STATUS_INSUFFICIENT_RESOURCES`. If none ever says it, the
// program stops at 9,000. Whenever one is full, it takes out the one that came last and puts in another. There has to be room for that, and
// for no second one. It ends with how many there are, or with 1 if there was no room, or with 2 if there was too much.
code!(
    fills_both,
    "xor ebx, ebx",
    "xor r12d, r12d",
    "2: call 5f",
    "jnz 3f",
    "mov r13, rdx",
    "inc ebx",
    "cmp ebx, 9000",
    "jb 2b",
    "3: cmp eax, 0xc000009a",
    "jne 4f",
    "mov r10d, r12d",
    "mov rdx, r13",
    "mov eax, 7",
    "syscall",
    "call 5f",
    "mov ecx, 1",
    "cmovnz ebx, ecx",
    "jnz 4f",
    "call 5f",
    "mov ecx, 2",
    "cmovz ebx, ecx",
    "jz 4f",
    "inc r12d",
    "cmp r12d, 2",
    "jb 2b",
    "4: mov r10, -1",
    "mov edx, ebx",
    "mov eax, 1",
    "syscall",
    "ud2",
    // One more for the list that `r12` says.
    "5: mov r10d, r12d",
    "xor edx, edx",
    "mov r8d, 1",
    "mov eax, 6",
    "syscall",
    "test eax, eax",
    "ret",
);
#[test]
fn a_list_has_a_limit() {
    alone(|| {
        let machine = machine(2);
        let output = run(&machine, program(fills_both(), DATA, THREAD, &[]));
        assert_eq!(output.end.how, carrick::How::Exited);
        assert_ne!(output.end.code, 1, "the place of one that has gone");
        assert_eq!(output.end.code, 2 * 4096, "more than there is room for");
        nothing_is_left(machine);
    })
}
