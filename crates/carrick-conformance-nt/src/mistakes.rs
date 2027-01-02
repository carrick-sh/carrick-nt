//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// A program is recorded, and nobody looks whether it says the same each time.
    OneRunIsEnough => ["carrick-conformance-nt a_line_that_differs_once_is_no_rule" says "a line that differs was recorded"];
    /// What a program says on its error output is recorded, and nobody looks whether it's the same each time.
    ErrorOutputIsForgotten => ["carrick-conformance-nt error_output_counts_too" says "a line that differs was recorded"];
    /// Somebody has built a program again, and its recording is of the one before.
    ARecordOfAnotherBuild => ["carrick-conformance-nt a_recording_of_something_else_is_refused" says "a recording of another program passes"];
    /// Somebody starts a program as the wrong user, and what it was refused, or allowed, is taken for a rule.
    AnybodyMayStartIt => ["carrick-conformance-nt a_recording_says_who_started_it" says "a recording by the wrong user passes"];
    /// Somebody records a program that isn't the one whose hash Git has, and nobody can make it again.
    AnythingIsRecorded => ["carrick-conformance-nt only_a_program_of_the_list_is_recorded" says "a program that nobody knows would be recorded"];
    /// A library of ours offers a function, and what it does is a guess.
    AnExportNobodyAskedFor => ["carrick-conformance-nt every_export_has_its_question" says "Beep in "];
    /// A thread was cut, and then nobody asks why there were so many switches.
    ACutExcusesSwitches => ["carrick-conformance-nt beside::tests::a_cut_excuses_nothing_else" says "a cut excuses a switch without a reason"];
    /// The same for how often a thread slept.
    ACutExcusesSleeps => ["carrick-conformance-nt beside::tests::a_cut_changes_one_yield_and_one_sleep" says "a cut changes two sleeps"];
    /// The same for flushes, if no right came back for one.
    ACutExcusesFlushes => ["carrick-conformance-nt beside::tests::a_cut_excuses_nothing_else" says "a cut excuses a flush"];
    /// The same for rights that come back: more children were first than threads were cut.
    ACutExcusesRights => ["carrick-conformance-nt beside::tests::a_cut_excuses_nothing_else" says "a cut excuses two rights for one cut"];
    /// A kernel cuts threads before their time, and each cut excuses something.
    CutsNeedNoTime => ["carrick-conformance-nt beside::tests::a_cut_excuses_nothing_else" says "a cut excuses more cuts than fit in the time"];
    /// A thread was cut, and any number of yields may be missing.
    ACutExcusesYields => ["carrick-conformance-nt beside::tests::a_cut_changes_one_yield_and_one_sleep" says "a cut takes two yields"];
    /// A CPU refuses one write twice because of an old entry of its own, and the other kernel is said to do more.
    ACpusOldEntryIsWork => ["carrick-conformance-nt beside::tests::a_cpu_may_refuse_a_write_twice" says "the CPU's own old entry"];
    /// Two runs of a program did the same, and one took longer. So it's never recorded.
    ASlowRunIsAnother => ["carrick-conformance-nt runs_that_agree_are_one_recording" says "they agree"];
    /// A thread was cut, and a number may differ that no cut changes.
    ACutExcusesTheRest => ["carrick-conformance-nt beside::tests::a_cut_excuses_nothing_else" says "a cut excuses a fault"];
}
