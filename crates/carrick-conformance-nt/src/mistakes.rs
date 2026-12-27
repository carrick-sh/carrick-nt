//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The linker writes the time into each program, so nobody can make the file again that Windows ran.
    TheClockIsInTheFile => ["carrick-conformance-nt the_kept_programs_are_what_their_sources_make" says "these differ"];
    /// A program is recorded, and nobody looks whether it says the same each time.
    OneRunIsEnough => ["carrick-conformance-nt a_line_that_differs_once_is_no_rule" says "a line that differs was recorded"];
    /// What a program says on its error output is recorded, and nobody looks whether it's the same each time.
    ErrorOutputIsForgotten => ["carrick-conformance-nt error_output_counts_too" says "a line that differs was recorded"];
    /// Somebody has built a program again, and its recording is of the one before.
    ARecordOfAnotherBuild => ["carrick-conformance-nt a_recording_of_something_else_is_refused" says "a recording of another program passes"];
    /// A library of ours offers a function, and what it does is a guess.
    AnExportNobodyAskedFor => ["carrick-conformance-nt every_export_has_its_question" says "Beep in "];
}
