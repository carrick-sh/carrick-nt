//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The table of relocations is made into a list, and a file can make that as long as it likes.
    RelocationsAreCollected => ["carrick-pe-loader relocations_need_no_memory" says "a long table asks for more memory"];
    /// How far a program was moved is counted with a sign, and two halves of the address space are further apart than that.
    TheDistanceFits => ["carrick-pe-loader each_byte_of_every_file_may_be_wrong" says "the reader panics"];
    /// A section says that its bytes lie behind the end of the file, and nobody looks.
    ASectionGoesPastTheFile => ["carrick-pe-loader a_section_lies_in_the_file" says "a section goes past the end of the file"];
    /// A list of functions that the file cuts off is taken for the whole list.
    AnImportWithoutAnEnd => ["carrick-pe-loader an_import_list_has_an_end" says "a list without an end was read"];
    /// Nobody adds up how long the names of all functions are.
    NamesAreForNothing => ["carrick-pe-loader a_name_counts_as_often_as_it_is_used" says "the reader asks for"];
    /// A program may have more sections than Windows takes.
    AnyNumberOfSections => ["carrick-pe-loader a_program_has_at_most_96_sections" says "a program has 97 sections"];
    /// A function keeps only the first of its names.
    AFunctionHasOneName => ["carrick-pe-loader a_function_may_have_two_names" says "nobody finds the function by the name uno"];
    /// A name for a function that isn't there is left out.
    ANameForNothing => ["carrick-pe-loader a_name_belongs_to_a_function" says "a name for no function was read"];
    /// Nobody looks whether an entry for delayed imports is whole.
    ADelayedImportInPart => ["carrick-pe-loader a_delayed_import_is_whole" says "a delayed import without a place for the addresses was read"];
    /// A list of callbacks that the file cuts off is taken for the whole list.
    CallbacksWithoutAnEnd => ["carrick-pe-loader the_callbacks_have_a_place_and_an_end" says "callbacks without an end were read"];
    /// Libraries don't count towards the limit on imports.
    OnlyFunctionsCount => ["carrick-pe-loader libraries_count_towards_the_limit_on_imports" says "one library too many"];
    /// Whoever reads a list goes on through the file, and not only to the end of its section.
    AListGoesOnInTheNextSection => ["carrick-pe-loader a_list_ends_with_its_section" says "a list has gone on in the next section"];
    /// A section is only as long as its bytes in the file, and nobody knows of the zeros behind them.
    NoZerosFollow => ["carrick-pe-loader an_empty_list_may_lie_behind_the_files_bytes" says "a legal file was refused"];
}
