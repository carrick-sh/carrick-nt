//! What can go wrong in `program_line`, and who notices.
carrick_wire::mistakes! {
    /// A line says `one`, and only a file with just that name will do.
    NobodyAddsAnEnd => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [one]: it ends with 0x11`"];
    /// A line says `one.b`, and `one.b.exe` starts.
    EveryNameGetsAnEnd => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [one.exe]: it ends with 0x11`"];
    /// A line says `.\one`, and nobody looks for `.\one.exe`, because there is a point in it.
    APointInAPathCounts => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [.\\one]: it ends with 0x11`"];
    /// There are `a.exe` and `a b.exe`, and the line `a b.exe` starts the second one.
    TheLongestNameComesFirst => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [a b.exe]: it ends with 0x13`"];
    /// A line begins with a blank, and somebody looks for a file.
    ABlankIsPassedOver => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [ one.exe]: error 87`"];
    /// A name in quotes has the quotes in it.
    AQuoteIsALetter => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [\"one.exe\" x]: it ends with 0x11`"];
    /// A folder has the program's name, and a file in a later place starts.
    AFolderIsPassedOver => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [.\\child]: error 5`"];
    /// The folder in which the caller is comes before the one in which its file lies.
    TheCurrentFolderComesFirst => ["carrick-nt-user each_folder_has_its_turn" says "the one in the folder of the one that starts it"];
    /// A line says `.\found.exe`, and it's looked for in every folder.
    ANameWithAFolderIsSearched => ["carrick-nt-user each_folder_has_its_turn" says "only in the folder of the one that starts it"];
}
