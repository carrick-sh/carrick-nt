//! Carrick NT system call service identifiers.
//!
//! Citations:
//! - docs/design/ntdll-bootstrap.md Section 2.3: "The Carrick NT Hypercall / System Call Contract"
//! - docs/design/ntdll-bootstrap.md Section 6.4: "Work Package NT-008"

use core::fmt;

/// Carrick NT system call service identifier.
///
/// In Carrick's NT userland, system service numbers are stable, sequential
/// identifiers passed in `eax` during the x86_64 `syscall` instruction.
///
/// Clean-Room Policy: These are proprietary to Carrick's NT personality contract
/// and deliberately do NOT mimic volatile Windows kernel build numbers.
#[repr(u32)]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NtServiceId {
    /// Terminates the specified process and all its threads (`NtTerminateProcess`).
    NtTerminateProcess = 1,
    /// Writes data to an open file or device stream (`NtWriteFile`).
    NtWriteFile = 2,
    /// Closes an open object handle (`NtClose`).
    NtClose = 3,
    /// Our own: the thread goes on with the registers that lie at this address, a `CONTEXT`, and with the upper halves of its vector
    /// registers that lie at the second. It returns only if they can't be read.
    GoesOn = 4,
    /// Our own: the process ends with the code of an exception. That code, and why ([`Fails`](crate::Fails)).
    NobodyTookIt = 5,
    /// Our own: puts a handler into one of the program's two lists. A [`List`](crate::List), an [`End`](crate::End) of it, and the
    /// handler's address. It gives back the handler's [`Turn`](crate::Turn).
    AddsHandler = 6,
    /// Our own: takes a handler out of a list again. The list, and the handler's turn.
    RemovesHandler = 7,
    /// Our own: whose turn is next. A list, and the turn that was the last one, or 0. It gives back a turn and an address.
    NextHandler = 8,
    /// Our own: sets the filter for what nobody handles. Its address, or 0. It gives back the one before.
    SetsFilter = 9,
    /// Our own: gives back that filter's address, or 0, and whether the program is on its way out. Then nobody asks the filter, and the address is 0.
    TellsFilter = 10,
    /// Our own: makes a thread. Where it begins, two words for it, and how many bytes its stack has, a multiple of 64 KiB. It gives back a
    /// handle and the thread's number.
    MakesThread = 11,
    /// Our own: this thread ends, with this code (`ExitThread`). If it was the last one, the process ends with it too.
    EndsThread = 12,
    /// Our own: gives back what a thread has ended with, or `STATUS_PENDING` while it runs, and its number. Its handle.
    TellsThread = 13,
    /// Our own: waits for an object. Its handle, and a time in milliseconds (`WaitForSingleObject`).
    WaitsForOne = 14,
    /// Our own: waits for a time, in milliseconds (`Sleep`).
    Sleeps = 15,
    /// Our own: makes an event. Whether it stays set for everybody, and whether it's set now. It gives back a handle.
    MakesEvent = 16,
    /// Our own: sets an event, or resets it. Its handle, and which of both (`SetEvent`, `ResetEvent`).
    SetsEvent = 17,
    /// Our own: waits for one of several objects. How many there are, the address of their handles, and a time in milliseconds. It gives back
    /// which one it was, counted from 0.
    WaitsForAny = 18,
    /// Our own: makes a timer. Whether it stays set once its time has come. It gives back a handle.
    MakesTimer = 19,
    /// Our own: sets a timer. Its handle, when it comes, in units of 100 ns as Windows counts them, and after how many
    /// milliseconds once more, or 0.
    SetsTimer = 20,
    /// Our own: a timer doesn't come any more. Its handle.
    StopsTimer = 21,
    /// Our own: what time it is. How long the machine's counter has run, and what the wall clock says, both in units of
    /// 100 ns. The second one counts from 1601.
    TellsTime = 22,
    /// Our own: on which CPUs this process's threads may run, a bit for each, and the process's number.
    TellsMachine = 23,
    /// Our own: what a handle is for ([`HandleKind`](crate::HandleKind)). The handle.
    TellsHandle = 24,
    /// Our own: a second handle for the same thing. The first one, whether the new one goes along to another program, whether it has other rights
    /// than the first, and which. It gives back the new one.
    CopiesHandle = 25,
    /// Our own: makes a completion port. It gives back the handle.
    MakesPort = 26,
    /// Our own: puts a packet into a port. Its handle, a count of bytes, a key, and an address that nobody looks at.
    PutsPacket = 27,
    /// Our own: waits at a port. Its handle, where the packets go, for how many there is room, and a time in milliseconds. It gives back how
    /// many have come.
    TakesPackets = 28,
    /// Our own: a thread stops before its next instruction, and gives back how often it was suspended before (`SuspendThread`).
    StopsThread = 29,
    /// Our own: one of those is taken back (`ResumeThread`).
    LetsThreadGo = 30,
    /// Our own: what a thread has in the registers that a `CONTEXT` asks for (`GetThreadContext`).
    TellsRegisters = 31,
    /// Our own: a thread has those from now on (`SetThreadContext`).
    SetsRegisters = 32,
    /// Our own: like [`MakesThread`](Self::MakesThread), and it comes suspended ("CREATE_SUSPENDED").
    MakesStoppedThread = 33,
    /// Our own: reserves addresses, or commits pages, or both (`VirtualAlloc`). Where, how many bytes, how, and a protection. It gives back
    /// where it begins.
    AllocatesMemory = 34,
    /// Our own: takes pages or a whole region back (`VirtualFree`). Where, how many bytes, and how.
    FreesMemory = 35,
    /// Our own: pages have another protection (`VirtualProtect`). Where, how many bytes, and the protection. It gives back the old one of the
    /// first page.
    ProtectsMemory = 36,
    /// Our own: what is there (`VirtualQuery`). An address, and where the [`MemoryInformation`](crate::MemoryInformation) goes.
    TellsMemory = 37,
    /// Our own: 16 random bytes that nobody else gets.
    GivesRandom = 38,
    /// Reads from an open file or device (`NtReadFile`).
    NtReadFile = 39,
    /// What a program can hear of an open file (`NtQueryInformationFile`).
    TellsFile = 40,
    /// Our own: opens a file or a folder (`CreateFileW`). Its path below the drive, in how many units, and the two words that `FileAsked` in `carrick-nt-user` makes. It gives back a
    /// handle, and what has been done.
    OpensFile = 41,
    /// Our own: where the next read of a file begins (`SetFilePointerEx`). A handle, how far, and from where. It gives back the new place.
    MovesInFile = 42,
    /// Our own: a handle, and where its [`FileFacts`](crate::FileFacts) go.
    TellsFacts = 43,
    /// Our own: the next names of a folder, each as a [`FolderEntry`](crate::FolderEntry). A handle, where they go, how many bytes there are, and
    /// [how](crate::Lists). It gives back how many bytes have come.
    ListsFolder = 44,
    /// Our own: the program's current folder has this path from now on. Where it is, and how many units it has. The kernel only keeps it.
    KeepsFolder = 45,
    /// Our own: that path, for whoever has room for the longest one. It gives back how many units it has.
    TellsFolder = 46,
    /// Our own: ends all other threads of the process, whose code this is (`ExitProcess`). When it comes back, they have gone. If two threads want
    /// this at once, only one of them comes back. It gives back whether it's the first one, and which code counts.
    EndsOthers = 47,
    /// Our own: sleeps for as long as a value is what it was (`WaitOnAddress`). Its address, what it was, how many bytes of it count, and a time in
    /// milliseconds.
    WatchesValue = 48,
    /// Our own: whoever sleeps there looks again. The value's address, and whether all do or only the first (`WakeByAddressAll`,
    /// `WakeByAddressSingle`).
    WakesWatchers = 49,
    /// Our own: makes a mutex. Whether its maker has it from the beginning, the address of its name, how many units the name has, or 0 if it has
    /// none, and whether the name is for all sessions. It gives back a handle, and whether something had this name already.
    MakesMutex = 50,
    /// Our own: lets a mutex go, once. Its handle.
    LetsMutexGo = 51,
    /// Our own: opens the device that has nothing and takes everything, `NUL`. [`Opens`](crate::Opens). It gives back a handle.
    OpensNothing = 52,
    /// Our own: waits until it's this thread's turn to hear that a thread or the program begins or ends. Only one thread at a time has its turn. If the last
    /// one has ended with it, it's this one's all the same.
    TakesTurn = 53,
    /// Our own: gives the turn on, to the next one that waits.
    GivesTurn = 54,
    /// Our own: this thread runs nothing of the program's any more, but for the functions that hear of the program's end. It gives back whether no other thread
    /// does either. Then this one is the last, and tells them.
    HasDone = 55,
    /// Our own: makes a semaphore without a name. How many waits it lets through as it begins, and how many it may ever have, both with a sign. It gives back a handle.
    MakesSemaphore = 56,
    /// Our own: lets more waits for a semaphore through. Its handle, and how many, with a sign. It gives back how many it would have let through before.
    LetsMoreThrough = 57,
    /// Our own: how much memory the machine has, and how much of it is free. Both in bytes.
    TellsFreeMemory = 58,
    /// A program has written code itself, and says where its functions are: the address of a [`FunctionTable`](crate::FunctionTable). It gets a handle.
    AddsTable = 59,
    /// It takes such a table back: its handle.
    RemovesTable = 60,
    /// Which table has an address, and where the answer goes: a [`FunctionTable`](crate::FunctionTable).
    FindsTable = 61,
    /// What a program can hear of the volume below an open file (`NtQueryVolumeInformationFile`).
    TellsVolume = 62,
    /// What the process has used until now ([`ProcessUse`](crate::ProcessUse)).
    ///
    /// First: where the answer goes.
    TellsUse = 63,
    /// A pipe: how many bytes may be left to read as a write ends, or 0. It gives back a handle for reading, and one for writing.
    MakesPipe = 64,
    /// What another thread does with this handle's end ends early (`CancelIoEx`), and what goes on there after its call. The handle, which record names that, or 0 for all,
    /// and whether only what this thread has begun is meant (`CancelIo`).
    CancelsCall = 65,
    /// Our own: a handle of a program. Its number, and which rights the handle has (`OpenProcess`).
    OpensProcess = 66,
    /// Our own: gives back what a program has ended with, or `STATUS_PENDING` while it runs, and its number. Its handle.
    TellsProcess = 67,
    /// Our own: whether a handle goes along to a program that this one starts (`SetHandleInformation`). Its handle, and 0 for no.
    MarksHandle = 68,
    /// Our own: starts a file as a program of its own (`CreateProcessW`). A [`NewProgram`](crate::NewProgram), and 1 if its
    /// thread comes suspended, or 0. It gives back a handle of the new program and one of its first thread.
    StartsProgram = 69,
    /// Our own: when a program began and ended, and how long it has had a CPU (`GetProcessTimes`). Its handle, and where a
    /// [`ProgramTimes`](crate::ProgramTimes) goes.
    TellsTimes = 70,
    /// Our own: the same for one thread, and how many cycles that was (`GetThreadTimes`, `QueryThreadCycleTime`). Its handle, and where a
    /// [`ThreadTimes`](crate::ThreadTimes) goes.
    TellsThreadTimes = 71,
    /// Our own: gives back how urgent a program is (`GetPriorityClass`). Its handle.
    TellsPriority = 72,
    /// Our own: how urgent a program is from now on (`SetPriorityClass`). Its handle, and the class.
    SetsPriority = 73,
    /// Our own: gives back how urgent a thread is beside the others of its program (`GetThreadPriority`). Its handle.
    TellsThreadPriority = 74,
    /// Our own: how urgent a thread is from now on (`SetThreadPriority`). Its handle, and the number.
    SetsThreadPriority = 75,
    /// Our own: whether the caller may see which libraries a program has (`K32EnumProcessModules`). Its handle.
    SeesProgram = 76,
    /// Our own: the path behind the drive by which a file was opened, with the names as they are (`GetFinalPathNameByHandleW`). Its handle, where the path goes, and for how many letters there is
    /// room. It gives back how many there are, and writes only all of them.
    TellsPath = 77,
    /// Our own: what `NtQuerySystemInformation` says. A class, where the answer goes, how many bytes of room there are, and where the length goes, or null.
    TellsSystem = 78,
    /// Our own: makes a pipe with a name (`CreateNamedPipeW`). A [`NewNamedPipe`](crate::NewNamedPipe). It gives back a handle of the server's side, and whether the name was there already.
    MakesNamedPipe = 79,
    /// Our own: comes to such a pipe (`CreateFileW`). Where its name is, how many units that has, the handle's [rights](crate::PipeRights), and whether reads and writes may go on after their calls. It gives back a handle.
    OpensNamedPipe = 80,
    /// Our own: waits until somebody has come to a server's side (`ConnectNamedPipe`). Its handle. If it may go on after the call, also where its status block lies, an event or 0, and whether a packet comes.
    MeetsAtPipe = 81,
    /// Our own: waits until a pipe of this name is free (`WaitNamedPipeW`). Where the name is, how many units it has, and a time in milliseconds, or 0 for the name's own.
    WaitsForPipe = 82,
    /// Our own: which program has come to a pipe with a name, or 0, and which one is the server (`GetNamedPipeClientProcessId`, `GetNamedPipeServerProcessId`). A handle of either side.
    TellsPipe = 83,
    /// Our own: gives back how many bytes a handle could read now (`PeekNamedPipe`).
    LooksIntoPipe = 84,
    /// Our own: gives back whether a handle goes along to a program that this one starts (`GetHandleInformation`).
    TellsMark = 85,
    /// Our own: makes a job without a name and without limits (`CreateJobObjectW`). It gives back a handle.
    MakesJob = 86,
    /// Our own: says all [limits](crate::JobLimits) of a job (`SetInformationJobObject`). Its handle, where an [`ExtendedLimits`](crate::ExtendedLimits) is, and how many bytes that has.
    LimitsJob = 87,
    /// Our own: gives back the limits of a job (`QueryInformationJobObject`). Its handle.
    TellsJob = 88,
    /// Our own: puts a program into a job (`AssignProcessToJobObject`). The handles of both.
    JoinsJob = 89,
    /// Our own: gives back whether a program is in a job, 1 or 0 (`IsProcessInJob`). Its handle, and the job's or 0 for any.
    IsInJob = 90,
    /// Our own: gives back the number of whoever has started this program, or 0 if somebody outside of the machine has (`NtQueryInformationProcess`).
    TellsMaker = 91,
    /// Our own: a port hears of what goes on at a handle (`CreateIoCompletionPort`). The handle, the port's, and a key that comes with each packet.
    BindsToPort = 92,
    /// Our own: how a handle tells the ends of what goes on there (`SetFileCompletionNotificationModes`). The handle, and a bit for each mode.
    SetsModes = 93,
    /// Until all is read that is in a pipe (`FlushFileBuffers`). The handle of its writing end.
    Flushes = 94,
    /// What a thread does at an end of a pipe ends early (`CancelSynchronousIo`). Its handle.
    CancelsThread = 95,
    /// `NtCreateFile`: opens a file or a folder below the handle of a folder. Where the handle goes, the [rights](crate::FileRights), where an [`ObjectAttributes`](crate::ObjectAttributes) is, and
    /// where the status block goes. The others lie on the stack.
    NtCreateFile = 96,
    /// `NtSetInformationFile`: sets something by the handle of a file or a folder. The handle, where the status block goes, where the record is, and how many bytes it has. The class lies on the
    /// stack.
    NtSetInformationFile = 97,
    /// Our own: memory for a library that the program loads as it runs, or for a new program's own file. How many bytes, where (0 is anywhere), and [which of the two](crate::WhoseImage). It gives back where they begin. All of them are 0 and can be written to. Windows says of such memory that
    /// it's an image's, so `VirtualFree` doesn't take it back.
    TakesImage = 98,
    /// Our own: gives back all that one `TakesImage` has given. Where that begins. It takes no other image: not the program's own, and none that was there from the start.
    FreesImage = 99,
    /// Our own: makes a socket for streams over IPv4 (`socket`). Whether it goes along to a program that this one starts. It gives back a handle.
    MakesSocket = 100,
    /// Our own: closes a handle if it's one of a socket, and no other (`closesocket`).
    ClosesSocket = 101,
    /// Our own: gives a socket an address (`bind`). Its handle, where a [`SocketAddress4`](crate::SocketAddress4) is, and how many bytes that has.
    BindsSocket = 102,
    /// Our own: gives back the address of a socket (`getsockname`): the four bytes of it as a program writes them, and the port behind them. Its handle.
    TellsSocketAddress = 103,
    /// Our own: gives back the [options](crate::SocketOptions) of a socket. Its handle.
    TellsSocket = 104,
    /// Our own: sets one of them or takes it back (`setsockopt`, `ioctlsocket`). Its handle, the one option, and 1 or 0.
    SetsSocket = 105,
    /// Our own: others may come to a socket from now on (`listen`). Its handle, and how many may stand in its queue.
    ListensSocket = 106,
    /// Our own: as `ListensSocket`, and it listens. Its handle, and how many may stand in its queue. **No library of ours asks this or any of the next ones yet:** a server would listen and never hear of anybody.
    BeginsToListen = 107,
    /// Our own: connects a socket that has an address, or says at once why not. Its handle, where a [`SocketAddress4`](crate::SocketAddress4) is, and how many bytes that has.
    ConnectsSocket = 108,
    /// Our own: gives the first connection in a queue to a new socket, or says at once that there is none. The one that listens, and the new one.
    AcceptsSocket = 109,
    /// Our own: reads what has come to a socket, or says at once that nothing has. Its handle, where the bytes go, and how many at most. It gives back how many there were, and 0 is the end.
    ReceivesFromSocket = 110,
    /// Our own: sends what there is room for, or says at once that there is none. Its handle, where the bytes are, and how many. It gives back how many have gone.
    SendsToSocket = 111,
    /// Our own: a socket sends nothing more (`shutdown`). Its handle.
    ShutsSocket = 112,
    /// Reads what happens to the names in a folder (`NtNotifyChangeDirectoryFile`).
    NtNotifyChangeDirectoryFile = 113,
    /// Locks a part of a file (`NtLockFile`).
    NtLockFile = 114,
    /// Unlocks one (`NtUnlockFile`).
    NtUnlockFile = 115,
}

impl NtServiceId {
    /// Converts a raw 32-bit integer into a valid `NtServiceId`, or `None` if invalid.
    #[inline]
    pub const fn from_u32(val: u32) -> Option<Self> {
        match val {
            1 => Some(Self::NtTerminateProcess),
            2 => Some(Self::NtWriteFile),
            3 => Some(Self::NtClose),
            4 => Some(Self::GoesOn),
            5 => Some(Self::NobodyTookIt),
            6 => Some(Self::AddsHandler),
            7 => Some(Self::RemovesHandler),
            8 => Some(Self::NextHandler),
            9 => Some(Self::SetsFilter),
            10 => Some(Self::TellsFilter),
            11 => Some(Self::MakesThread),
            12 => Some(Self::EndsThread),
            13 => Some(Self::TellsThread),
            14 => Some(Self::WaitsForOne),
            15 => Some(Self::Sleeps),
            16 => Some(Self::MakesEvent),
            17 => Some(Self::SetsEvent),
            18 => Some(Self::WaitsForAny),
            19 => Some(Self::MakesTimer),
            20 => Some(Self::SetsTimer),
            21 => Some(Self::StopsTimer),
            22 => Some(Self::TellsTime),
            23 => Some(Self::TellsMachine),
            24 => Some(Self::TellsHandle),
            25 => Some(Self::CopiesHandle),
            26 => Some(Self::MakesPort),
            27 => Some(Self::PutsPacket),
            28 => Some(Self::TakesPackets),
            29 => Some(Self::StopsThread),
            30 => Some(Self::LetsThreadGo),
            31 => Some(Self::TellsRegisters),
            32 => Some(Self::SetsRegisters),
            33 => Some(Self::MakesStoppedThread),
            34 => Some(Self::AllocatesMemory),
            35 => Some(Self::FreesMemory),
            36 => Some(Self::ProtectsMemory),
            37 => Some(Self::TellsMemory),
            38 => Some(Self::GivesRandom),
            39 => Some(Self::NtReadFile),
            40 => Some(Self::TellsFile),
            41 => Some(Self::OpensFile),
            42 => Some(Self::MovesInFile),
            43 => Some(Self::TellsFacts),
            44 => Some(Self::ListsFolder),
            45 => Some(Self::KeepsFolder),
            46 => Some(Self::TellsFolder),
            47 => Some(Self::EndsOthers),
            48 => Some(Self::WatchesValue),
            49 => Some(Self::WakesWatchers),
            50 => Some(Self::MakesMutex),
            51 => Some(Self::LetsMutexGo),
            52 => Some(Self::OpensNothing),
            53 => Some(Self::TakesTurn),
            54 => Some(Self::GivesTurn),
            55 => Some(Self::HasDone),
            56 => Some(Self::MakesSemaphore),
            57 => Some(Self::LetsMoreThrough),
            58 => Some(Self::TellsFreeMemory),
            59 => Some(Self::AddsTable),
            60 => Some(Self::RemovesTable),
            61 => Some(Self::FindsTable),
            62 => Some(Self::TellsVolume),
            63 => Some(Self::TellsUse),
            64 => Some(Self::MakesPipe),
            65 => Some(Self::CancelsCall),
            66 => Some(Self::OpensProcess),
            67 => Some(Self::TellsProcess),
            68 => Some(Self::MarksHandle),
            69 => Some(Self::StartsProgram),
            70 => Some(Self::TellsTimes),
            71 => Some(Self::TellsThreadTimes),
            72 => Some(Self::TellsPriority),
            73 => Some(Self::SetsPriority),
            74 => Some(Self::TellsThreadPriority),
            75 => Some(Self::SetsThreadPriority),
            76 => Some(Self::SeesProgram),
            77 => Some(Self::TellsPath),
            78 => Some(Self::TellsSystem),
            79 => Some(Self::MakesNamedPipe),
            80 => Some(Self::OpensNamedPipe),
            81 => Some(Self::MeetsAtPipe),
            82 => Some(Self::WaitsForPipe),
            83 => Some(Self::TellsPipe),
            84 => Some(Self::LooksIntoPipe),
            85 => Some(Self::TellsMark),
            86 => Some(Self::MakesJob),
            87 => Some(Self::LimitsJob),
            88 => Some(Self::TellsJob),
            89 => Some(Self::JoinsJob),
            90 => Some(Self::IsInJob),
            91 => Some(Self::TellsMaker),
            92 => Some(Self::BindsToPort),
            93 => Some(Self::SetsModes),
            94 => Some(Self::Flushes),
            95 => Some(Self::CancelsThread),
            96 => Some(Self::NtCreateFile),
            97 => Some(Self::NtSetInformationFile),
            98 => Some(Self::TakesImage),
            99 => Some(Self::FreesImage),
            100 => Some(Self::MakesSocket),
            101 => Some(Self::ClosesSocket),
            102 => Some(Self::BindsSocket),
            103 => Some(Self::TellsSocketAddress),
            104 => Some(Self::TellsSocket),
            105 => Some(Self::SetsSocket),
            106 => Some(Self::ListensSocket),
            107 => Some(Self::BeginsToListen),
            108 => Some(Self::ConnectsSocket),
            109 => Some(Self::AcceptsSocket),
            110 => Some(Self::ReceivesFromSocket),
            111 => Some(Self::SendsToSocket),
            112 => Some(Self::ShutsSocket),
            113 => Some(Self::NtNotifyChangeDirectoryFile),
            114 => Some(Self::NtLockFile),
            115 => Some(Self::NtUnlockFile),
            _ => None,
        }
    }

    /// Returns the numeric service identifier as `u32`.
    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

impl fmt::Debug for NtServiceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NtTerminateProcess => write!(f, "NtTerminateProcess (1)"),
            Self::NtWriteFile => write!(f, "NtWriteFile (2)"),
            Self::NtClose => write!(f, "NtClose (3)"),
            Self::GoesOn => write!(f, "GoesOn (4)"),
            Self::NobodyTookIt => write!(f, "NobodyTookIt (5)"),
            Self::AddsHandler => write!(f, "AddsHandler (6)"),
            Self::RemovesHandler => write!(f, "RemovesHandler (7)"),
            Self::NextHandler => write!(f, "NextHandler (8)"),
            Self::SetsFilter => write!(f, "SetsFilter (9)"),
            Self::TellsFilter => write!(f, "TellsFilter (10)"),
            Self::MakesThread => write!(f, "MakesThread (11)"),
            Self::EndsThread => write!(f, "EndsThread (12)"),
            Self::TellsThread => write!(f, "TellsThread (13)"),
            Self::WaitsForOne => write!(f, "WaitsForOne (14)"),
            Self::Sleeps => write!(f, "Sleeps (15)"),
            Self::MakesEvent => write!(f, "MakesEvent (16)"),
            Self::SetsEvent => write!(f, "SetsEvent (17)"),
            Self::WaitsForAny => write!(f, "WaitsForAny (18)"),
            Self::MakesTimer => write!(f, "MakesTimer (19)"),
            Self::SetsTimer => write!(f, "SetsTimer (20)"),
            Self::StopsTimer => write!(f, "StopsTimer (21)"),
            Self::TellsTime => write!(f, "TellsTime (22)"),
            Self::TellsMachine => write!(f, "TellsMachine (23)"),
            Self::TellsHandle => write!(f, "TellsHandle (24)"),
            Self::CopiesHandle => write!(f, "CopiesHandle (25)"),
            Self::MakesPort => write!(f, "MakesPort (26)"),
            Self::PutsPacket => write!(f, "PutsPacket (27)"),
            Self::TakesPackets => write!(f, "TakesPackets (28)"),
            Self::StopsThread => write!(f, "StopsThread (29)"),
            Self::LetsThreadGo => write!(f, "LetsThreadGo (30)"),
            Self::TellsRegisters => write!(f, "TellsRegisters (31)"),
            Self::SetsRegisters => write!(f, "SetsRegisters (32)"),
            Self::MakesStoppedThread => write!(f, "MakesStoppedThread (33)"),
            Self::AllocatesMemory => write!(f, "AllocatesMemory (34)"),
            Self::FreesMemory => write!(f, "FreesMemory (35)"),
            Self::ProtectsMemory => write!(f, "ProtectsMemory (36)"),
            Self::TellsMemory => write!(f, "TellsMemory (37)"),
            Self::GivesRandom => write!(f, "GivesRandom (38)"),
            Self::NtReadFile => write!(f, "NtReadFile (39)"),
            Self::TellsFile => write!(f, "TellsFile (40)"),
            Self::OpensFile => write!(f, "OpensFile (41)"),
            Self::MovesInFile => write!(f, "MovesInFile (42)"),
            Self::TellsFacts => write!(f, "TellsFacts (43)"),
            Self::ListsFolder => write!(f, "ListsFolder (44)"),
            Self::KeepsFolder => write!(f, "KeepsFolder (45)"),
            Self::TellsFolder => write!(f, "TellsFolder (46)"),
            Self::EndsOthers => write!(f, "EndsOthers (47)"),
            Self::WatchesValue => write!(f, "WatchesValue (48)"),
            Self::WakesWatchers => write!(f, "WakesWatchers (49)"),
            Self::MakesMutex => write!(f, "MakesMutex (50)"),
            Self::LetsMutexGo => write!(f, "LetsMutexGo (51)"),
            Self::OpensNothing => write!(f, "OpensNothing (52)"),
            Self::TakesTurn => write!(f, "TakesTurn (53)"),
            Self::GivesTurn => write!(f, "GivesTurn (54)"),
            Self::HasDone => write!(f, "HasDone (55)"),
            Self::MakesSemaphore => write!(f, "MakesSemaphore (56)"),
            Self::LetsMoreThrough => write!(f, "LetsMoreThrough (57)"),
            Self::TellsFreeMemory => write!(f, "TellsFreeMemory (58)"),
            Self::AddsTable => write!(f, "AddsTable (59)"),
            Self::RemovesTable => write!(f, "RemovesTable (60)"),
            Self::FindsTable => write!(f, "FindsTable (61)"),
            Self::TellsVolume => write!(f, "TellsVolume (62)"),
            Self::TellsUse => write!(f, "TellsUse (63)"),
            Self::MakesPipe => write!(f, "MakesPipe (64)"),
            Self::CancelsCall => write!(f, "CancelsCall (65)"),
            Self::OpensProcess => write!(f, "OpensProcess (66)"),
            Self::TellsProcess => write!(f, "TellsProcess (67)"),
            Self::MarksHandle => write!(f, "MarksHandle (68)"),
            Self::StartsProgram => write!(f, "StartsProgram (69)"),
            Self::TellsTimes => write!(f, "TellsTimes (70)"),
            Self::TellsThreadTimes => write!(f, "TellsThreadTimes (71)"),
            Self::TellsPriority => write!(f, "TellsPriority (72)"),
            Self::SetsPriority => write!(f, "SetsPriority (73)"),
            Self::TellsThreadPriority => write!(f, "TellsThreadPriority (74)"),
            Self::SetsThreadPriority => write!(f, "SetsThreadPriority (75)"),
            Self::SeesProgram => write!(f, "SeesProgram (76)"),
            Self::TellsPath => write!(f, "TellsPath (77)"),
            Self::TellsSystem => write!(f, "TellsSystem (78)"),
            Self::MakesNamedPipe => write!(f, "MakesNamedPipe (79)"),
            Self::OpensNamedPipe => write!(f, "OpensNamedPipe (80)"),
            Self::MeetsAtPipe => write!(f, "MeetsAtPipe (81)"),
            Self::WaitsForPipe => write!(f, "WaitsForPipe (82)"),
            Self::TellsPipe => write!(f, "TellsPipe (83)"),
            Self::LooksIntoPipe => write!(f, "LooksIntoPipe (84)"),
            Self::TellsMark => write!(f, "TellsMark (85)"),
            Self::MakesJob => write!(f, "MakesJob (86)"),
            Self::LimitsJob => write!(f, "LimitsJob (87)"),
            Self::TellsJob => write!(f, "TellsJob (88)"),
            Self::JoinsJob => write!(f, "JoinsJob (89)"),
            Self::IsInJob => write!(f, "IsInJob (90)"),
            Self::TellsMaker => write!(f, "TellsMaker (91)"),
            Self::BindsToPort => write!(f, "BindsToPort (92)"),
            Self::SetsModes => write!(f, "SetsModes (93)"),
            Self::Flushes => write!(f, "Flushes (94)"),
            Self::CancelsThread => write!(f, "CancelsThread (95)"),
            Self::NtCreateFile => write!(f, "NtCreateFile (96)"),
            Self::NtSetInformationFile => write!(f, "NtSetInformationFile (97)"),
            Self::TakesImage => write!(f, "TakesImage (98)"),
            Self::FreesImage => write!(f, "FreesImage (99)"),
            Self::MakesSocket => write!(f, "MakesSocket (100)"),
            Self::ClosesSocket => write!(f, "ClosesSocket (101)"),
            Self::BindsSocket => write!(f, "BindsSocket (102)"),
            Self::TellsSocketAddress => write!(f, "TellsSocketAddress (103)"),
            Self::TellsSocket => write!(f, "TellsSocket (104)"),
            Self::SetsSocket => write!(f, "SetsSocket (105)"),
            Self::ListensSocket => write!(f, "ListensSocket (106)"),
            Self::BeginsToListen => write!(f, "BeginsToListen (107)"),
            Self::ConnectsSocket => write!(f, "ConnectsSocket (108)"),
            Self::AcceptsSocket => write!(f, "AcceptsSocket (109)"),
            Self::ReceivesFromSocket => write!(f, "ReceivesFromSocket (110)"),
            Self::SendsToSocket => write!(f, "SendsToSocket (111)"),
            Self::ShutsSocket => write!(f, "ShutsSocket (112)"),
            Self::NtNotifyChangeDirectoryFile => write!(f, "NtNotifyChangeDirectoryFile (113)"),
            Self::NtLockFile => write!(f, "NtLockFile (114)"),
            Self::NtUnlockFile => write!(f, "NtUnlockFile (115)"),
        }
    }
}

impl fmt::Display for NtServiceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NtTerminateProcess => write!(f, "NtTerminateProcess"),
            Self::NtWriteFile => write!(f, "NtWriteFile"),
            Self::NtClose => write!(f, "NtClose"),
            Self::GoesOn => write!(f, "GoesOn"),
            Self::NobodyTookIt => write!(f, "NobodyTookIt"),
            Self::AddsHandler => write!(f, "AddsHandler"),
            Self::RemovesHandler => write!(f, "RemovesHandler"),
            Self::NextHandler => write!(f, "NextHandler"),
            Self::SetsFilter => write!(f, "SetsFilter"),
            Self::TellsFilter => write!(f, "TellsFilter"),
            Self::MakesThread => write!(f, "MakesThread"),
            Self::EndsThread => write!(f, "EndsThread"),
            Self::TellsThread => write!(f, "TellsThread"),
            Self::WaitsForOne => write!(f, "WaitsForOne"),
            Self::Sleeps => write!(f, "Sleeps"),
            Self::MakesEvent => write!(f, "MakesEvent"),
            Self::SetsEvent => write!(f, "SetsEvent"),
            Self::WaitsForAny => write!(f, "WaitsForAny"),
            Self::MakesTimer => write!(f, "MakesTimer"),
            Self::SetsTimer => write!(f, "SetsTimer"),
            Self::StopsTimer => write!(f, "StopsTimer"),
            Self::TellsTime => write!(f, "TellsTime"),
            Self::TellsMachine => write!(f, "TellsMachine"),
            Self::TellsHandle => write!(f, "TellsHandle"),
            Self::CopiesHandle => write!(f, "CopiesHandle"),
            Self::MakesPort => write!(f, "MakesPort"),
            Self::PutsPacket => write!(f, "PutsPacket"),
            Self::TakesPackets => write!(f, "TakesPackets"),
            Self::StopsThread => write!(f, "StopsThread"),
            Self::LetsThreadGo => write!(f, "LetsThreadGo"),
            Self::TellsRegisters => write!(f, "TellsRegisters"),
            Self::SetsRegisters => write!(f, "SetsRegisters"),
            Self::MakesStoppedThread => write!(f, "MakesStoppedThread"),
            Self::AllocatesMemory => write!(f, "AllocatesMemory"),
            Self::FreesMemory => write!(f, "FreesMemory"),
            Self::ProtectsMemory => write!(f, "ProtectsMemory"),
            Self::TellsMemory => write!(f, "TellsMemory"),
            Self::GivesRandom => write!(f, "GivesRandom"),
            Self::NtReadFile => write!(f, "NtReadFile"),
            Self::TellsFile => write!(f, "TellsFile"),
            Self::OpensFile => write!(f, "OpensFile"),
            Self::MovesInFile => write!(f, "MovesInFile"),
            Self::TellsFacts => write!(f, "TellsFacts"),
            Self::ListsFolder => write!(f, "ListsFolder"),
            Self::KeepsFolder => write!(f, "KeepsFolder"),
            Self::TellsFolder => write!(f, "TellsFolder"),
            Self::EndsOthers => write!(f, "EndsOthers"),
            Self::WatchesValue => write!(f, "WatchesValue"),
            Self::WakesWatchers => write!(f, "WakesWatchers"),
            Self::MakesMutex => write!(f, "MakesMutex"),
            Self::LetsMutexGo => write!(f, "LetsMutexGo"),
            Self::OpensNothing => write!(f, "OpensNothing"),
            Self::TakesTurn => write!(f, "TakesTurn"),
            Self::GivesTurn => write!(f, "GivesTurn"),
            Self::HasDone => write!(f, "HasDone"),
            Self::MakesSemaphore => write!(f, "MakesSemaphore"),
            Self::LetsMoreThrough => write!(f, "LetsMoreThrough"),
            Self::TellsFreeMemory => write!(f, "TellsFreeMemory"),
            Self::AddsTable => write!(f, "AddsTable"),
            Self::RemovesTable => write!(f, "RemovesTable"),
            Self::FindsTable => write!(f, "FindsTable"),
            Self::TellsVolume => write!(f, "TellsVolume"),
            Self::TellsUse => write!(f, "TellsUse"),
            Self::MakesPipe => write!(f, "MakesPipe"),
            Self::CancelsCall => write!(f, "CancelsCall"),
            Self::OpensProcess => write!(f, "OpensProcess"),
            Self::TellsProcess => write!(f, "TellsProcess"),
            Self::MarksHandle => write!(f, "MarksHandle"),
            Self::StartsProgram => write!(f, "StartsProgram"),
            Self::TellsTimes => write!(f, "TellsTimes"),
            Self::TellsThreadTimes => write!(f, "TellsThreadTimes"),
            Self::TellsPriority => write!(f, "TellsPriority"),
            Self::SetsPriority => write!(f, "SetsPriority"),
            Self::TellsThreadPriority => write!(f, "TellsThreadPriority"),
            Self::SetsThreadPriority => write!(f, "SetsThreadPriority"),
            Self::SeesProgram => write!(f, "SeesProgram"),
            Self::TellsPath => write!(f, "TellsPath"),
            Self::TellsSystem => write!(f, "TellsSystem"),
            Self::MakesNamedPipe => write!(f, "MakesNamedPipe"),
            Self::OpensNamedPipe => write!(f, "OpensNamedPipe"),
            Self::MeetsAtPipe => write!(f, "MeetsAtPipe"),
            Self::WaitsForPipe => write!(f, "WaitsForPipe"),
            Self::TellsPipe => write!(f, "TellsPipe"),
            Self::LooksIntoPipe => write!(f, "LooksIntoPipe"),
            Self::TellsMark => write!(f, "TellsMark"),
            Self::MakesJob => write!(f, "MakesJob"),
            Self::LimitsJob => write!(f, "LimitsJob"),
            Self::TellsJob => write!(f, "TellsJob"),
            Self::JoinsJob => write!(f, "JoinsJob"),
            Self::IsInJob => write!(f, "IsInJob"),
            Self::TellsMaker => write!(f, "TellsMaker"),
            Self::BindsToPort => write!(f, "BindsToPort"),
            Self::SetsModes => write!(f, "SetsModes"),
            Self::Flushes => write!(f, "Flushes"),
            Self::CancelsThread => write!(f, "CancelsThread"),
            Self::NtCreateFile => write!(f, "NtCreateFile"),
            Self::NtSetInformationFile => write!(f, "NtSetInformationFile"),
            Self::TakesImage => write!(f, "TakesImage"),
            Self::FreesImage => write!(f, "FreesImage"),
            Self::MakesSocket => write!(f, "MakesSocket"),
            Self::ClosesSocket => write!(f, "ClosesSocket"),
            Self::BindsSocket => write!(f, "BindsSocket"),
            Self::TellsSocketAddress => write!(f, "TellsSocketAddress"),
            Self::TellsSocket => write!(f, "TellsSocket"),
            Self::SetsSocket => write!(f, "SetsSocket"),
            Self::ListensSocket => write!(f, "ListensSocket"),
            Self::BeginsToListen => write!(f, "BeginsToListen"),
            Self::ConnectsSocket => write!(f, "ConnectsSocket"),
            Self::AcceptsSocket => write!(f, "AcceptsSocket"),
            Self::ReceivesFromSocket => write!(f, "ReceivesFromSocket"),
            Self::SendsToSocket => write!(f, "SendsToSocket"),
            Self::ShutsSocket => write!(f, "ShutsSocket"),
            Self::NtNotifyChangeDirectoryFile => write!(f, "NtNotifyChangeDirectoryFile"),
            Self::NtLockFile => write!(f, "NtLockFile"),
            Self::NtUnlockFile => write!(f, "NtUnlockFile"),
        }
    }
}

impl TryFrom<u32> for NtServiceId {
    type Error = ();

    #[inline]
    fn try_from(val: u32) -> Result<Self, Self::Error> {
        Self::from_u32(val).ok_or(())
    }
}

impl From<NtServiceId> for u32 {
    #[inline]
    fn from(id: NtServiceId) -> Self {
        id.as_u32()
    }
}
