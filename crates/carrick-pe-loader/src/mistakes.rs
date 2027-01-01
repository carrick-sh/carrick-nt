//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// A program may ask for a place that no program can have, and nobody says so as it starts.
    AProgramLiesAnywhere => ["carrick-pe-loader a_programs_heads_say_what_its_start_says" says "a place that is no multiple of 64 KiB"];
    /// The table of relocations is made into a list, and a file can make that as long as it likes.
    RelocationsAreCollected => ["carrick-pe-loader relocations_need_no_memory" says "a long table asks for more memory"];
    /// A file says that its heads are as long as it likes, and whoever loads it has read only the first 64 KiB.
    HeadsHaveNoLimit => ["carrick-pe-loader heads_have_a_limit" says "heads that nobody has read"];
    /// A file lies in memory, each section in its place, and whoever reads it looks where they are in the file.
    MemoryIsReadLikeAFile => ["carrick-pe-loader a_file_can_be_changed_where_it_lies" says "it isn't the same in its place"];
    /// A place to change lies in the table of these places. Whoever reads the table as he goes reads something else from then on.
    ATableChangesItself => ["carrick-pe-loader a_table_cant_change_itself" says "a place in its own table"];
    /// The functions' addresses are written, and then a place to change hits one of them.
    TheAddressesComeFirst => ["carrick-pe-loader a_file_can_be_changed_where_it_lies" says "it isn't the same in its place"];
    /// How far a program was moved is counted with a sign, and two halves of the address space are further apart than that.
    TheDistanceFits => ["carrick-pe-loader a_program_moves_from_one_half_to_the_other" says "has no answer"];
    /// A section says that its bytes lie behind the end of the file, and nobody looks.
    ASectionGoesPastTheFile => ["carrick-pe-loader a_section_lies_in_the_file" says "a section goes past the end of the file"];
    /// A section begins in the middle of a page, and nobody looks.
    ASectionBeginsAnywhere => ["carrick-pe-loader a_section_begins_with_a_page" says "a section begins 16 bytes behind a page"];
    /// A list of functions that the file cuts off is taken for the whole list.
    AnImportWithoutAnEnd => ["carrick-pe-loader an_import_list_has_an_end" says "a list without an end was read"];
    /// Nobody adds up how long the names of all functions are.
    NamesAreForNothing => ["carrick-pe-loader a_name_counts_as_often_as_it_is_used" says "the reader asks for"];
    /// A program may have more sections than Windows takes.
    AnyNumberOfSections => ["carrick-pe-loader a_program_has_at_most_96_sections" says "a program has 97 sections"];
    /// A function keeps only the first of its names.
    AFunctionHasOneName => ["carrick-pe-loader a_function_may_have_two_names" says "nobody finds the function by the name uno"];
    /// A name for a function that isn't there is left out.
    ANameForNothing => ["carrick-pe-loader a_name_belongs_to_a_function" says "a name for no function was read"];
    /// The loader reads the list of delayed imports, and refuses a file for what is in it.
    TheLoaderReadsDelayedImports => ["carrick-pe-loader nobody_reads_delayed_imports" says "a delayed import has stopped the file"];
    /// Nobody looks whether an entry for delayed imports is whole.
    ADelayedImportInPart => ["carrick-pe-loader a_delayed_import_is_whole" says "a delayed import without a place for the addresses was read"];
    /// The list of callbacks is made into another one, and a file can make that as long as it likes.
    CallbacksAreCollected => ["carrick-pe-loader callbacks_need_no_memory" says "a long list asks for more memory"];
    /// A list of callbacks that the file cuts off is taken for the whole list.
    CallbacksWithoutAnEnd => ["carrick-pe-loader the_callbacks_have_a_place_and_an_end" says "callbacks without an end were read"];
    /// A program asks for `accept` by the number that it has on Windows, and gets `WSAStartup`. A library can send it there too.
    OurNumbersAreWindows => ["carrick-nt layout::tests::a_number_is_the_one_that_windows_has" says "it has been laid out"];
    /// A library lies somewhere else than it wants to, and its data for each thread is looked for where it wanted to be.
    TheDataStaysBehind => ["carrick-pe-loader the_data_of_a_thread_moves_with_its_file" says "it's looked for where the file isn't"];
    /// An exported name may be as long as the file.
    ExportedNamesHaveNoLimit => ["carrick-pe-loader a_list_of_exports_has_limits" says "a name with 1,025 bytes"];
    /// A list of exports may have any number of names.
    AnyNumberOfNames => ["carrick-pe-loader a_list_of_exports_has_limits" says "more names than numbers"];
    /// A list of exports may have any number of functions.
    AnyNumberOfFunctions => ["carrick-pe-loader a_list_of_exports_has_limits" says "the number of functions has no limit"];
    /// A function is sent on in a circle, and the one that wants it hears that it isn't there.
    ACircleIsNothingSpecial => ["carrick-nt libraries::tests::a_function_can_be_sent_on" says "to itself"];
    /// A library sends a function on to a set of functions, and nobody knows that name.
    ASetIsNobodysName => ["carrick-nt libraries::tests::a_function_can_be_sent_on" says "to a set of ours"];
    /// A library's own name has a point, and nobody can be sent on to it from a program's list of imports.
    TheListDividesAtTheFirstPoint => ["carrick-nt libraries::tests::a_function_can_be_sent_on" says "a point in the library's name"];
    /// A library sends a function on to a library that isn't there, and the program hears that this one hasn't got it.
    NobodySaysWhereItWasSent => ["carrick-nt libraries::tests::a_function_can_be_sent_on" says "to one that nobody names"];
    /// Libraries don't count towards the limit on imports.
    OnlyFunctionsCount => ["carrick-pe-loader libraries_count_towards_the_limit_on_imports" says "one library too many"];
    /// Whoever reads a list goes on through the file, and not only to the end of its section.
    AListGoesOnInTheNextSection => ["carrick-pe-loader a_list_ends_with_its_section" says "a list has gone on in the next section"];
    /// A list goes on in the next section, which lies right behind it in memory, and nobody looks there.
    AListEndsWithItsSection => ["carrick-nt each_file_starts_or_is_refused_as_on_windows" says "a list of names fills the page, and a 0 is in the next section"];
    /// The import directory says that its size is 0, and nobody looks at what is there.
    NoSizeIsNoImports => ["carrick-nt each_file_starts_or_is_refused_as_on_windows" says "two libraries, and the directory's size is 0"];
    /// A section says that it has no size, and nobody loads its bytes.
    NoSizeIsNoSection => ["carrick-nt each_file_starts_or_is_refused_as_on_windows" says "a section says that it has no size, and has bytes in the file"];
    /// A place in the heads is moved. Windows refuses such a table.
    ThePlaceIsInTheHeads => ["carrick-pe-loader a_place_in_the_heads_is_refused" says "a place in the heads was moved"];
    /// Zeros behind the last block are taken for the end of the table.
    ZerosEndTheTable => ["carrick-nt each_library_is_as_on_windows" says "an empty block behind the relocations"];
    /// An address that lies on two pages is refused.
    AnAddressEndsWithItsPage => ["carrick-pe-loader an_address_may_lie_on_two_pages" says "a good program"];
    /// The program lies where it wants to, and is refused because its table of relocations is wrong.
    ATableMattersAnyway => ["carrick-nt each_file_starts_or_is_refused_as_on_windows" says "a relocation in the heads"];
    /// A section is only as long as its bytes in the file, and nobody knows of the zeros behind them.
    NoZerosFollow => ["carrick-pe-loader an_empty_list_may_lie_behind_the_files_bytes" says "a legal file was refused"];
    /// Each file is within the limits, and nobody adds them up.
    EachFileHasItsOwnLimit => ["carrick-nt libraries::tests::all_files_have_one_limit" says "one library too many"];
    /// A library says that it can only lie in one place, and lies in another one.
    EveryLibraryCanMove => ["carrick-nt libraries::tests::nothing_is_left_out_without_a_word" says "it can't lie elsewhere"];
    /// A library has no list of relocations and doesn't say so, and lies elsewhere without a word.
    NoListSaysNothing => ["carrick-nt libraries::tests::nothing_is_left_out_without_a_word" says "nobody knows what to change in it"];
    /// A part of a library should be the same for all processes, and each has one of its own.
    ASharedPartIsAnyPart => ["carrick-nt libraries::tests::nothing_is_left_out_without_a_word" says "everybody has its own"];
    /// Nobody knows the sets that `ucrtbase.dll` stands behind.
    TheRuntimeHasNoSets => ["carrick-nt libraries::tests::some_names_mean_another_file" says "api-ms-win-crt-runtime-l1-1-0.dll is another one"];
    /// A library is only found by its whole name.
    ANameNeedsItsEnding => ["carrick-nt libraries::tests::some_names_mean_another_file" says "UCRTBASE is another one"];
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
    /// Whoever measures which bytes of a file the reader looks at forgets the last page of them. So a test leaves out bytes that matter.
    TheLastPageIsForgotten => ["carrick-pe-loader what_is_left_out_changes_no_answer" says "an answer depends on a byte that is left out"];
    /// A library in Windows' folder counts more than the one that the program has brought along.
    TheSystemComesFirst => ["carrick-nt libraries::tests::a_library_is_looked_for_in_this_order" says "the program's own comes first"];
    /// A file that is short in memory and long on the drive counts as a short one.
    OnlyMemoryCounts => ["carrick-nt libraries::tests::all_files_have_one_limit" says "too long on the drive"];
    /// Two libraries name each other, and each is laid out again and again.
    ACircleHasNoEnd => ["carrick-nt libraries::tests::a_circle_has_an_end" says "each is there once"];
    /// A library names the program, and that is laid out once more.
    TheProgramIsALibraryOfItsOwn => ["carrick-nt libraries::tests::a_library_can_name_the_program" says "it lies there twice"];
    /// The library that is named first begins first, whatever it needs itself.
    WhoeverIsNamedFirstBegins => ["carrick-nt libraries::tests::a_circle_has_an_end" says "each is there once, and in its order"];
    /// A program brings a `kernel32.dll` along, and gets that instead of ours.
    AFileTakesThePlaceOfOurs => ["carrick-nt libraries::tests::no_file_takes_the_place_of_ours" says "a file is taken for our kernel32.dll"];
    /// A program asks for a library by the name of a set of functions, and nobody knows which one that is.
    NobodyKnowsTheSets => ["carrick-nt layout::tests::a_set_is_a_library" says "a program of Rust's kind doesn't start"];
    /// A name out of somebody's file goes to a terminal as it is, and that does what the name says.
    ANameTalksToTheTerminal => ["carrick-nt libraries::tests::a_name_is_only_a_name" says "it isn't only text"];
    /// A file has very long names, and the program says all of them.
    ALongNameIsSaidWhole => ["carrick-nt layout::tests::last_words_are_short" says "a long name isn't cut"];
    /// A program names one library in two ways, and the list has its function twice.
    AnotherSpellingIsAnotherLibrary => ["carrick-nt libraries::tests::each_function_is_there_once" says "it isn't there once"];
    /// A program lacks two functions of one library, and the list has only one of them.
    TheListHidesOne => ["carrick-nt libraries::tests::a_program_can_start_without_some_functions" says "one isn't on the list"];
    /// Nobody hears that a library doesn't have what the program wants.
    AMissingImportPasses => ["carrick-nt layout::tests::a_missing_import_is_named" says "it has been laid out"];
    /// A `ucrtbase.dll` beside the program counts.
    ARuntimeBesideItCounts => ["carrick-nt libraries::tests::some_names_mean_another_file" says "is another one"];
}
