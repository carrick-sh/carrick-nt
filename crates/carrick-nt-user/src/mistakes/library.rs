//! What can go wrong in `library`, and who notices.
carrick_wire::mistakes! {
    /// A library is asked for without `.dll`, and nobody finds it.
    EveryNameIsWhole => ["carrick-nt-user a_library_has_two_names" says "it's called some, too"];
    /// A program asks for a library in one folder, and gets one with the same name from another.
    OnlyTheNameCounts => ["carrick-nt-user a_library_has_two_names" says "it isn't in this folder"];
    /// A program looks up what is only for our own libraries.
    OurOwnFunctionsAreFound => ["carrick-nt-user a_function_has_its_exact_name" says "it's only for ourselves"];
    /// A function lives in another library, and the program jumps to the name of that.
    ATextIsAFunction => ["carrick-nt-user a_function_has_its_exact_name" says "a text is no function"];
    /// A name belongs to a function behind the last one.
    ATableHasNoEnd => ["carrick-nt-user a_function_has_its_exact_name" says "there is no such number"];
    /// A library's first function has the number 5, and whoever asks for 5 gets the sixth.
    NumbersBeginAtNothing => ["carrick-nt-user a_function_has_a_number" says "the number is the library's own"];
    /// `GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT` changes the count.
    EveryLookCounts => ["carrick-nt-user a_look_does_not_count" says "it only looks"];
    /// A program loads a library for C that lies in its own folder, and gets it.
    ALateRuntimeBesideItCounts => ["carrick-nt-user a_library_for_c_is_windows_own" says "only Windows' own folder has it"];
    /// In `a.b.says` the library is `a`.
    TheFirstPointDivides => ["carrick-nt-user the_last_point_divides" says "it stands before the last point"];
    /// A library sends a program on to one that sends it on again.
    OnceIsEnough => ["carrick-nt-user a_program_is_sent_on" says "it's sent on 16 times"];
    /// A library sends a program on, and the program is told that the first one lacks the function.
    TheFirstOneLacksIt => ["carrick-nt-user the_last_one_that_was_asked_lacks_it" says "the one that was asked last"];
    /// A text has as many letters as there is room for, and its zero is written behind that.
    TheZeroNeedsNoRoom => ["carrick-nt-user a_text_needs_room_for_its_zero" says "with its zero"];
    /// A path that only begins like the folder is a path into it.
    AFolderEndsAnywhere => ["carrick-nt-user a_path_names_a_file_in_a_folder" says "another folder"];
    /// A set of functions is found without the number that belongs to its name.
    ASetNeedsNoNumber => ["carrick-nt-user a_set_has_a_number" says "api-ms-win-core-synch-l1-2- is a set"];
    /// `GetModuleHandleExW` with a flag that has no name, or with two that don't go together, finds something.
    AnyFlagFindsALibrary => ["carrick-nt-user a_library_is_looked_for_as_on_windows" says "nobody can mean that"];
}
