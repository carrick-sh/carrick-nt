//! What can go wrong in `file_asked`, and who notices.
carrick_wire::mistakes! {
    /// A handle whose calls wait has no right to wait.
    AnybodyMayWait => ["carrick-nt-user a_wrong_number_is_refused" says "Windows doesn't say `it waits without the right to"];
    /// `CREATE_ALWAYS` takes the mark away from a hidden file that the program doesn't know to be one.
    AHiddenFileIsWrittenOver => ["carrick-nt-user a_mark_has_to_be_said_again" says "a hidden file, read-only"];
    /// New files come everywhere, and not only in the folder in memory.
    NewNamesComeAnywhere => ["carrick-nt-user a_file_changes_only_in_the_folder_in_memory" says "a new one"];
    /// Nobody can change a file yet, and a program gets a handle to write to one.
    AHandleMayChangeAFile => ["carrick-nt-user a_file_changes_only_in_the_folder_in_memory" says "it may change something"];
    /// A name with a star is looked for, and the program hears that it isn't there.
    AStarIsALetter => ["carrick-nt-user a_name_has_no_star_and_no_points" says "a star"];
}
