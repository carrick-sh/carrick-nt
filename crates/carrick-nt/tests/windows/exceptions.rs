//! Faults, exceptions, handlers, unwinding, and the tables for that, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Exceptions, as_recorded, as_recorded_with, differs, recorded,
    spends_as_on_windows, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    ADDRESS_RULES, CALLS_FIRST, EXCEPTIONS, FAULTS, HANDLER_EDGES, HANDLER_ENDS, HANDLER_LOOKS,
    HANDLER_RULES, LEFT_TWICE, MORE_ANSWERS, ODD_UNWINDS, OWN_CODE, STEP_EDGES, THREAD_STOPS,
    UNWINDING,
};
use carrick_nt::{Folder, IfMissing, Parameters, Program};

/// Registers that nobody may count on, and how much of the stack we use before a handler begins.
const HANDLERS_DIFFER: Exceptions = &[
    [
        "    rbx another, r10 the program's, xmm6 another, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the first handler's, xmm6 another, xmm0 the first handler's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the first handler's, xmm6 another, xmm0 the first handler's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the program's, xmm6 another, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx the program's, r10 the program's, xmm6 the program's, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 the program's, xmm0 another\r\n",
    ],
    [
        "    rbx the program's, r10 the program's, xmm6 the program's, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 the program's, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the program's, xmm6 another, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx the program's, r10 the program's, xmm6 the program's, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 the program's, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the first handler's, xmm6 another, xmm0 the first handler's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "  the program has rbx the first handler's, xmm6 the first handler's\r\n",
        "  the program has rbx the program's, xmm6 the first handler's\r\n",
    ],
    [
        "a failed instruction: the first handler 4096, the frame's 8192, a continue handler 4096\r\n",
        "a failed instruction: the first handler 8192, the frame's 8192, a continue handler 8192\r\n",
    ],
    [
        "an exception that is raised: the first handler 2048, the frame's 8192, a continue handler 2048\r\n",
        "an exception that is raised: the first handler 8192, the frame's 8192, a continue handler 8192\r\n",
    ],
];
#[test]
fn a_fault_ends_a_program_as_on_windows() {
    as_recorded(&FAULTS, How::Faulted)
}
/// Each way in which `exceptions.exe` can end. The recording has the words that it was started with.
#[test]
fn an_exception_ends_a_program_as_on_windows() {
    for (word, how) in [
        ("exceptions-fault", How::Faulted),
        ("exceptions-break", How::Faulted),
        ("exceptions-raise", How::Faulted),
        ("exceptions-filter", How::Faulted),
        ("exceptions-fastfail", How::Faulted),
        ("exceptions-terminate", How::Exited),
    ] {
        as_recorded_with(&EXCEPTIONS, word, how)
    }
}
/// What a program hears of each kind of fault, whom it can ask, and how it goes on.
#[test]
fn a_program_handles_exceptions_as_on_windows() {
    as_recorded(&EXCEPTIONS, How::Exited)
}
/// One step up from a frame, both passes, and exceptions inside a handler.
#[test]
fn a_program_leaves_its_frames_as_on_windows() {
    as_recorded(&UNWINDING, How::Exited)
}
/// A frame's handler writes down how far it has come, and an exception comes out of what it does then. When the frame is left once more, the handler
/// finds its word again.
#[test]
fn a_frame_that_is_left_twice_goes_on_as_on_windows() {
    as_recorded(&LEFT_TWICE, How::Exited)
}
/// An unwind calls a function before the frames go. That one says where the program goes on, and an exception may come out of it.
#[test]
fn an_unwind_calls_a_function_first_as_on_windows() {
    as_recorded(&CALLS_FIRST, How::Exited)
}
/// A list that changes while it's asked, registers that a handler changes, and which of them count.
#[test]
fn handlers_have_the_rules_of_windows() {
    as_recorded(&HANDLER_RULES, How::Exited)
}
/// The ways in which `handler_rules.exe` can end: an exception that is final, answers that no handler should give, and stacks without a way up.
#[test]
fn a_handlers_answer_ends_a_program_as_on_windows() {
    for (word, how) in [
        ("handler_rules-final-list", How::Exited),
        ("handler_rules-final-list-always", How::Exited),
        ("handler_rules-final-frame-always", How::Faulted),
        ("handler_rules-final-filter", How::Faulted),
        ("handler_rules-final-filter-always", How::Faulted),
        ("handler_rules-answers-2", How::Faulted),
        ("handler_rules-answers-3", How::Faulted),
        ("handler_rules-answers-4", How::Faulted),
        ("handler_rules-answers-minus-1", How::Faulted),
        ("handler_rules-outside", How::Faulted),
        ("handler_rules-odd", How::Faulted),
        ("handler_rules-segments", How::Exited),
    ] {
        as_recorded_with(&HANDLER_RULES, word, how)
    }
}
/// What a handler begins with, handlers that raise an exception themselves, answers that can't be, and places where no program can go on.
#[test]
fn handlers_have_the_edges_of_windows() {
    for (word, how) in [
        ("handler_edges", How::Exited),
        ("handler_edges-list-raises", How::Exited),
        ("handler_edges-mxcsr", How::Exited),
        ("handler_edges-no-stack", How::Faulted),
        ("handler_edges-filter-raises", How::Faulted),
        ("handler_edges-instead", How::Faulted),
        ("handler_edges-lands-nowhere", How::Faulted),
        ("handler_edges-left-0", How::Faulted),
        ("handler_edges-left-2", How::Faulted),
        ("handler_edges-left-3", How::Exited),
        ("handler_edges-left-4", How::Faulted),
        // Nobody takes the second exception, and each frame hears of the end.
        ("handler_edges-nowhere", How::Faulted),
    ] {
        as_recorded_with(&HANDLER_EDGES, word, how)
    }
}
/// Whoever changes a thread's registers doesn't touch the upper halves of its vector registers. This needs a CPU with AVX, as the recording
/// did, and says so on another one.
#[test]
fn the_upper_halves_stay_as_on_windows() {
    as_recorded_with(&THREAD_STOPS, "thread_stops-vectors", How::Exited)
}
/// Nobody is asked, neither a handler nor the filter.
#[test]
fn nobody_stops_a_program_that_fails_fast() {
    for word in ["more_answers-fail-fast", "more_answers-fail-fast-record"] {
        as_recorded_with(&MORE_ANSWERS, word, How::Faulted)
    }
}
/// An exception that nobody takes: what each frame hears, also if a filter or a frame changes the record, raises another one or leaves all
/// frames, and the end.
#[test]
fn an_exception_that_nobody_takes_goes_the_way_of_windows() {
    for word in [
        "handler_ends-no-filter",
        "handler_ends-filter-asks",
        "handler_ends-filter-takes",
        "handler_ends-filter-changes-code",
        "handler_ends-filter-changes-registers",
        "handler_ends-frame-changes-code",
        "handler_ends-nowhere",
        "handler_ends-raises-when-left",
        "handler_ends-leaves-all",
        "handler_ends-leaves-all-alone",
    ] {
        as_recorded_with(&HANDLER_ENDS, word, How::Faulted)
    }
}
/// A call of address 0 that a frame takes, a frame that changes the record on the way up, and a function that raises an exception of its own before
/// the program lands, or names a place without code.
#[test]
fn an_odd_unwind_goes_as_on_windows() {
    for word in [
        "odd_unwinds-nowhere",
        "odd_unwinds-keeps",
        "odd_unwinds-changes",
        "odd_unwinds-takes",
        "odd_unwinds-puts",
        "odd_unwinds-bad",
    ] {
        as_recorded_with(&ODD_UNWINDS, word, How::Exited)
    }
}
/// What a frame's handler finds of the registers that the first handler changed, and which of them the program has afterwards.
#[test]
fn a_handler_sees_what_it_sees_on_windows() {
    differs(
        &HANDLER_LOOKS,
        "handler_looks",
        ALL_OF_THEM,
        HANDLERS_DIFFER,
    )
}
/// Whoever has no value there gets an exception, and hears of no error.
#[test]
fn a_value_that_isnt_there_is_an_exception() {
    for name in ["address_rules-value-nowhere", "address_rules-other-nowhere"] {
        as_recorded_with(&ADDRESS_RULES, name, How::Faulted)
    }
}
/// How much of the stack is taken before a program's first handler begins. It may be less than on Windows and never more: a program may count on that much
/// room and no more. Go does so on the stacks that it makes itself.
#[test]
fn an_exception_takes_no_more_stack_than_on_windows() {
    const LESS_IS_TAKEN: Exceptions = &[[
        "less than 0x1000 bytes below the failed instruction: true",
        "less than 0x1000 bytes below the failed instruction: false",
    ]];
    spends_as_on_windows("node_spends-depth", LESS_IS_TAKEN)
}
/// Code that a program has written itself, with a table of its functions, as V8 makes it: who is found there, who is asked about an exception, and which ranges can be beside each other.
#[test]
fn a_programs_own_code_has_its_functions() {
    as_recorded(&OWN_CODE, How::Exited);
    for name in [
        "own_code-three",
        "own_code-short",
        "own_code-odd",
        "own_code-none",
    ] {
        as_recorded_with(&OWN_CODE, name, How::Exited)
    }
}
/// Too many functions, and a range without a byte.
#[test]
fn a_table_that_cant_be_ends_the_program() {
    for name in [
        "own_code-empty",
        "own_code-within",
        "own_code-backwards",
        "own_code-many",
    ] {
        as_recorded_with(&OWN_CODE, name, How::Faulted)
    }
}
/// Windows reads the list all the same, and so the program ends with the word `gone`. Here nobody is found.
#[test]
fn a_table_may_stay_without_its_memory() {
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&OWN_CODE, "gone"));
        let says = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = recorded("own_code-gone").execution.stdout_raw;
        let (same, _) = theirs.split_once("  exception").expect("a last line");
        let nobody = "  where it was: entry -1, and it begins at 1\r\n";
        assert_eq!(says, format!("{same}{nobody}"));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// One step up out of each byte of a function, with unwind data of version 1 and 2. A handler that changes the registers with which the program goes on.
/// And whom somebody finds in the later parts of a function.
///
/// The program can jump far too, and nobody has the function for that here. Without that word it never calls it.
#[test]
fn a_step_up_goes_as_on_windows() {
    for name in ["step_edges", "step_edges-changes", "step_edges-parts"] {
        alone(move || {
            let path = format!(r"C:\{}", STEP_EDGES.file);
            let mut files = Folder::default();
            files
                .file(STEP_EDGES.file, STEP_EDGES.read())
                .expect("a name");
            let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
            let program = program.expect("it can start");
            let receipt = recorded(name);
            let told = Parameters {
                path,
                command_line: receipt.execution.command.join(" "),
                ..Parameters::default()
            };
            let machine = machine(1);
            let its = run(&machine, program.launch(&told).expect("it can start"));
            let says = String::from_utf8(its.stdout.bytes).expect("a text");
            assert_eq!(says, receipt.execution.stdout_raw, "{name}");
            assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
            nothing_is_left(machine);
        })
    }
}
