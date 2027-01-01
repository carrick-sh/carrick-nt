//! What can go wrong in `mutexes`, and who notices.
carrick_wire::mistakes! {
    /// A mutex is free, and its gate takes it for one that lets nobody go.
    NobodyHearsOfAFreeMutex => ["carrick-guest-nt mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends" says "I2: somebody waits for what is there"];
    /// Somebody has a mutex, and the next one gets it too.
    TwoHaveAMutex => ["carrick-guest-nt mutexes::tests::only_one_has_a_mutex" says "two have it", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "nobody has its turn any more"];
    /// A thread waits for a mutex that it has already, and that never ends.
    AnOwnerWaitsForItself => ["carrick-guest-nt mutexes::tests::only_one_has_a_mutex" says "its owner waits for itself", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "it waits for itself"];
    /// The count of an owner goes over its top.
    AMutexCountsOn => ["carrick-guest-nt mutexes::tests::a_mutex_counts_only_so_far" says "more often than it can count"];
    /// An owner has ended in the middle of its work, and the next one thinks that all is well.
    NobodyHearsOfALeftMutex => ["carrick-guest-nt mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends" says "they sleep for ever", "carrick-guest-nt mutexes::tests::each_end_of_an_owner_is_told_once" says "each end is told once", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "nobody hears that it was left"];
    /// A thread lets a mutex go that another one has.
    AnybodyLetsItGo => ["carrick-nt threads::mutexes_have_the_rules_of_windows" says "isn't as on Windows"];
    /// A thread has a mutex twice, and lets it go once. Then others get it.
    TheFirstReleaseFreesIt => ["carrick-guest-nt mutexes::tests::only_one_has_a_mutex" says "it had it twice", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "whose turn it is after Leaves"];
    /// A thread gets a mutex, and its list doesn't know that. So nobody gets it after its end.
    AnOwnerForgetsItsMutex => ["carrick-guest-nt mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends" says "they sleep for ever", "carrick-guest-nt mutexes::tests::each_end_of_an_owner_is_told_once" says "somebody sleeps for ever", "carrick-guest-nt mutexes::tests::whoever_ends_a_program_gets_its_turn" says "whose turn it is"];
    /// Somebody makes a mutex and has it at once, but there's no place for the handle. Nobody ever gets it again.
    AMutexWithoutAHandleStays => ["carrick-guest-nt mutexes::tests::a_mutex_without_a_handle_is_free" says "somebody still has it"];
    /// All handles of a mutex are closed, and its name still finds it.
    ANameOutlivesItsHandles => ["carrick-nt threads::mutexes_have_the_rules_of_windows" says "isn't as on Windows"];
    /// The same for a mutex.
    AMutexCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many mutexes fit"];
    /// The same for the name of an object.
    ANameCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many names fit"];
}
