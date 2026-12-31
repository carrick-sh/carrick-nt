//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The linker writes the time into each program, so nobody can make the file again that Windows ran.
    TheClockIsInTheFile => ["carrick-nt-programs another_folder_makes_the_same_files" says "another folder makes others of these"];
    /// Each folder makes another file of the same source, so only one person can make ours again.
    TheFolderIsInTheFile => ["carrick-nt-programs another_folder_makes_the_same_files" says "another folder makes others of these"];
    /// Two test runs in one folder copy the sources to the same place, and one takes away what the other builds from.
    TwoMakeTheSameCopy => ["carrick-nt-programs a_copy_has_one_user" says "somebody else could take it away"];
}
