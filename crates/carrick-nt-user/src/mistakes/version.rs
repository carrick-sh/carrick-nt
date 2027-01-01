//! What can go wrong in `version`, and who notices.
carrick_wire::mistakes! {
    /// A condition for two fields at once goes to the lower one.
    TheLowerFieldCounts => ["carrick-nt-user a_version_is_compared_as_on_windows" says "mask of nothing, major and minor equal"];
    /// A program asks for Windows 11 at least, and hears yes.
    EveryVersionIsRight => ["carrick-nt-user a_version_is_compared_as_on_windows" says "at least 10.1.0"];
    /// Windows was asked about "greater" only for the major version with the minor one. A program asks it for others, and hears yes or no.
    GreaterIsAskedOfAll => ["carrick-nt-user what_nobody_has_asked_is_refused" says "nobody has asked Windows"];
    /// This Windows is 10.0, and a program that asks whether it's greater than that hears no. That would make sense, and Windows says yes.
    TheSameIsNeverGreater => ["carrick-nt-user a_version_is_compared_as_on_windows" says "greater 10.0.0"];
}
