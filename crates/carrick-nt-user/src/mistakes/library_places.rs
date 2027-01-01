//! What can go wrong in `library_places`, and who notices.
carrick_wire::mistakes! {
    /// A program loads a library by its whole path and says nothing of folders. What that one needs is found beside it, and Windows says that it isn't there.
    ItsOwnFolderAlwaysCounts => ["carrick-nt-user what_a_library_needs_is_looked_for_in_order" says "nothing said of folders"];
    /// `PATH` has a library of that name too, and its one is taken, though another lies where the program is.
    ThePathComesBeforeTheCurrentFolder => ["carrick-nt-user what_a_program_needs_is_looked_for_as_on_windows" says "the one in the"];
    /// A program wants only the library's own folder to be looked at, and what that one needs is found in the current one.
    AFlagForOneFolderMeansAll => ["carrick-nt-user what_a_library_needs_is_looked_for_in_order" says "only beside it"];
}
