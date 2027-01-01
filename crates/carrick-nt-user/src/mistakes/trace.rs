//! What can go wrong in `trace`, and who notices.
carrick_wire::mistakes! {
    /// A program leaves out the first frames of its stack, and gets them.
    NoFrameIsSkipped => ["carrick-nt-user a_program_says_which_part_it_wants" says "without the first 1"];
    /// A frame's caller lies below it, and the way up goes round in a circle until it has taken too many steps.
    ATraceMayGoDown => ["carrick-nt-user a_stack_that_goes_round_ends_it" says "it went round"];
    /// The list of who has called goes on where a program has written code itself. On Windows it ends there.
    ATraceGoesThroughWrittenCode => ["carrick-nt-user a_program_sees_nobody_behind_its_own_code" says "it goes on"];
}
