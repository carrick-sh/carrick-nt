//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The stack pointer is a multiple of 16 at the first instruction, as at the first of a Linux program.
    TheStackIsStraight => ["carrick-nt layout::tests::it_begins_as_if_it_were_called" says "the stack isn't as after a call"];
    /// Each program's stack is as long as the linker makes it by itself, whatever the file says.
    EveryStackIsTheSame => ["carrick-nt layout::tests::a_program_says_how_long_its_stack_is" says "a stack of 0x10000"];
    /// A program's file says that it's longer in memory than one may be, and the host finds room for all of it.
    AnyLengthIsLaidOut => ["carrick-nt layout::tests::a_program_may_have_so_many_bytes" says "one page too many"];
    /// Whatever a program can write, it can run.
    DataMayRun => ["carrick-nt layout::tests::only_code_may_run" says "may run, and has no code"];
    /// Nobody hears that a library doesn't have what the program wants.
    AMissingImportPasses => ["carrick-nt layout::tests::a_missing_import_is_named" says "it has been laid out"];
    /// Nobody has asked for it, and a program starts without a function that it needs.
    TheSwitchIsOnByItself => ["carrick-nt libraries::tests::a_program_can_start_without_some_functions" says "nobody has asked for that"];
    /// A program lacks two functions of one library, and the list has only one of them.
    TheListHidesOne => ["carrick-nt libraries::tests::a_program_can_start_without_some_functions" says "one isn't on the list"];
    /// A program names one library in two ways, and the list has its function twice.
    AnotherSpellingIsAnotherLibrary => ["carrick-nt libraries::tests::each_function_is_there_once" says "it isn't there once"];
    /// A file has very long names, and the program says all of them.
    ALongNameIsSaidWhole => ["carrick-nt layout::tests::last_words_are_short" says "a long name isn't cut"];
    /// A program calls a function that nobody has, and gets a 0.
    AMissingFunctionAnswers0 => ["carrick-nt a_missing_function_ends_the_program" says "it got an answer"];
    /// A name out of somebody's file goes to a terminal as it is, and that does what the name says.
    ANameTalksToTheTerminal => ["carrick-nt libraries::tests::a_name_is_only_a_name" says "it isn't only text"];
    /// A file says that its threads' data begins somewhere where it has nothing.
    ItsDataMayLieAnywhere => ["carrick-nt layout::tests::thread_data_has_to_be_in_the_file" says "its data is somewhere else"];
    /// A thread's data begins between two parts of the file, where nobody can read. The program starts, and ends at once.
    AGapHasItsData => ["carrick-nt layout::tests::thread_data_isnt_in_a_gap" says "nobody can read there"];
    /// The file wants the number of its data in its heads, or between two parts.
    TheHeadsHaveRoom => ["carrick-nt layout::tests::thread_data_isnt_in_a_gap" says "no place for a number"];
    /// A section is taken for the heads because it's called so.
    ANameSaysWhatAPartIs => ["carrick-nt layout::tests::a_part_can_be_called_headers" says "a part was taken for the heads"];
    /// The program looks for its threads' data under a number that its file has there by chance.
    TheFileSaysItsNumber => ["carrick-nt layout::tests::a_threads_own_data_lies_above_its_stack" says "another number"];
    /// The room for a thread's own data comes off its stack.
    TheStackPaysForTheData => ["carrick-nt layout::tests::a_threads_own_data_lies_above_its_stack" says "the stack pays for the data"];
    /// Delay-loaded imports in a program file are ignored without a word.
    DelayImportsAreIgnored => ["carrick-nt layout::tests::delay_imports_are_refused" says "delay imports were ignored"];
    /// A program's own path has a zero in it, or there is none, and it starts all the same.
    AnyPathWillDo => ["carrick-nt layout::tests::what_cant_be_said_is_refused" says "a path that can't be"];
    /// A launch is longer than one may be, and only the machine says so.
    ALongLaunchIsFoundLate => ["carrick-nt layout::tests::a_long_launch_is_refused" says "it has a launch"];
    /// Two files have one name for Windows, and a program finds only the later one.
    TwoFilesHaveOneName => ["carrick-nt folder::tests::a_name_is_there_once" says "is there twice"];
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
    /// Two files have data for each thread, and both find that of the first one.
    AllFilesHaveOneNumber => ["carrick-nt layout::tests::each_file_with_data_has_a_number" says "another number, or another function"];
    /// A file says where the data of each thread has to begin, and nobody listens.
    NobodyAsksWhereItsDataLies => ["carrick-nt layout::tests::each_file_with_data_has_a_number" says "its data lies anywhere"];
    /// A library in Windows' folder counts more than the one that the program has brought along.
    TheSystemComesFirst => ["carrick-nt libraries::tests::a_library_is_looked_for_in_this_order" says "the program's own comes first"];
    /// A program brings a `kernel32.dll` along, and gets that instead of ours.
    AFileTakesThePlaceOfOurs => ["carrick-nt libraries::tests::no_file_takes_the_place_of_ours" says "a file is taken for our kernel32.dll"];
    /// Two libraries name each other, and each is laid out again and again.
    ACircleHasNoEnd => ["carrick-nt libraries::tests::a_circle_has_an_end" says "each is there once"];
    /// Each file is within the limits, and nobody adds them up.
    EachFileHasItsOwnLimit => ["carrick-nt libraries::tests::all_files_have_one_limit" says "one library too many"];
    /// A library names the program, and that is laid out once more.
    TheProgramIsALibraryOfItsOwn => ["carrick-nt libraries::tests::a_library_can_name_the_program" says "it lies there twice"];
    /// The library that is named first begins first, whatever it needs itself.
    WhoeverIsNamedFirstBegins => ["carrick-nt libraries::tests::a_circle_has_an_end" says "each is there once, and in its order"];
    /// The program's own functions hear before its libraries have begun.
    TheProgramHearsFirst => ["carrick-nt libraries_hear_what_they_hear_on_windows" says "Windows says something else"];
    /// A `ucrtbase.dll` beside the program counts.
    ARuntimeBesideItCounts => ["carrick-nt libraries::tests::some_names_mean_another_file" says "is another one"];
    /// Nobody knows the sets that `ucrtbase.dll` stands behind.
    TheRuntimeHasNoSets => ["carrick-nt libraries::tests::some_names_mean_another_file" says "api-ms-win-crt-runtime-l1-1-0.dll is another one"];
    /// A library is only found by its whole name.
    ANameNeedsItsEnding => ["carrick-nt libraries::tests::some_names_mean_another_file" says "UCRTBASE is another one"];
    /// A library says that it can only lie in one place, and lies in another one.
    EveryLibraryCanMove => ["carrick-nt libraries::tests::nothing_is_left_out_without_a_word" says "it can't lie elsewhere"];
    /// A library has no list of relocations and doesn't say so, and lies elsewhere without a word.
    NoListSaysNothing => ["carrick-nt libraries::tests::nothing_is_left_out_without_a_word" says "nobody knows what to change in it"];
    /// A file that is short in memory and long on the drive counts as a short one.
    OnlyMemoryCounts => ["carrick-nt libraries::tests::all_files_have_one_limit" says "too long on the drive"];
    /// A program can write to the list of its images from the first step on.
    TheListCanBeWritten => ["carrick-nt layout::tests::the_list_of_images_is_for_reading" says "it can be written to"];
    /// A library has no path in that list, and a program doesn't find it by one.
    ALibraryHasOnlyItsName => ["carrick-nt layout::tests::the_list_of_images_is_for_reading" says "its path isn't whole"];
    /// The numbers in somebody else's library count as ours, and a program hears that none is right.
    AllNumbersAreOurs => ["carrick-nt layout::tests::the_list_of_images_is_for_reading" says "its numbers are its file's"];
    /// A part of a library should be the same for all processes, and each has one of its own.
    ASharedPartIsAnyPart => ["carrick-nt libraries::tests::nothing_is_left_out_without_a_word" says "everybody has its own"];
    /// A program is told another path than the one where its file is, and looks there for what lies beside it.
    ItLiesAnywhere => ["carrick-nt libraries::tests::a_program_lies_among_its_files" says "it's told another path"];
    /// Empty pages in the middle of a program's file go along with it, however many there are.
    EmptyPagesAreKept => ["carrick-nt layout::stretches::tests::long_runs_of_empty_pages_are_left_out" says "have something"];
    /// A program asks for a library by the name of a set of functions, and nobody knows which one that is.
    NobodyKnowsTheSets => ["carrick-nt layout::tests::a_set_is_a_library" says "a program of Rust's kind doesn't start"];
}
