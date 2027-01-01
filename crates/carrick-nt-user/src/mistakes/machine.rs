//! What can go wrong in `machine`, and who notices.
carrick_wire::mistakes! {
    /// `GetProcessMemoryInfo` says what was there at most, and not what is there now.
    AllThatWasThereIsThere => ["carrick-nt-user a_program_hears_what_it_has_of_the_memory" says "what is there"];
    /// Every place has the two letters of the world.
    EveryPlaceIsTheWorld => ["carrick-nt-user nobody_has_said_where_the_user_is" says "another country"];
    /// Half of the memory is in use, and a program hears how much is free instead.
    TheLoadIsWhatIsFree => ["carrick-nt-user a_program_hears_how_much_memory_there_is" says "a quarter is in use"];
    /// The first processor isn't in the list of cores.
    TheFirstProcessorIsNoCore => ["carrick-nt-user each_processor_is_a_core" says "cores"];
    /// A program asks for a language that isn't here, and hears that it's English.
    EverybodySpeaksEnglish => ["carrick-nt-user everybody_speaks_one_language" says "de-DE"];
    /// The name of the language is longer than the room for it, and goes there all the same.
    ALongNameGoesOut => ["carrick-nt-user everybody_speaks_one_language" says "room for 3"];
    /// Whoever may only read from a pipe changes how it waits.
    EveryEndMayChangeItsPipe => ["carrick-nt-user a_pipe_stays_as_it_is" says "the end that only reads"];
}
