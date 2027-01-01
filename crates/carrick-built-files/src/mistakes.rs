//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// A source was changed, or the compiler is another one, and the new file goes with the old hash.
    AnyBuildWillDo => [
        "xtask a_changed_source_needs_a_new_hash" says "a changed source passes with its old hash",
        "xtask what_was_built_can_go_elsewhere" says "a wrong file goes on",
    ];
    /// Whoever checks the list writes it, so no hash is ever wrong.
    TheListFollowsTheBuild => ["xtask a_changed_hash_needs_a_changed_source" says "a changed hash passes with its old source"];
    /// A file lies there from another branch, and everybody takes it for the one that is meant.
    WhateverLiesThereIsRead => [
        "carrick-built-files an_old_file_is_refused" says "a file from another branch was read",
        "carrick-nt an_old_library_stops_the_build" says "a library from another branch gets in",
    ];
    /// Somebody changes the source of a library, and goes on with the old one.
    AnOldLibraryIsStillGood => [
        "carrick-built-files a_source_that_changes_is_named" says "nobody hears that a source is another one",
        "carrick-nt a_changed_source_stops_the_build" says "a library is older than its source",
    ];
    /// Half of the compiler is missing, and each file says so for itself.
    NobodyLooksForTheTarget => ["carrick-built-files a_missing_target_is_named" says "nobody can build for it"];
    /// Somebody's compiler has a wrapper around it, and Cargo makes other names of that, and so other files.
    TheirWrapperGetsIn => ["xtask a_wrapper_changes_nothing" says "with a wrapper it's another file"];
}
