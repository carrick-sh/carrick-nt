//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The linker writes the time into each program, so nobody can make the file again that Windows ran.
    TheClockIsInTheFile => ["carrick-conformance-nt the_kept_programs_are_what_their_sources_make" says "these differ"];
    /// Each folder makes another file of the same source, so only one person can make ours again.
    TheFolderIsInTheFile => ["carrick-conformance-nt another_folder_makes_the_same_files" says "another folder makes others of these"];
    /// Two test runs in one folder copy the sources to the same place, and one takes away what the other builds from.
    TwoMakeTheSameCopy => ["carrick-conformance-nt a_copy_has_one_user" says "somebody else could take it away"];
    /// A program is recorded, and nobody looks whether it says the same each time.
    OneRunIsEnough => ["carrick-conformance-nt a_line_that_differs_once_is_no_rule" says "a line that differs was recorded"];
    /// What a program says on its error output is recorded, and nobody looks whether it's the same each time.
    ErrorOutputIsForgotten => ["carrick-conformance-nt error_output_counts_too" says "a line that differs was recorded"];
    /// Somebody has built a program again, and its recording is of the one before.
    ARecordOfAnotherBuild => ["carrick-conformance-nt a_recording_of_something_else_is_refused" says "a recording of another program passes"];
    /// The answers to all questions may come from GitHub's machine, or nobody says which library it had.
    AnyMachineMayAnswer => ["carrick-conformance-nt each_machine_has_its_questions" says "GitHub's machine was asked about something else"];
    /// A log has fewer runs than there must be, and what it has counts.
    ALogMayLackRuns => ["carrick-conformance-nt a_log_has_all_runs" says "a log without its last run"];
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
    /// Two runs of a program did the same, and one took longer. So it's never recorded.
    ASlowRunIsAnother => ["carrick-conformance-nt runs_that_agree_are_one_recording" says "they agree"];
    /// A thread was cut, and a number may differ that no cut changes.
    ACutExcusesTheRest => ["carrick-conformance-nt beside::tests::a_cut_excuses_nothing_else" says "a cut excuses a fault"];
}
