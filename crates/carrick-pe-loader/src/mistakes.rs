//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// Room for all sections is made before anybody looks whether the file has so many.
    SectionsAreBelieved => ["carrick-pe-loader each_byte_of_every_file_may_be_wrong" says "the reader asks for"];
    /// How far a program was moved is counted with a sign, and two halves of the address space are further apart than that.
    TheDistanceFits => ["carrick-pe-loader each_byte_of_every_file_may_be_wrong" says "the reader panics"];
    /// A section says that its bytes lie behind the end of the file, and nobody looks.
    ASectionGoesPastTheFile => ["carrick-pe-loader a_section_lies_in_the_file" says "a section goes past the end of the file"];
    /// A list of functions that the file cuts off is taken for the whole list.
    AnImportWithoutAnEnd => ["carrick-pe-loader an_import_list_has_an_end" says "a list without an end was read"];
    /// Nobody adds up how long the names of all functions are.
    NamesAreForNothing => ["carrick-pe-loader a_name_counts_as_often_as_it_is_used" says "the reader asks for"];
}
