//! The words for an error (`FormatMessageW` and `FormatMessageA`). **They are our own, and not Windows'.** Only errors that our libraries give have some.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// One sentence of ASCII letters. `None` if we never give this error, so a program shows its number instead.
fn words(of: Win32Error) -> Option<&'static str> {
    Some(match of {
        Win32Error::NONE => "Nothing has gone wrong.",
        Win32Error::INVALID_FUNCTION => "Carrick can't do this yet.",
        Win32Error::FILE_NOT_FOUND => "There is no such file or folder.",
        Win32Error::PATH_NOT_FOUND => "A folder on the way to it isn't there.",
        Win32Error::NO_MORE_FILES => "There are no more files.",
        Win32Error::SHARING_VIOLATION => {
            "Somebody else has the file open, and doesn't share it so."
        }
        Win32Error::BAD_NETPATH => "There is no such machine.",
        Win32Error::DISK_FULL => "There is no more room for files.",
        Win32Error::FILE_EXISTS => "There is a file with this name already.",
        Win32Error::NEGATIVE_SEEK => "That is before the file's beginning.",
        Win32Error::DIRECTORY => "That isn't a folder.",
        Win32Error::BAD_EXE_FORMAT => {
            "That file is no program that can run here, or no library for this program."
        }
        Win32Error::CHILD_NOT_COMPLETE => "The program is for a system that isn't here.",
        Win32Error::EXE_MACHINE_TYPE_MISMATCH => "The program is for another kind of processor.",
        Win32Error::ACCESS_DENIED => "The program isn't allowed to do this.",
        Win32Error::INVALID_HANDLE => "There is nothing with this handle that can do it.",
        Win32Error::NOT_ENOUGH_MEMORY => "There isn't enough memory.",
        Win32Error::COMMITMENT_LIMIT => "This machine has less memory than that.",
        Win32Error::BAD_LENGTH => "The answer is longer than the room for it.",
        Win32Error::GEN_FAILURE => "It has failed, and there is no closer reason.",
        Win32Error::HANDLE_EOF => "There is nothing more to read.",
        Win32Error::NOT_SUPPORTED => "This machine can't do that.",
        Win32Error::INVALID_PARAMETER => "The call was made with a wrong value.",
        Win32Error::SEM_TIMEOUT => "No pipe of this name was free in time.",
        Win32Error::BAD_PIPE => "The pipe can't be asked that now.",
        Win32Error::PIPE_BUSY => "Every pipe of this name is taken.",
        Win32Error::PIPE_CONNECTED => "Somebody has come to the pipe already.",
        Win32Error::PIPE_LISTENING => "Nobody has come to the pipe yet.",
        Win32Error::IO_INCOMPLETE => "It still goes on, and nobody has waited for its end.",
        Win32Error::IO_PENDING => "It goes on, and its end is told later.",
        Win32Error::BROKEN_PIPE => "Nobody is at the other end of the pipe any more.",
        Win32Error::INSUFFICIENT_BUFFER => "The room for the answer is too small.",
        Win32Error::CALL_NOT_IMPLEMENTED => "Nobody has written this function yet.",
        Win32Error::BAD_ARGUMENTS => "The call doesn't say what it is about.",
        Win32Error::OLD_WIN_VERSION => "The program wants another version of Windows.",
        Win32Error::SOCKETS_NO_FAMILY => "There are no sockets for this kind of address.",
        Win32Error::INVALID_NAME => "No file can have this name.",
        Win32Error::BAD_PATHNAME => {
            "No key can have this name, and nobody can wait for a pipe by it."
        }
        Win32Error::MOD_NOT_FOUND => "There is no such library.",
        Win32Error::DLL_INIT_FAILED => "A library couldn't begin.",
        Win32Error::PROC_NOT_FOUND => "The library has no function with this name.",
        Win32Error::SIGNAL_REFUSED => "The thread has been suspended too often.",
        Win32Error::SOCKETS_WOULD_WAIT => "The socket has nothing for the program now.",
        Win32Error::SOCKETS_ACCESS => "The socket may not do that.",
        Win32Error::SOCKETS_ADDRESS_IN_USE => "Another socket has this address already.",
        Win32Error::SOCKETS_NO_ADDRESS => "The socket can't get to this address.",
        Win32Error::SOCKETS_ABORTED => "The connection was given up on this side.",
        Win32Error::SOCKETS_RESET => "The other side has broken the connection off.",
        Win32Error::SOCKETS_CONNECTED => "The socket has a connection already.",
        Win32Error::SOCKETS_NOT_CONNECTED => "The socket has no connection.",
        Win32Error::SOCKETS_SHUT => "The program has shut the socket in this direction.",
        Win32Error::SOCKETS_REFUSED => "Nobody lets the connection in.",
        Win32Error::NO_SOCKET => "There is no such socket.",
        Win32Error::SOCKETS_FAULT => "There is no place for the answer.",
        Win32Error::SOCKETS_VERSION => "There is no such old version of sockets.",
        Win32Error::SOCKETS_NOT_BEGUN => "The program hasn't begun with sockets yet.",
        Win32Error::SOCKETS_INVALID => "What the program wants of sockets doesn't go together.",
        Win32Error::SOCKETS_NO_KIND => "There are no sockets of this kind.",
        Win32Error::SOCKETS_NO_OPTION => "Nobody knows this option of a socket.",
        Win32Error::SOCKETS_NO_PROTOCOL => "There are no sockets with this protocol.",
        Win32Error::SOCKETS_UNWRITTEN => "The socket can't do that.",
        Win32Error::SOCKETS_NO_ROOM => "There is no room for it, or no port is left.",
        Win32Error::NO_SUCH_SERVICE => "Nobody knows this service.",
        Win32Error::NO_SUCH_HOST => "No machine with this name is known.",
        Win32Error::NAMES_REFUSED => "A name can't be looked for in this way.",
        Win32Error::NOT_OWNER => "The thread doesn't have the mutex.",
        Win32Error::TOO_MANY_POSTS => "The semaphore would let more through than it may.",
        Win32Error::MUTANT_LIMIT_EXCEEDED => "The thread has the mutex as often as it can.",
        Win32Error::FILENAME_EXCED_RANGE => "The name is too long.",
        Win32Error::INVALID_ORDINAL => "The library has no function with this number.",
        Win32Error::NO_DATA => "There is nothing, or nobody reads from the pipe any more.",
        Win32Error::ALREADY_EXISTS => "It is there already.",
        Win32Error::MORE_DATA => "There is more than there is room for.",
        Win32Error::FILE_CORRUPT => "What is stored there makes no sense.",
        Win32Error::WAIT_TIMEOUT => "The time for the wait is over.",
        Win32Error::TIMEOUT => "Nobody has said in time that something has changed.",
        Win32Error::ENVVAR_NOT_FOUND => "There is no word of this name in the environment.",
        Win32Error::MR_MID_NOT_FOUND => "There are no words for this error.",
        Win32Error::INVALID_ADDRESS => "The program has no such memory.",
        Win32Error::ABANDONED_WAIT_0 => "What the program waited for has been closed.",
        Win32Error::INVALID_FLAGS => "The call was made with a flag that it doesn't know.",
        Win32Error::NO_UNICODE_TRANSLATION => "The text has letters that can't be any.",
        Win32Error::NOACCESS => "The program can't use the memory at this address.",
        Win32Error::OPERATION_ABORTED => "Somebody has cancelled it before it was done.",
        Win32Error::NOT_FOUND => "There is nothing to cancel.",
        Win32Error::NO_SYSTEM_RESOURCES => "The machine has no room for one more.",
        Win32Error::MUI_FILE_NOT_FOUND => "There are no words in this language.",
        Win32Error::MUI_FILE_NOT_LOADED => "There are no words for this error, in no language.",
        Win32Error::BAD_PROVIDER_FLAGS => "The provider doesn't know this flag.",
        Win32Error::NO_MORE_CERTIFICATES => "There are no more certificates.",
        Win32Error::NO_SUCH_PROVIDER_TYPE => "There is no provider of this kind.",
        Win32Error::NO_SUCH_PROVIDER => "There is no provider with this name.",
        Win32Error::GUARD_PAGE => {
            "The memory marks the end of something. It can be used the next time."
        }
        _ => return None,
    })
}

/// What a program gets for an error's number, and it begins with a sentence of ours.
///
/// Its letters are ASCII. A program finds a zero behind them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    /// Bare: a sentence, as a program shows it.
    sentence: &'static str,
    end: LineEnd,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineEnd {
    /// The line ends, as it does on Windows.
    Line,
    /// A space instead, so that something else can follow.
    Space,
}
impl Message {
    /// `FORMAT_MESSAGE_ALLOCATE_BUFFER`, `_FROM_STRING`, `_FROM_HMODULE`, and `_FROM_SYSTEM`. `FORMAT_MESSAGE_IGNORE_INSERTS` and
    /// `_ARGUMENT_ARRAY` change nothing, because no sentence of ours has a place for anything.
    const ALLOCATES: u32 = 0x100;
    const FROM_STRING: u32 = 0x400;
    const FROM_MODULE: u32 = 0x800;
    const FROM_SYSTEM: u32 = 0x1000;
    /// How long a line may be, and `FORMAT_MESSAGE_MAX_WIDTH_MASK`: as long as it likes.
    const WIDTH: u32 = 0xff;
    /// `FACILITY_WIN32`, with "it has failed" (`HRESULT_FROM_WIN32`).
    const FROM_WIN32: u32 = 0x8007_0000;
    /// `FormatMessageW` for an error of the system. The numbers are those of `pipes_and_words.json`.
    ///
    /// Bare: as a program passes them.
    pub fn of(how: u32, code: u32, language: u32) -> Result<Message, Win32Error> {
        if how & (Self::FROM_STRING | Self::FROM_MODULE) != 0 {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        if how & Self::FROM_SYSTEM == 0 {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        let end = match how & Self::WIDTH {
            0 => LineEnd::Line,
            Self::WIDTH => LineEnd::Space,
            _ => return Err(Win32Error::INVALID_FUNCTION),
        };
        let is_ours = code & 0xffff_0000 == Self::FROM_WIN32 && !wrong!(AResultHasNoWords);
        let code = if is_ours { code & 0xffff } else { code };
        let sentence = words(Win32Error::from_raw(code));
        let found = sentence.map(|sentence| Message { sentence, end });
        match Language::of(language) {
            Language::English => found.ok_or(Win32Error::MR_MID_NOT_FOUND),
            Language::Another if found.is_some() => Err(Win32Error::MUI_FILE_NOT_FOUND),
            Language::Another => Err(Win32Error::MUI_FILE_NOT_LOADED),
            Language::Nobodys => Err(Win32Error::INVALID_PARAMETER),
        }
    }
    /// Bare: a count of letters.
    pub fn count(&self) -> usize {
        self.letters().count()
    }
    /// Whether a program wants them in a block of its heap (`FORMAT_MESSAGE_ALLOCATE_BUFFER`), and gives no room.
    ///
    /// Bare: as a program passes it.
    pub fn is_for_a_block(how: u32) -> bool {
        how & Self::ALLOCATES != 0 && !wrong!(EveryProgramHasRoom)
    }
    /// Bare: ASCII, without a zero. A letter is the same number in UTF-8 and in UTF-16.
    pub fn letters(&self) -> impl Iterator<Item = u8> {
        let end = match self.end {
            LineEnd::Line => "\r\n",
            LineEnd::Space => " ",
        };
        self.sentence.bytes().chain(end.bytes())
    }
}
/// Whose words a program wants.
enum Language {
    /// Or any at all.
    English,
    /// We have no words in it. The Windows of our recordings has none either.
    Another,
    Nobodys,
}
impl Language {
    /// Bare: a `LANGID`, as a program passes it. The lower 10 bits are the language, and the others say where it's spoken.
    fn of(id: u32) -> Language {
        match id & 0x3ff {
            0 | 9 => Language::English,
            0x3ff => Language::Nobodys,
            _ => Language::Another,
        }
    }
}
