//! What Microsoft's kit would put into the program beside the standard library: where it begins, and some small things that the compiler names.
//! Written from the public documentation of the file format and of the compiler's conventions.

use core::arch::global_asm;

/// The compiler wants to find this in every program that uses numbers with a point.
#[no_mangle]
pub static _fltused: i32 = 0;

#[expect(dead_code, reason = "only the compiler's own calls use them")]
#[link(name = "vcruntime140", kind = "raw-dylib")]
extern "C" {
    // The compiler's own calls find these by their names, and these lines say in which library they are.
    fn _CxxThrowException();
    fn __CxxFrameHandler3();
    fn memcpy();
    fn memmove();
    fn memset();
    fn memcmp();
}

global_asm!(
    // Where Windows begins. The compiler makes `main`, and that one calls the program's.
    ".globl mainCRTStartup",
    "mainCRTStartup:",
    "sub rsp, 40",
    "xor ecx, ecx",
    "xor edx, edx",
    "call main",
    "mov ecx, eax",
    "call [rip + __imp_ExitProcess]",
    "int3",
    // A function with much on its stack calls this first, with the number of bytes in `rax`. It touches one page after the other, because
    // Windows adds a page to a stack only when the one above it is there.
    ".globl __chkstk",
    "__chkstk:",
    "push rcx",
    "push rax",
    "lea rcx, [rsp + 24]",
    "2:",
    "cmp rax, 4096",
    "jb 3f",
    "sub rcx, 4096",
    "test [rcx], rcx",
    "sub rax, 4096",
    "jmp 2b",
    "3:",
    "sub rcx, rax",
    "test [rcx], rcx",
    "pop rax",
    "pop rcx",
    "ret",
    ".globl strlen",
    "strlen:",
    "xor eax, eax",
    "4:",
    "cmp byte ptr [rcx + rax], 0",
    "je 5f",
    "inc rax",
    "jmp 4b",
    "5:",
    "ret",
    // The data that each thread has of its own, and the functions that hear of a thread's end. The linker sorts the parts by what is
    // behind the `$`, and those of the standard library come between these.
    ".section .tls, \"dw\"",
    ".p2align 4",
    "tls_begins: .quad 0",
    ".section .tls$ZZZ, \"dw\"",
    "tls_ends: .quad 0",
    ".section .CRT$XLA, \"dr\"",
    ".p2align 3",
    "calls_begin: .quad 0",
    ".section .CRT$XLZ, \"dr\"",
    ".p2align 3",
    ".quad 0",
    ".data",
    ".globl _tls_index",
    ".p2align 2",
    "_tls_index: .long 0",
    ".section .rdata, \"dr\"",
    ".globl _tls_used",
    ".p2align 3",
    "_tls_used:",
    ".quad tls_begins",
    ".quad tls_ends",
    ".quad _tls_index",
    ".quad calls_begin + 8",
    ".long 0",
    ".long 0",
    // What makes a type's name recognisable. Nobody calls through it here.
    ".globl \"??_7type_info@@6B@\"",
    ".p2align 3",
    "\"??_7type_info@@6B@\": .quad 0",
    // Only the pipes of a child process need this one, and `windows-sys` doesn't have it. Nothing of that is left in the program.
    ".globl __imp_NtCreateNamedPipeFile",
    ".globl NtCreateNamedPipeFile",
    "NtCreateNamedPipeFile:",
    "__imp_NtCreateNamedPipeFile: .quad 0",
    ".text",
);
