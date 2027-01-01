//! What can go wrong in `keys`, and who notices.
carrick_wire::mistakes! {
    /// A program looks for a key below a handle that is no key, and hears that the key isn't there.
    EverythingIsAParent => ["carrick-nt-user no_key_is_there" says "no parent"];
    /// A program looks for a key without a name, and hears that it isn't there. On Windows it gets the parent.
    TheParentIsntThere => ["carrick-nt-user no_key_is_there" says "the parent itself"];
    /// A program looks for a key where Windows leaves the place for it alone, and finds something else there.
    NoPlaceIsLeftAlone => ["carrick-nt-user some_places_are_left_alone" says "it's left alone"];
    /// The name of a key has no end, and somebody reads all of it.
    ANameIsReadToItsEnd => ["carrick-nt-user a_keys_name_is_read_only_so_far" says "so many letters were read"];
    /// A machine has two processors, and a program finds the key of a third one.
    EveryNumberIsAProcessor => ["carrick-nt-user a_processor_has_a_key" says "nobody's processor"];
    /// `CentralProcessor\\01` is the key of the second processor.
    ZerosBeforeANumberDontCount => ["carrick-nt-user a_processor_has_a_key" says "another name"];
    /// A program opens a key to change it, and nobody says no.
    EverybodyMayChangeAKey => ["carrick-nt-user a_processor_has_a_key" says "to change it"];
    /// A key was opened only to list what is below it, and gives its values all the same.
    EveryKeyMayBeAsked => ["carrick-nt-user a_value_goes_out_whole_or_not_at_all" says "opened only to list"];
    /// A program has a place for a value and doesn't say how long it is, and the value goes there.
    APlaceNeedsNoLength => ["carrick-nt-user a_value_goes_out_whole_or_not_at_all" says "nobody knows how long the place is"];
    /// A value is longer than the room for it, and goes there all the same.
    ALongValueGoesOut => ["carrick-nt-user a_value_goes_out_whole_or_not_at_all" says "a byte too little"];
    /// The speed of a processor comes out a thousand times too high.
    ASpeedIsInThousands => ["carrick-nt-user a_processor_says_how_fast_it_is" says "the counter alone"];
}
