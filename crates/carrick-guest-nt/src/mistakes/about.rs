//! What can go wrong in `about`, and who notices.
carrick_wire::mistakes! {
    /// A process and its first thread have the same number.
    AProcessIsItsFirstThread => ["carrick-nt a_program_asks_about_itself" says "the number of its thread"];
    /// A program's random bytes are the same each time.
    RandomIsTheSame => ["carrick-nt random_bytes_never_come_twice" says "16 bytes came twice"];
    /// The end of a pipe that reads can't be told how it waits, and libuv takes that for a pipe that it can't use.
    AReadEndOnlyReads => ["carrick-nt pipes::a_childs_pipes_are_described_as_on_windows" says "what a side says of itself"];
    /// `NtQueryInformationFile` writes what it knows, however little room there is.
    AModeNeedsNoRoom => ["carrick-nt what_a_program_hears_of_a_file" says "too little room"];
    /// The name of a file has no room, and the program doesn't hear that.
    ACutNameLooksWhole => ["carrick-nt starts::a_handle_says_what_libuv_asks" says "it isn't as on Windows"];
    /// Of a file's name only the backslash is there, and behind it a zero.
    ANameIsOnlyABackslash => ["carrick-nt a_file_says_how_its_name_begins" says "how the name of `a` begins"];
    /// Whoever asks for the times of a program that runs hears its own.
    TheAskersTimeIsEverybodys => ["carrick-nt a_running_programs_times_are_its_own" says "it had a CPU for longer than in its whole life"];
    /// The time of a program's own instructions is given as the kernel's, and the other way round.
    TheTwoTimesChangePlaces => ["carrick-nt a_program_hears_who_has_worked" says "the kernel has worked longer than the program"];
    /// The most memory that a program had at once is always 0.
    TheMostIsForgotten => ["carrick-nt a_program_hears_what_it_has_used" says "less than there is now"];
    /// All of the machine's memory is free, however much the program has.
    AllMemoryIsFree => ["carrick-nt a_program_hears_what_it_has_taken" says "all of it is free"];
    /// An input's handle may write too.
    EveryHandleMayWrite => ["carrick-nt answers::a_program_has_what_node_asks" says "it isn't as on Windows"];
    /// A volume says that all of it is free, and nobody can write there.
    AVolumeHasRoom => ["carrick-nt a_volume_is_as_large_as_its_files" says "something is free"];
    /// A program has room for more processors than there are, and hears of so many.
    ThereAreAsManyProcessorsAsRoom => ["carrick-nt answers::a_program_hears_of_each_processor" says "room for one more"];
    /// A program asks what nobody has written yet, and hears that there is no such question.
    WhatIsMissingIsNobodys => ["carrick-nt a_class_of_the_system_has_an_answer_or_a_reason" says "all programs"];
    /// A program has room for a processor and a byte, and that is no mistake.
    APartOfAProcessorIsNoMistake => ["carrick-nt answers::a_program_hears_of_each_processor" says "a byte more"];
    /// Every handle says that it goes along to a new program, whatever its mark is.
    EveryHandleSaysItIsMarked => ["carrick-nt starts::which_handles_are_marked_is_as_on_windows" says "pipe_handles.exe isn't as on Windows"];
}
