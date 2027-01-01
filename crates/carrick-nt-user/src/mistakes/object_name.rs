//! What can go wrong in `object_name`, and who notices.
carrick_wire::mistakes! {
    /// A name with a backslash too many is as good as any other.
    ABackslashIsALetter => ["carrick-nt-user a_name_says_where_it_is_known" says "a backslash too many"];
    /// A name for all sessions is taken for one of the program's own.
    ANameIsOnlyLocal => ["carrick-nt-user a_name_says_where_it_is_known" says "for all sessions"];
}
