//! What can go wrong in `load`, and who notices.
carrick_wire::mistakes! {
    /// The first thread's stack is memory like others, and the program can give it back while it's in use.
    TheFirstStackIsOrdinary => ["carrick-nt a_program_cant_take_a_threads_memory" says "the first thread's stack has gone"];
    /// Nobody can stop a program before all of it is there, however long it is.
    ALongProgramIsDeaf => ["carrick-guest-nt load::tests::a_long_program_can_be_stopped" says "all of it came, and nobody wants it"];
    /// A list has many parts, and nobody else gets a turn while they are looked at.
    AListIsOneStep => ["carrick-guest-nt load::tests::a_long_list_is_more_than_one_step" says "all of it was read, and nobody wants it"];
    /// Others get a turn only between two steps of the same part, and a program may have many short ones.
    AShortPartIsNoStep => ["carrick-guest-nt load::tests::a_short_part_is_a_step_too" says "all of it came, and nobody wants it"];
    /// The same for a part that has no bytes, such as a stack.
    AnEmptyPartIsNoStep => ["carrick-guest-nt load::tests::an_empty_part_is_a_step_too" says "all of it came, and nobody wants it"];
    /// The same for the bytes that come with the launch.
    ItsOwnBytesAreNoStep => ["carrick-guest-nt load::tests::a_launchs_own_bytes_are_steps_too" says "all of it came, and nobody wants it"];
    /// The file ends before the program does. The rest is zeros, and it starts.
    ACutProgramStarts => ["carrick-nt a_program_without_all_of_its_bytes" says "a program that isn't all there"];
    /// Whoever made the image wants each program to have all that it names, and the kernel tells a program that it may lack one function.
    EachProgramMayLackSome => ["carrick-nt a_started_program_lacks_nothing_by_itself" says "StopsTheStart: who may start without it"];
    /// That a file is too short is only noticed once its last bytes are missing, and by then most of the program has its pages.
    ACutIsFoundLate => ["carrick-guest-nt load::tests::a_cut_file_is_refused_first" says "nobody has looked how long the file is"];
    /// The machine stops at a file that can't be read, with all of its programs.
    ADamagedFileIsFatal => ["carrick-nt a_program_whose_file_is_damaged" says "it isn't the only one that ends"];
    /// A program has no page with the time.
    NobodySeesTheClock => ["carrick-nt a_program_reads_the_time_from_a_page" says "there is no page with the time"];
}
