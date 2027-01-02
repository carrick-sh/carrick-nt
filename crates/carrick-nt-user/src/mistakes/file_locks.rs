//! What can go wrong in `file_locks`, and who notices.
carrick_wire::mistakes! {
    /// Another handle gets a part that somebody has for himself.
    ASecondHandleGetsIn => ["carrick-nt-user file_locks::tests::parts_meet_as_on_windows" says "beside 10+10 another handle wants 0+11: 33"];
    /// A child has a handle from its parent, and reads and unlocks what only its parent may.
    AChildHasItsParentsLocks => ["carrick-nt-user file_locks::tests::a_lock_is_of_an_open_and_a_program" says "another program with the open"];
    /// Whoever shares a part writes there, and the others read something else than before.
    ASharedPartIsWritten => ["carrick-nt-user file_locks::tests::a_lock_is_of_an_open_and_a_program" says "itself, beside Shared"];
    /// A write goes where somebody else has locked the bytes.
    AWriteAsksForNoLock => ["carrick-nt-user file_locks::tests::a_lock_is_of_an_open_and_a_program" says "beside Shared"];
    /// An unlock of some of the bytes takes the whole lock away.
    HalfAnUnlockIsEnough => ["carrick-nt-user file_locks::tests::an_unlock_names_the_part" says "isn't what was locked"];
    /// Somebody has a part alone and shares it too. The first unlock takes the shared one, and nobody else can share it.
    TheSharedOneGoesFirst => ["carrick-nt-user file_locks::tests::an_unlock_names_the_part" says "the one that is left is shared"];
    /// A program locks a file in a million places, and they count for nobody.
    ALockCountsForNobody => ["carrick-nt-user file_locks::tests::there_is_a_limit_for_a_file_and_for_all" says "one too many"];
}
