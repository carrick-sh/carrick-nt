//! Reads and writes that go on after their call, compared with what Windows recorded.
use crate::common::alone;
use crate::{
    ABOUT_NODES_PIPES, Exceptions, as_recorded, but_for, operations_go_on_as_on_windows, part_of,
    recorded, says_so_on,
};
use carrick::How;
use carrick_conformance_nt::programs::{NODE_PIPES, PIPE_EDGES, READS_IN_LINE};

/// A read that waits, one of 0 bytes, and several in line. Who waits at the handle itself instead of an event isn't told here.
#[test]
fn a_read_goes_on_as_on_windows() {
    operations_go_on_as_on_windows(
        "r",
        &[
            // Nobody is told by the handle itself.
            [
                "  the handle: told false, 1 error 0 count 5, status 0x0 5\r\n",
                "  the handle: told true, 1 error 0 count 5, status 0x0 5\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "the same without an event: 0 error 997 count 0\r\n  5 bytes come: 1 error 777 count 5\r\n  it waited false: 0 error 1 count 777\r\n",
                "the same without an event: 0 error 997 count 0\r\n  5 bytes come: 1 error 777 count 5\r\n  it waited true: 1 error 0 count 5\r\n",
            ],
        ],
    )
}
/// A thousand reads, and all of them are over once the last one is told.
#[test]
fn reads_in_line_end_as_on_windows() {
    as_recorded(&READS_IN_LINE, How::Exited)
}
/// A write here is over at once as long as the pipe has room, and it has more than somebody asked for. Then nobody can cancel it. That's the one reason for each difference.
#[test]
fn a_write_goes_on_as_on_windows() {
    operations_go_on_as_on_windows(
        "w",
        &[
            [
                "  one byte more: 1 error 777 count 1\r\n    a while later: told true, 1 error 0 count 1, status 0x0 1\r\n",
                "  one byte more: 0 error 997 count 0\r\n    a while later: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a write of 100000 bytes: 1 error 777 count 100000\r\n",
                "a write of 100000 bytes: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a write of 100000 bytes: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n    a while later: told true, 1 error 0 count 5, status 0x0 5\r\n",
                "a write of 100000 bytes: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n    a while later: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a write of 100000 bytes, and nothing is read: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n  the first write is cancelled: 0 error 1168\r\n    the first: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "a write of 100000 bytes, and nothing is read: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n  the first write is cancelled: 1 error 777\r\n    the first: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    so many can be read: 1 error 777, 100005\r\n    they are read: 1 error 777, then 1 error 0 count 100005, from `a` to `b`\r\n",
                "    so many can be read: 1 error 777, 5\r\n    they are read: 1 error 777, then 1 error 0 count 5, from `b` to `b`\r\n",
            ],
            [
                "a write of 100000 bytes, and 30000 are read: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n",
                "a write of 100000 bytes, and 30000 are read: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n",
            ],
            [
                "  the first write is cancelled: 0 error 1168\r\n    the first: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "  the first write is cancelled: 1 error 777\r\n    the first: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    so many can be read: 1 error 777, 70005\r\n    they are read: 1 error 777, then 1 error 0 count 70005, from `a` to `b`\r\n",
                "    so many can be read: 1 error 777, 5\r\n    they are read: 1 error 777, then 1 error 0 count 5, from `b` to `b`\r\n",
            ],
            [
                "a write of 100000 bytes, and 60000 are read: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n",
                "a write of 100000 bytes, and 60000 are read: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n",
            ],
            [
                "a write of 100000 bytes: 1 error 777 count 100000\r\n",
                "a write of 100000 bytes: 0 error 997 count 0\r\n",
            ],
        ],
    )
}
/// A server flushes, and the other side reads all, or goes.
#[test]
fn a_flush_is_as_on_windows() {
    operations_go_on_as_on_windows("f", &[])
}
/// libuv has a thread that reads 0 bytes, and ends that by its thread. Another one flushes at a side that is about to end.
#[test]
fn what_a_thread_waits_in_is_as_on_windows() {
    alone(|| {
        for letter in ["c", "f"] {
            let theirs = part_of("node_pipes", &ABOUT_NODES_PIPES, letter);
            says_so_on(2, &NODE_PIPES, letter, theirs.into_bytes())
        }
    })
}
/// Reads and writes of some bytes are ended by their thread. One that only stands in line isn't. What a cancelled write has put in stays there (`docs/windows.md`).
#[test]
fn a_cancel_by_thread_is_as_on_windows() {
    alone(|| {
        let theirs = recorded("pipe_edges-cancelled").execution.stdout_raw;
        let stays: Exceptions = &[
            [
                "  0 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 1000 more come\r\n",
                "  0 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 0 more come\r\n",
            ],
            [
                "  500 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 500 more come\r\n",
                "  500 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 0 more come\r\n",
            ],
        ];
        let theirs = but_for(theirs.as_bytes(), stays);
        says_so_on(2, &PIPE_EDGES, "cancelled", theirs)
    })
}
/// With a record, without one, and what nobody finds. A long write is over at once here, so there's nothing left of it to cancel.
#[test]
fn operations_are_cancelled_as_on_windows() {
    operations_go_on_as_on_windows(
        "c",
        &[
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n    the other side reads: 1 error 777, then 1 error 0 count 99995, from `a` to `a`\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n    the other side reads: it waits, and was cancelled\r\n",
            ],
        ],
    )
}
/// A handle, its copy, the other side and a thread go away while something waits. There are two differences. A long write is over at once, and its bytes stay. And what a thread has begun goes on when that thread has ended.
#[test]
fn the_end_of_a_handle_or_a_thread_is_as_on_windows() {
    operations_go_on_as_on_windows(
        "g",
        &[
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\na long write waits: 1 error 777 count 100000\r\n",
                "    the write: told true, 0 error 109 count 0, status 0xc000014b 0\r\na long write waits: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 109 count 0, status 0xc000014b 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a long write waits: 1 error 777 count 100000\r\n",
                "a long write waits: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told false, 0 error 996 count 777, status 0x103 0\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told true, 1 error 0 count 5, status 0x0 5\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the other side reads: 1 error 777, then 1 error 0 count 100000, from `a` to `a`\r\n",
                "    the other side reads: it waits, and was cancelled\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told false, 0 error 996 count 777, status 0x103 0\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told true, 1 error 0 count 5, status 0x0 5\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the other side reads: 1 error 777, then 1 error 0 count 100000, from `a` to `a`\r\n",
                "    the other side reads: it waits, and was cancelled\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    a packet: 1 error 777 count 100000 key 7, the record of number 2, status 0x0 100000\r\n",
                "    a packet: 0 error 995 count 0 key 7, the record of number 2, status 0xc0000120 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    a second one: 1 error 777 count 5 key 7, the record of number 1, status 0x0 5\r\n",
                "    a second one: 0 error 995 count 0 key 7, the record of number 1, status 0xc0000120 0\r\n",
            ],
        ],
    )
}
/// Which operations send a packet, and what's in it. A long write is over at once here, nobody is told by the handle itself, and an operation's status is there before somebody takes its packet.
#[test]
fn a_port_hears_of_operations_as_on_windows() {
    operations_go_on_as_on_windows(
        "p",
        &[
            [
                "a long write waits: 1 error 777 count 100000\r\n",
                "a long write waits: 0 error 997 count 0\r\n",
            ],
            [
                "  30000 are read: 1 error 777, then 1 error 0 count 30000, from `a` to `a`\r\n    the packet: 1 error 777 count 100000 key 1, the record of number 1, status 0x0 100000\r\n  the rest: 1 error 777, then 1 error 0 count 70000, from `a` to `a`\r\n",
                "  30000 are read: 1 error 777, then 1 error 0 count 30000, from `a` to `a`\r\n",
            ],
            [
                "",
                "  the rest: 1 error 777, then 1 error 0 count 70000, from `a` to `a`\r\n    the packet: 1 error 777 count 100000 key 1, the record of number 1, status 0x0 100000\r\n",
            ],
            // The status is there before the packet.
            [
                "  the third is over: true\r\n",
                "  the third is over: false\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the record of number 2, count 100000 key 2 status 0x0\r\n",
                "    the record of number 2, count 0 key 2 status 0xc0000120\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
        ],
    )
}
