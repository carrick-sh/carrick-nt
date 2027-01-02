//! What can go wrong in this crate, and who notices. There is a list for each module that has a hook, with its name.
mod adapters;
mod address;
mod beginning;
mod calendar;
mod changes;
mod dispatch;
mod environment;
mod exact;
mod file_asked;
mod file_locks;
mod heap;
mod host_names;
mod keys;
mod land;
mod late;
mod library;
mod library_places;
mod machine;
mod missing;
mod names;
mod object_name;
mod open_names;
mod opening;
mod order;
mod over;
mod own_data;
mod path;
mod pipe_calls;
mod pipe_name;
mod priority;
mod process;
mod program_line;
mod providers;
mod registered;
mod registers;
mod section;
mod sharing;
mod slots;
mod small;
mod socket_rules;
mod sockets;
mod start;
mod stores;
mod symbols;
mod texts;
mod told;
mod trace;
mod unwind;
mod version;
mod words;
mod zones;
carrick_wire::mistakes_of!(
    adapters,
    address,
    beginning,
    calendar,
    changes,
    dispatch,
    environment,
    exact,
    file_asked,
    file_locks,
    heap,
    host_names,
    keys,
    land,
    late,
    library,
    library_places,
    machine,
    missing,
    names,
    object_name,
    open_names,
    opening,
    order,
    over,
    own_data,
    path,
    pipe_calls,
    pipe_name,
    priority,
    process,
    program_line,
    providers,
    registered,
    registers,
    section,
    sharing,
    slots,
    small,
    socket_rules,
    sockets,
    start,
    stores,
    symbols,
    texts,
    told,
    trace,
    unwind,
    version,
    words,
    zones,
);
