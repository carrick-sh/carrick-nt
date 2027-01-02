//! The programs in `programs/`, and what real Windows did with each. `carrick-nt-programs` has the list of them, and how
//! each is made from its source.
use crate::receipt::{compute_sha256, OracleReceipt, User};
pub use carrick_nt_programs::*;
use carrick_wire::wrong;
use std::{fs, path::PathBuf};

/// What a recording is of: a kept program, and what it was told.
#[derive(Clone, Copy, Debug)]
pub struct Recording {
    /// Its file in `tests/oracle/receipts`, without `.json`.
    pub name: &'static str,
    pub kept: Kept,
    pub words: &'static [&'static str],
}
const fn plain(name: &'static str, kept: Kept) -> Recording {
    Recording {
        name,
        kept,
        words: &[],
    }
}
/// A program with a word. It asks for one thing, and may end with it.
const fn ends(name: &'static str, kept: Kept, words: &'static [&'static str]) -> Recording {
    Recording { name, kept, words }
}
/// Every recording that there must be.
pub static RECORDINGS: [Recording; 272] = [
    plain("zones_and_sids", ZONES_AND_SIDS),
    plain("file_links", FILE_LINKS),
    plain("file_locks", FILE_LOCKS),
    plain("full_job", FULL_JOB),
    plain("socket_options", SOCKET_OPTIONS),
    plain("reads_in_line", READS_IN_LINE),
    plain("other_files", OTHER_FILES),
    plain("folder_changes", FOLDER_CHANGES),
    plain("copy_rules", COPY_RULES),
    plain("host_names", HOST_NAMES),
    plain("time_rules", TIME_RULES),
    plain("rename_rules", RENAME_RULES),
    plain("open_rules", OPEN_RULES),
    plain("memory_limits", MEMORY_LIMITS),
    plain("node_again", NODE_AGAIN),
    plain("child_ends", CHILD_ENDS),
    plain("node_pipes", NODE_PIPES),
    plain("start_info", START_INFO),
    plain("socket_meets", SOCKET_MEETS),
    plain("socket_bytes", SOCKET_BYTES),
    plain("socket_ends", SOCKET_ENDS),
    plain("named_pipes_more", NAMED_PIPES_MORE),
    plain("delete_rules", DELETE_RULES),
    plain("pipe_operations", PIPE_OPERATIONS),
    plain("named_pipes", NAMED_PIPES),
    plain("write_rules", WRITE_RULES),
    plain("node_cpus", NODE_CPUS),
    plain("node_names", NODE_NAMES),
    plain("node_more", NODE_MORE),
    plain("node_registry", NODE_REGISTRY),
    plain("adapters", ADAPTERS),
    plain("node_small", NODE_SMALL),
    plain("late_goes", LATE_GOES),
    plain("late_delayed", LATE_DELAYED),
    plain("late_ends", LATE_ENDS),
    plain("late_orders", LATE_ORDERS),
    ends("late_orders-exits", LATE_ORDERS, &["exits"]),
    plain("late_linked", LATE_LINKED),
    plain("late_data", LATE_DATA),
    plain("late_libraries", LATE_LIBRARIES),
    plain("hello_console", HELLO_CONSOLE),
    Recording {
        name: "echo_cmdline_env",
        kept: ECHO_CMDLINE_ENV,
        words: &["arg1", "arg2"],
    },
    plain("start_state", START_STATE),
    plain("wide_exit", WIDE_EXIT),
    plain("returns", RETURNS),
    plain("faults", FAULTS),
    plain("write_edges", WRITE_EDGES),
    plain("write_to_pipes", WRITE_TO_PIPES),
    plain("write_partial", WRITE_PARTIAL),
    plain("exceptions", EXCEPTIONS),
    ends("exceptions-fault", EXCEPTIONS, &["fault"]),
    ends("exceptions-break", EXCEPTIONS, &["break"]),
    ends("exceptions-raise", EXCEPTIONS, &["raise"]),
    ends("exceptions-filter", EXCEPTIONS, &["filter"]),
    ends("exceptions-fastfail", EXCEPTIONS, &["fastfail"]),
    ends("exceptions-terminate", EXCEPTIONS, &["terminate"]),
    plain("exceptions_stack", EXCEPTIONS_STACK),
    ends("exceptions_stack-overflow", EXCEPTIONS_STACK, &["overflow"]),
    plain("handler_rules", HANDLER_RULES),
    ends("handler_rules-final-list", HANDLER_RULES, &["final-list"]),
    ends(
        "handler_rules-final-list-always",
        HANDLER_RULES,
        &["final-list-always"],
    ),
    ends(
        "handler_rules-final-frame-always",
        HANDLER_RULES,
        &["final-frame-always"],
    ),
    ends(
        "handler_rules-final-filter",
        HANDLER_RULES,
        &["final-filter"],
    ),
    ends(
        "handler_rules-final-filter-always",
        HANDLER_RULES,
        &["final-filter-always"],
    ),
    ends("handler_rules-answers-2", HANDLER_RULES, &["answers-2"]),
    ends("handler_rules-answers-3", HANDLER_RULES, &["answers-3"]),
    ends("handler_rules-answers-4", HANDLER_RULES, &["answers-4"]),
    ends(
        "handler_rules-answers-minus-1",
        HANDLER_RULES,
        &["answers-minus-1"],
    ),
    ends("handler_rules-outside", HANDLER_RULES, &["outside"]),
    ends("handler_rules-odd", HANDLER_RULES, &["odd"]),
    ends("handler_rules-segments", HANDLER_RULES, &["segments"]),
    plain("image_rules", IMAGE_RULES),
    plain("memory_rules", MEMORY_RULES),
    plain("waits_many", WAITS_MANY),
    plain("thread_control", THREAD_CONTROL),
    plain("file_rules", FILE_RULES),
    plain("unwinding", UNWINDING),
    plain("left_twice", LEFT_TWICE),
    plain("calls_first", CALLS_FIRST),
    plain("thread_rules", THREAD_RULES),
    Recording {
        name: "thread_rules-alone",
        kept: THREAD_RULES,
        words: &["alone"],
    },
    Recording {
        name: "thread_rules-last",
        kept: THREAD_RULES,
        words: &["last"],
    },
    Recording {
        name: "thread_rules-other-exits",
        kept: THREAD_RULES,
        words: &["other-exits"],
    },
    plain("timer_rules", TIMER_RULES),
    plain("library_names", LIBRARY_NAMES),
    plain("small_answers", SMALL_ANSWERS),
    plain("more_answers", MORE_ANSWERS),
    ends("more_answers-fail-fast", MORE_ANSWERS, &["fail-fast"]),
    ends(
        "more_answers-fail-fast-record",
        MORE_ANSWERS,
        &["fail-fast-record"],
    ),
    plain("pipes_and_words", PIPES_AND_WORDS),
    plain("pipe_rules", PIPE_RULES),
    ends("pipe_rules-close", PIPE_RULES, &["close"]),
    ends("pipe_rules-suspended", PIPE_RULES, &["suspended"]),
    plain("tls_rules", TLS_RULES),
    plain("heap_rules", HEAP_RULES),
    plain("address_waits", ADDRESS_WAITS),
    plain("address_rules", ADDRESS_RULES),
    ends(
        "address_rules-value-nowhere",
        ADDRESS_RULES,
        &["value-nowhere"],
    ),
    ends(
        "address_rules-other-nowhere",
        ADDRESS_RULES,
        &["other-nowhere"],
    ),
    plain("rust_asks", RUST_ASKS),
    plain("text_rules", TEXT_RULES),
    plain("file_opens", FILE_OPENS),
    plain("winsock_start", WINSOCK_START),
    plain("library_numbers", LIBRARY_NUMBERS),
    plain("version_plain", VERSION_PLAIN),
    plain("version_manifest", VERSION_MANIFEST),
    plain("first_calls", FIRST_CALLS),
    plain("section_waits", SECTION_WAITS),
    ends("section_waits-ends", SECTION_WAITS, &["ends"]),
    ends("section_waits-stops", SECTION_WAITS, &["stops"]),
    plain("runtime_calls", RUNTIME_CALLS),
    plain("left_behind", LEFT_BEHIND),
    ends("left_behind-values", LEFT_BEHIND, &["values"]),
    ends("left_behind-lock", LEFT_BEHIND, &["watch", "lock"]),
    ends("left_behind-once", LEFT_BEHIND, &["watch", "once"]),
    ends("left_behind-address", LEFT_BEHIND, &["watch", "address"]),
    plain("left_to_run", LEFT_TO_RUN),
    plain("condition_waits", CONDITION_WAITS),
    plain("slot_frees", SLOT_FREES),
    ends("slot_leaves-caught", SLOT_LEAVES, &["watch", "caught"]),
    ends("slot_exits-returns", SLOT_EXITS, &["returns"]),
    ends("slot_exits-five", SLOT_EXITS, &["five"]),
    ends("slot_exits-zero", SLOT_EXITS, &["zero"]),
    ends("slot_exits-twelve", SLOT_EXITS, &["twelve"]),
    ends("slot_exits-meanwhile", SLOT_EXITS, &["meanwhile"]),
    plain("slot_others", SLOT_OTHERS),
    plain("slot_sets", SLOT_SETS),
    ends("slot_ends-main", SLOT_ENDS, &["main"]),
    ends("slot_ends-other", SLOT_ENDS, &["other"]),
    ends("slot_leaves-itself", SLOT_LEAVES, &["watch", "itself"]),
    ends("slot_leaves-twice", SLOT_LEAVES, &["watch", "twice"]),
    ends("slot_leaves-both", SLOT_LEAVES, &["watch", "both"]),
    ends("slot_leaves-over", SLOT_LEAVES, &["watch", "over"]),
    ends("left_to_run-returns", LEFT_TO_RUN, &["watch"]),
    plain("text_flags", TEXT_FLAGS),
    plain("node_prints", NODE_PRINTS),
    ends("node_prints-gone", NODE_PRINTS, &["gone"]),
    ends("node_prints-pipes", NODE_PRINTS, &["pipes"]),
    ends("node_prints-names", NODE_PRINTS, &["names"]),
    plain("node_reads", NODE_READS),
    ends("node_reads-folder", NODE_READS, &["folder"]),
    ends("node_reads-pipes", NODE_READS, &["pipes"]),
    ends("node_reads-zone", NODE_READS, &["zone"]),
    ends("node_reads-memory", NODE_READS, &["memory"]),
    plain("node_spends", NODE_SPENDS),
    ends("node_spends-title", NODE_SPENDS, &["title"]),
    ends("node_spends-host", NODE_SPENDS, &["host"]),
    ends("node_spends-path", NODE_SPENDS, &["path"]),
    ends("node_spends-depth", NODE_SPENDS, &["depth"]),
    ends("node_spends-elsewhere", NODE_SPENDS, &["elsewhere"]),
    plain("own_code", OWN_CODE),
    ends("own_code-gone", OWN_CODE, &["gone"]),
    ends("own_code-three", OWN_CODE, &["three"]),
    ends("own_code-short", OWN_CODE, &["short"]),
    ends("own_code-empty", OWN_CODE, &["empty"]),
    ends("own_code-within", OWN_CODE, &["within"]),
    ends("own_code-backwards", OWN_CODE, &["backwards"]),
    ends("own_code-odd", OWN_CODE, &["odd"]),
    ends("own_code-many", OWN_CODE, &["many"]),
    ends("own_code-none", OWN_CODE, &["none"]),
    plain("step_edges", STEP_EDGES),
    ends("step_edges-three", STEP_EDGES, &["three"]),
    ends("step_edges-changes", STEP_EDGES, &["changes"]),
    ends("step_edges-jumps", STEP_EDGES, &["jumps"]),
    ends("step_edges-parts", STEP_EDGES, &["parts"]),
    plain("late_wakes", LATE_WAKES),
    ends("late_wakes-failed", LATE_WAKES, &["failed"]),
    ends("late_wakes-denies", LATE_WAKES, &["denies"]),
    ends("late_wakes-leaves", LATE_WAKES, &["leaves"]),
    ends("late_wakes-end", LATE_WAKES, &["end"]),
    plain("null_device", NULL_DEVICE),
    plain("what_follows", WHAT_FOLLOWS),
    ends("what_follows-leaves", WHAT_FOLLOWS, &["leaves"]),
    ends("what_follows-stays", WHAT_FOLLOWS, &["stays"]),
    ends("what_follows-twice", WHAT_FOLLOWS, &["twice"]),
    plain("rust_names", RUST_NAMES),
    plain("folder_lists", FOLDER_LISTS),
    plain("last_words", LAST_WORDS),
    ends("last_words-makes", LAST_WORDS, &["makes"]),
    ends("last_words-twice", LAST_WORDS, &["twice"]),
    plain("end_edges", END_EDGES),
    ends("end_edges-makes", END_EDGES, &["makes"]),
    ends("end_edges-crashes", END_EDGES, &["crashes"]),
    ends("end_edges-terminates", END_EDGES, &["terminates"]),
    ends("end_breaks-fastfail", END_BREAKS, &["fastfail"]),
    ends("end_breaks-heap", END_BREAKS, &["heap"]),
    ends("end_breaks-raise", END_BREAKS, &["raise"]),
    ends("end_breaks-crashes", END_BREAKS, &["crashes"]),
    plain("ends_below", ENDS_BELOW),
    plain("list_fails", LIST_FAILS),
    plain("ends_inside", ENDS_INSIDE),
    ends("ends_inside-begins", ENDS_INSIDE, &["begins"]),
    ends("ends_inside-ends", ENDS_INSIDE, &["ends"]),
    plain("fails_inside", FAILS_INSIDE),
    plain("one_at_a_time", ONE_AT_A_TIME),
    ends("one_at_a_time-exits", ONE_AT_A_TIME, &["exits"]),
    ends("one_at_a_time-forever", ONE_AT_A_TIME, &["forever"]),
    ends("one_at_a_time-suspended", ONE_AT_A_TIME, &["suspended"]),
    ends("one_at_a_time-itself", ONE_AT_A_TIME, &["itself"]),
    ends("one_at_a_time-leaves", ONE_AT_A_TIME, &["leaves"]),
    ends("end_asks-heap", END_ASKS, &["heap"]),
    ends("end_asks-crashes", END_ASKS, &["crashes"]),
    ends("end_asks-caught", END_ASKS, &["caught"]),
    ends("caught_ends-filter", CAUGHT_ENDS, &["filter"]),
    ends("caught_ends-heap", CAUGHT_ENDS, &["heap"]),
    ends("caught_ends-again", CAUGHT_ENDS, &["again"]),
    ends("caught_ends-thread", CAUGHT_ENDS, &["thread"]),
    ends("caught_ends-returns", CAUGHT_ENDS, &["returns"]),
    plain("child_lists", CHILD_LISTS),
    plain("local_blocks", LOCAL_BLOCKS),
    plain("entry_points", ENTRY_POINTS),
    ends("odd_unwinds-nowhere", ODD_UNWINDS, &["nowhere"]),
    ends("odd_unwinds-keeps", ODD_UNWINDS, &["keeps"]),
    ends("odd_unwinds-changes", ODD_UNWINDS, &["changes"]),
    ends("odd_unwinds-takes", ODD_UNWINDS, &["takes"]),
    ends("odd_unwinds-puts", ODD_UNWINDS, &["puts"]),
    ends("odd_unwinds-bad", ODD_UNWINDS, &["bad"]),
    plain("pipe_edges", PIPE_EDGES),
    ends("pipe_edges-freed", PIPE_EDGES, &["freed"]),
    ends("pipe_edges-cancelled", PIPE_EDGES, &["cancelled"]),
    ends("pipe_edges-terminated", PIPE_EDGES, &["terminated"]),
    ends("pipe_edges-readers", PIPE_EDGES, &["readers"]),
    ends("pipe_edges-writers", PIPE_EDGES, &["writers"]),
    plain("pipe_handles", PIPE_HANDLES),
    plain("pipe_cancels", PIPE_CANCELS),
    plain("pipe_stops", PIPE_STOPS),
    plain("pipe_and_end", PIPE_AND_END),
    plain("child_rules", CHILD_RULES),
    plain("start_rules", START_RULES),
    plain("start_files", START_FILES),
    plain("environment_rules", ENVIRONMENT_RULES),
    plain("machine_says", MACHINE_SAYS),
    plain("handler_looks", HANDLER_LOOKS),
    plain("mutex_edges", MUTEX_EDGES),
    plain("last_one", LAST_ONE),
    ends("last_one-another", LAST_ONE, &["another"]),
    ends("last_one-before", LAST_ONE, &["before"]),
    ends("heap_wrong-size-null", HEAP_WRONG, &["size-null"]),
    ends("heap_wrong-size-middle", HEAP_WRONG, &["size-middle"]),
    ends("heap_wrong-again-freed", HEAP_WRONG, &["again-freed"]),
    ends("heap_wrong-again-middle", HEAP_WRONG, &["again-middle"]),
    ends("heap_wrong-long-twice", HEAP_WRONG, &["long-twice"]),
    ends("tls_rules-terminate", TLS_RULES, &["terminate"]),
    ends("tls_rules-returns", TLS_RULES, &["returns"]),
    ends("handler_ends-no-filter", HANDLER_ENDS, &["no-filter"]),
    ends("handler_ends-filter-asks", HANDLER_ENDS, &["filter-asks"]),
    ends("handler_ends-filter-takes", HANDLER_ENDS, &["filter-takes"]),
    ends("handler_ends-nowhere", HANDLER_ENDS, &["nowhere"]),
    ends(
        "handler_ends-raises-when-left",
        HANDLER_ENDS,
        &["raises-when-left"],
    ),
    ends(
        "handler_ends-filter-changes-code",
        HANDLER_ENDS,
        &["filter-changes-code"],
    ),
    ends(
        "handler_ends-frame-changes-code",
        HANDLER_ENDS,
        &["frame-changes-code"],
    ),
    ends(
        "handler_ends-filter-changes-registers",
        HANDLER_ENDS,
        &["filter-changes-registers"],
    ),
    ends("handler_ends-leaves-all", HANDLER_ENDS, &["leaves-all"]),
    ends(
        "handler_ends-leaves-all-alone",
        HANDLER_ENDS,
        &["leaves-all-alone"],
    ),
    plain("thread_stops", THREAD_STOPS),
    plain("memory_pages", MEMORY_PAGES),
    ends("thread_stops-wait", THREAD_STOPS, &["wait"]),
    ends("thread_stops-vectors", THREAD_STOPS, &["vectors"]),
    plain("handler_edges", HANDLER_EDGES),
    ends("handler_edges-list-raises", HANDLER_EDGES, &["list-raises"]),
    ends(
        "handler_edges-filter-raises",
        HANDLER_EDGES,
        &["filter-raises"],
    ),
    ends("handler_edges-instead", HANDLER_EDGES, &["instead"]),
    ends("handler_edges-no-stack", HANDLER_EDGES, &["no-stack"]),
    ends("handler_edges-nowhere", HANDLER_EDGES, &["nowhere"]),
    ends("handler_edges-mxcsr", HANDLER_EDGES, &["mxcsr"]),
    ends(
        "handler_edges-lands-nowhere",
        HANDLER_EDGES,
        &["lands-nowhere"],
    ),
    ends("handler_edges-left-0", HANDLER_EDGES, &["left-0"]),
    ends("handler_edges-left-2", HANDLER_EDGES, &["left-2"]),
    ends("handler_edges-left-3", HANDLER_EDGES, &["left-3"]),
    ends("handler_edges-left-4", HANDLER_EDGES, &["left-4"]),
    plain("completion_port", COMPLETION_PORT),
    plain("completion_port_threads", COMPLETION_PORT_THREADS),
];
/// Programs that a person runs and reads, and why no recording of them can be the same twice.
pub const NEVER_RECORDED: [(Kept, &str); 6] = [
    (
        STARTS_ONE,
        "it starts a file as it's told, and `other_files` has asked Windows about all of that",
    ),
    (
        IMAGE_ENDS,
        "it counts how a race in Windows' own loader ends, and says how long that took",
    ),
    (CLOCK_STEPS, "it measures times"),
    (
        WORDS_MEET,
        "it asks what our own library does with its memory",
    ),
    (
        WAITS_CALLED,
        "it asks our own kernel what `child_ends` has asked Windows already",
    ),
    (LAST_THREAD, "Windows says 0 in most runs, and 5 in some"),
];
/// Programs that the administrator starts on Windows, and why they need that. `ContainerUser` starts all others.
pub const BY_THE_ADMINISTRATOR: [(Kept, &str); 1] = [(
    FILE_LINKS,
    "it makes links by name, and Windows refuses them to `ContainerUser` with error 1314",
)];
/// Who starts a program on Windows, by the name of its file.
pub fn who_starts(file: &str) -> User {
    if BY_THE_ADMINISTRATOR.iter().any(|(its, _)| its.file == file) {
        User::ContainerAdministrator
    } else {
        User::ContainerUser
    }
}
impl Recording {
    pub fn path(&self) -> PathBuf {
        let folder = root().join("tests/oracle/receipts");
        folder.join(self.name).with_extension("json")
    }
    /// Is this what Windows did with the program that we keep, and with these words? Whoever changes a program has to have it
    /// recorded again.
    pub fn check(&self, receipt: &OracleReceipt) -> Result<(), String> {
        let file = self.kept.file;
        let ran = &receipt.metadata;
        if ran.binary_hash_sha256 != self.kept.hash().to_string() && !wrong!(ARecordOfAnotherBuild)
        {
            return Err(format!("{}: Windows ran another {file}", self.name));
        }
        let source = self.kept.source();
        let source = fs::read(&source).map_err(|why| format!("no {}: {why}", source.display()))?;
        if ran.source_hash_sha256 != Some(compute_sha256(&source)) {
            return Err(format!("{}: {file} had another source", self.name));
        }
        let (who, meant) = (ran.oracle_host.who(), who_starts(file));
        if who != meant && !wrong!(AnybodyMayStartIt) {
            return Err(format!("{}: {who} started it, and not {meant}", self.name));
        }
        let told: Vec<_> = [file]
            .into_iter()
            .chain(self.words.iter().copied())
            .collect();
        if receipt.execution.command != told {
            let did = &receipt.execution.command;
            return Err(format!(
                "{}: it ran as {did:?}, and not as {told:?}",
                self.name
            ));
        }
        Ok(())
    }
}
