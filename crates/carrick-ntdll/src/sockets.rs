//! What our `ws2_32` asks the kernel about sockets. `services!` has those that give nothing back.
use crate::{asks, files::gives};
use carrick_nt_abi::{NtHandle, NtServiceId, NtStatus, SocketOptions};

/// `socket`, for a stream over IPv4. Whether it goes along to a program that this one starts.
#[no_mangle]
unsafe extern "system" fn carrick_make_socket(along: u32, to: *mut NtHandle) -> NtStatus {
    let done = asks(NtServiceId::MakesSocket, [along.into(), 0, 0, 0]);
    gives(done, to, NtHandle::from_raw)
}
/// `getsockname`: the address and the port.
#[no_mangle]
unsafe extern "system" fn carrick_tell_socket_address(
    socket: NtHandle,
    to: *mut [u32; 2],
) -> NtStatus {
    let words = [socket.as_u64(), 0, 0, 0];
    let (status, [address, port]) = asks(NtServiceId::TellsSocketAddress, words);
    gives((status, [address, 0]), to, |its| [its as u32, port as u32])
}
/// What it remembers of what somebody has set.
#[no_mangle]
unsafe extern "system" fn carrick_tell_socket(
    socket: NtHandle,
    to: *mut SocketOptions,
) -> NtStatus {
    let done = asks(NtServiceId::TellsSocket, [socket.as_u64(), 0, 0, 0]);
    gives(done, to, |its| SocketOptions::from_raw(its as u32))
}
