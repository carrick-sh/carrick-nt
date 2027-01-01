//! What can go wrong in `path`, and who notices.
carrick_wire::mistakes! {
    /// Go's `os.Stat` asks for all that there is to know of `NUL`. It hears that there is no such file, and doesn't open it.
    NobodyFindsNul => ["carrick-nt-user the_empty_device_says_little_by_its_name" says "all of it"];
    /// `//./nul` is one more way to say `NUL`, and a program finds nothing there.
    OnlyTheShortNameIsNul => ["carrick-nt-user a_path_has_a_place_or_an_error" says "the empty device"];
    /// A program asks for a file with a name that none can have, and only hears that it isn't there.
    AnyNameIsAName => ["carrick-nt-user a_path_has_a_place_or_an_error" says "no file can be called"];
    /// A program names a space as the folder for a new one, and that one begins in the folder of its maker.
    ASpaceIsAFolder => ["carrick-nt-user a_space_names_no_folder" says "nobody has named one"];
    /// A name of nothing but blanks is the folder that the program is in.
    ABlankIsAName => ["carrick-nt-user a_whole_path_has_no_points" says "blanks are no name"];
    /// `..` doesn't take back the name before it.
    TwoPointsAreSkipped => ["carrick-nt-user a_whole_path_has_no_points" says "the whole path of"];
    /// A program asks for `hello.txt.`, and it's another file than `hello.txt`.
    APointAtTheEndStays => ["carrick-nt-user a_whole_path_has_no_points" says "the whole path of"];
    /// Somebody writes the names of a path as they are, and takes a point for one.
    APointIsAName => ["carrick-nt-user a_path_says_where_its_names_are" says "a point is no name"];
}
