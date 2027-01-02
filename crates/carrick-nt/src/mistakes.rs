//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The stack pointer is a multiple of 16 at the first instruction, as at the first of a Linux program.
    TheStackIsStraight => ["carrick-nt layout::tests::it_begins_as_if_it_were_called" says "the stack isn't as after a call"];
    /// A program's file says that it's longer in memory than one may be, and the host finds room for all of it.
    AnyLengthIsLaidOut => ["carrick-nt layout::tests::a_program_may_have_so_many_bytes" says "one page too many"];
    /// Whatever a program can write, it can run.
    DataMayRun => ["carrick-nt layout::tests::only_code_may_run" says "may run, and has no code"];
    /// Nobody has asked for it, and a program starts without a function that it needs.
    TheSwitchIsOnByItself => ["carrick-nt libraries::tests::a_program_can_start_without_some_functions" says "nobody has asked for that"];
    /// Whoever starts the first program lets it start without some functions. It starts another one, and that one doesn't start.
    OnlyTheFirstMayLackSomething => ["carrick-nt a_missing_function_ends_the_program" says "it got an answer"];
    /// A program calls a function that nobody has, and gets a 0.
    AMissingFunctionAnswers0 => ["carrick-nt a_missing_function_ends_the_program" says "it got an answer"];
    /// A program's own path has a zero in it, or there is none, and it starts all the same.
    AnyPathWillDo => ["carrick-nt layout::tests::what_cant_be_said_is_refused" says "a path that can't be"];
    /// A launch is longer than one may be, and only the machine says so.
    ALongLaunchIsFoundLate => ["carrick-nt layout::tests::a_long_launch_is_refused" says "it has a launch"];
    /// Two files have one name for Windows, and a program finds only the later one.
    TwoFilesHaveOneName => ["carrick-nt folder::tests::a_name_is_there_once" says "is there twice"];
    /// The folder in memory takes the place of one that has files.
    AFolderInMemoryHidesFiles => ["carrick-nt folder::tests::the_folder_in_memory_begins_empty" says "somebody has the name"];
    /// Folders are inside each other without an end, and whoever drops them has no stack left.
    FoldersHaveNoDeepestOne => ["carrick-nt folder::tests::a_folder_has_a_deepest_one" says "257 folders"];
    /// Every part of a program has the bytes of the first one.
    EachPartGetsTheFirstBytes => ["carrick-nt a_program_longer_than_a_launch" says "its last bytes"];
    /// Each launch writes the program's bytes into a file of its own. The machine keeps all of them, and has no room for new ones in the end.
    EachLaunchHasItsOwnImage => ["carrick-nt all_launches_of_a_program_share_its_file" says "each launch has a file of its own"];
    /// A program finds its environment in the order in which whoever started it has said it.
    TheEnvironmentHasNoOrder => ["carrick-nt layout::tests::an_environment_is_in_the_order_of_windows" says "its first list"];
    /// What stands in a program's environment is in the file with its bytes too.
    TheEnvironmentLiesInTheFile => ["carrick-nt a_program_with_two_environments" says "the file has more than the program"];
    /// A program has more parts than our kernel reads, and nobody says so.
    NobodyCountsTheParts => ["carrick-nt layout::tests::the_parts_of_all_files_have_a_limit" says "it's told something else"];
    /// Whoever starts a program gives its machine a name, and the program hears the usual one.
    EveryMachineIsCarrick => ["carrick-nt a_program_and_its_child_have_one_name" says "the name that was given"];
    /// One of our own libraries has a name and no folder, and that's what a program hears of it.
    OurLibrariesLieNowhere => ["carrick-nt starts::a_library_has_a_path" says "it isn't as on Windows"];
    /// A program is told another path than the one where its file is, and looks there for what lies beside it.
    ItLiesAnywhere => ["carrick-nt libraries::tests::a_program_lies_among_its_files" says "it's told another path"];
    /// The first program's file is one of its files too, and its bytes are in the image twice.
    TheFirstFileIsThereTwice => ["carrick-nt folder::tests::the_first_programs_file_is_there_once" says "twice"];
    /// Empty pages in the middle of a program's file go along with it, however many there are.
    EmptyPagesAreKept => ["carrick-nt layout::stretches::tests::long_runs_of_empty_pages_are_left_out" says "have something"];
    /// A program should begin in a folder that isn't there, and it starts, and finds nothing.
    NobodyLooksForTheFolder => ["carrick-nt a_folder_that_isnt_there_starts_nothing" says "it can't begin there"];
    /// Whoever starts a program says in which folder, and it begins in `C:\` all the same.
    EachProgramBeginsInTheDrive => ["carrick-nt a_program_begins_where_somebody_says" says "it begins somewhere else"];
}
