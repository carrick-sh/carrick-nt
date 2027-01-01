//! What can go wrong in `opening`, and who notices.
carrick_wire::mistakes! {
    /// `NUL` is there, so whoever wants a new one hears that it exists.
    NobodyMakesANewNul => ["carrick-nt-user everybody_may_write_to_the_empty_device" says "0x40000000 1 0x80"];
    /// A program opens `NUL` only to delete it, and its handle can write.
    WhoeverDeletesItWrites => ["carrick-nt-user a_handle_writes_if_it_was_opened_for_that" says "0x10"];
    /// Whoever wants to write to a file gets a handle, and hears only later that it can't.
    AWriterMayOpen => ["carrick-nt-user what_a_program_wants_of_a_file" says "nobody can write"];
    /// A program wants a file for itself, and our `kernel32` tells nobody.
    NobodyHearsOfShares => ["carrick-nt-user a_file_is_shared_as_the_program_says" says "shared with nobody"];
    /// `ReOpenFile` opens a folder.
    AFolderOpensAgain => ["carrick-nt-user copies::a_handle_opens_its_file_again_as_on_windows" says "`a folder: 5, for a backup 5"];
}
