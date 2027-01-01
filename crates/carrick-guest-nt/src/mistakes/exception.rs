//! What can go wrong in `exception`, and who notices.
carrick_wire::mistakes! {
    /// A program that made a mistake ends with 0.
    AFaultHasNoCode => ["carrick-nt a_fault_ends_it_with_its_code" says "it doesn't say what happened"];
    /// A program's stack has no room for what has happened, and the program ends as if that were its mistake.
    ALostStackHidesTheReason => ["carrick-nt without_a_stack_it_ends_with_the_last_code" says "another code"];
    /// A program wants to end with 5, and a mistake in the middle of that gives it another code.
    AMistakeAtTheEndCounts => ["carrick-nt a_program_that_breaks_on_its_way_out_says_so" says "Faulted, 3221225477"];
    /// A program says on its way out that it's broken, and whoever has started it hears of a good end.
    AnEndHidesABrokenProgram => ["carrick-nt a_program_that_breaks_on_its_way_out_says_so" says "whoever has started it hears of a good end"];
}
