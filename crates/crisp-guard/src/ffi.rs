//! Hand-written Win32 declarations. Only what crisp-guard needs, so there is no
//! third-party binding crate to trust. Layouts follow the Windows SDK headers
//! (tlhelp32.h, psapi.h, winnt.h, iphlpapi.h, windns.h) for 64-bit Windows.
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms, dead_code)]

use core::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type BOOL = i32;

pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
pub const SYSTEM_PROCESS_INFORMATION_CLASS: u32 = 5;
pub const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;
pub const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const TOKEN_QUERY: u32 = 0x0008;
pub const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
pub const NO_ERROR: u32 = 0;

// Token information classes (winnt.h TOKEN_INFORMATION_CLASS)
pub const TOKEN_DEFAULT_DACL: i32 = 6;
pub const TOKEN_RESTRICTED_SIDS: i32 = 11;
pub const TOKEN_INTEGRITY_LEVEL: i32 = 25;
pub const DISABLE_MAX_PRIVILEGE: u32 = 1;
pub const TOKEN_IS_APP_CONTAINER: i32 = 29;

// Process mitigation policies (winnt.h PROCESS_MITIGATION_POLICY)
pub const PROCESS_DEP_POLICY: i32 = 0;
pub const PROCESS_ASLR_POLICY: i32 = 1;
pub const PROCESS_DYNAMIC_CODE_POLICY: i32 = 2;
pub const PROCESS_CONTROL_FLOW_GUARD_POLICY: i32 = 7;

// iphlpapi
pub const AF_INET: u32 = 2;
pub const AF_INET6: u32 = 23;
pub const TCP_TABLE_OWNER_PID_ALL: i32 = 5;
pub const UDP_TABLE_OWNER_PID: i32 = 1;

// windns.h
pub const DNS_TYPE_A: u16 = 0x0001;
pub const DNS_TYPE_CNAME: u16 = 0x0005;
pub const DNS_TYPE_AAAA: u16 = 0x001c;
/// Answer from the local cache only. Guarantees crisp-guard sends no DNS query.
pub const DNS_QUERY_NO_WIRE_QUERY: u32 = 0x0000_0010;
pub const DNS_FREE_FLAT: i32 = 0;
pub const DNS_FREE_RECORD_LIST: i32 = 1;

/// One process in the list from NtQuerySystemInformation, 64-bit layout, up to the parent PID
/// (the only part read here). Threads and names follow it in the same buffer.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SYSTEM_PROCESS_INFORMATION {
    pub NextEntryOffset: u32,
    pub NumberOfThreads: u32,
    pub WorkingSetPrivateSize: i64,
    pub HardFaultCount: u32,
    pub NumberOfThreadsHighWatermark: u32,
    pub CycleTime: u64,
    pub CreateTime: u64,
    pub UserTime: u64,
    pub KernelTime: u64,
    pub ImageNameLength: u16,
    pub ImageNameMaximumLength: u16,
    pub ImageNameBuffer: usize,
    pub BasePriority: i32,
    pub UniqueProcessId: usize,
    pub InheritedFromUniqueProcessId: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct PROCESS_MEMORY_COUNTERS_EX2 {
    pub cb: u32,
    pub PageFaultCount: u32,
    pub PeakWorkingSetSize: usize,
    pub WorkingSetSize: usize,
    pub QuotaPeakPagedPoolUsage: usize,
    pub QuotaPagedPoolUsage: usize,
    pub QuotaPeakNonPagedPoolUsage: usize,
    pub QuotaNonPagedPoolUsage: usize,
    pub PagefileUsage: usize,
    pub PeakPagefileUsage: usize,
    pub PrivateUsage: usize,
    pub PrivateWorkingSetSize: usize,
    pub SharedCommitUsage: u64,
}

#[repr(C)]
pub struct SID_AND_ATTRIBUTES {
    pub Sid: *mut c_void,
    pub Attributes: u32,
}

/// TOKEN_GROUPS: `GroupCount` entries follow in the same buffer.
#[repr(C)]
pub struct TOKEN_GROUPS {
    pub GroupCount: u32,
    pub Groups: [SID_AND_ATTRIBUTES; 1],
}

#[repr(C)]
pub struct TOKEN_MANDATORY_LABEL {
    pub Label: SID_AND_ATTRIBUTES,
}

#[repr(C)]
#[derive(Default)]
pub struct PROCESS_MITIGATION_DEP_POLICY {
    pub Flags: u32,
    pub Permanent: u8,
}

#[repr(C)]
pub struct MIB_TCPROW_OWNER_PID {
    pub dwState: u32,
    pub dwLocalAddr: u32,
    pub dwLocalPort: u32,
    pub dwRemoteAddr: u32,
    pub dwRemotePort: u32,
    pub dwOwningPid: u32,
}

#[repr(C)]
pub struct MIB_TCP6ROW_OWNER_PID {
    pub ucLocalAddr: [u8; 16],
    pub dwLocalScopeId: u32,
    pub dwLocalPort: u32,
    pub ucRemoteAddr: [u8; 16],
    pub dwRemoteScopeId: u32,
    pub dwRemotePort: u32,
    pub dwState: u32,
    pub dwOwningPid: u32,
}

#[repr(C)]
pub struct MIB_UDPROW_OWNER_PID {
    pub dwLocalAddr: u32,
    pub dwLocalPort: u32,
    pub dwOwningPid: u32,
}

#[repr(C)]
pub struct MIB_UDP6ROW_OWNER_PID {
    pub ucLocalAddr: [u8; 16],
    pub dwLocalScopeId: u32,
    pub dwLocalPort: u32,
    pub dwOwningPid: u32,
}

/// Entry of the (undocumented) DnsGetCacheDataTable list.
#[repr(C)]
pub struct DNS_CACHE_ENTRY {
    pub pNext: *mut DNS_CACHE_ENTRY,
    pub pszName: *const u16,
    pub wType: u16,
    pub wDataLength: u16,
    pub dwFlags: u32,
}

/// DNS_RECORDW header plus the start of its data union. A and AAAA data
/// both begin at `data`; CNAME data is a pointer at the same offset.
#[repr(C)]
pub struct DNS_RECORDW {
    pub pNext: *mut DNS_RECORDW,
    pub pName: *const u16,
    pub wType: u16,
    pub wDataLength: u16,
    pub Flags: u32,
    pub dwTtl: u32,
    pub dwReserved: u32,
    pub data: [u8; 16],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: BOOL, dwProcessId: u32) -> HANDLE;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn K32GetProcessMemoryInfo(Process: HANDLE, ppsmemCounters: *mut PROCESS_MEMORY_COUNTERS_EX2, cb: u32) -> BOOL;
    pub fn GetProcessMitigationPolicy(hProcess: HANDLE, MitigationPolicy: i32, lpBuffer: *mut c_void, dwLength: usize) -> BOOL;
    pub fn GetProcessTimes(hProcess: HANDLE, lpCreationTime: *mut u64, lpExitTime: *mut u64, lpKernelTime: *mut u64, lpUserTime: *mut u64) -> BOOL;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> HANDLE;
    pub fn GetProcAddress(hModule: HANDLE, lpProcName: *const u8) -> *mut c_void;
}

// Sandbox probe (probe.rs).
pub const PROCESS_VM_OPERATION: u32 = 0x0008;
pub const PROCESS_VM_WRITE: u32 = 0x0020;
pub const PROCESS_DUP_HANDLE: u32 = 0x0040;
pub const TOKEN_ASSIGN_PRIMARY: u32 = 0x0001;
pub const TOKEN_DUPLICATE: u32 = 0x0002;
pub const TOKEN_ADJUST_DEFAULT: u32 = 0x0080;
pub const SECURITY_IMPERSONATION: i32 = 2;
pub const TOKEN_PRIMARY: i32 = 1;
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const INFINITE: u32 = 0xFFFF_FFFF;
pub const HKEY_CURRENT_USER: HANDLE = 0x8000_0001usize as HANDLE;
pub const KEY_WRITE: u32 = 0x2_0006;
pub const SE_GROUP_INTEGRITY: u32 = 0x20;

#[repr(C)]
pub struct STARTUPINFOW {
    pub cb: u32,
    pub lpReserved: *mut u16,
    pub lpDesktop: *mut u16,
    pub lpTitle: *mut u16,
    pub dwX: u32,
    pub dwY: u32,
    pub dwXSize: u32,
    pub dwYSize: u32,
    pub dwXCountChars: u32,
    pub dwYCountChars: u32,
    pub dwFillAttribute: u32,
    pub dwFlags: u32,
    pub wShowWindow: u16,
    pub cbReserved2: u16,
    pub lpReserved2: *mut u8,
    pub hStdInput: HANDLE,
    pub hStdOutput: HANDLE,
    pub hStdError: HANDLE,
}

#[repr(C)]
pub struct PROCESS_INFORMATION {
    pub hProcess: HANDLE,
    pub hThread: HANDLE,
    pub dwProcessId: u32,
    pub dwThreadId: u32,
}

pub const PROCESS_CREATE_PROCESS: u32 = 0x0080;
pub const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
pub const PROC_THREAD_ATTRIBUTE_PARENT_PROCESS: usize = 0x0002_0000;

#[repr(C)]
pub struct STARTUPINFOEXW {
    pub StartupInfo: STARTUPINFOW,
    pub lpAttributeList: *mut c_void,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn CreateProcessW(lpApplicationName: *const u16, lpCommandLine: *mut u16, lpProcessAttributes: *mut c_void, lpThreadAttributes: *mut c_void, bInheritHandles: BOOL, dwCreationFlags: u32, lpEnvironment: *mut c_void, lpCurrentDirectory: *const u16, lpStartupInfo: *mut STARTUPINFOW, lpProcessInformation: *mut PROCESS_INFORMATION) -> BOOL;
    pub fn InitializeProcThreadAttributeList(lpAttributeList: *mut c_void, dwAttributeCount: u32, dwFlags: u32, lpSize: *mut usize) -> BOOL;
    pub fn UpdateProcThreadAttribute(lpAttributeList: *mut c_void, dwFlags: u32, Attribute: usize, lpValue: *mut c_void, cbSize: usize, lpPreviousValue: *mut c_void, lpReturnSize: *mut usize) -> BOOL;
    pub fn DeleteProcThreadAttributeList(lpAttributeList: *mut c_void);
    pub fn WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: u32) -> u32;
    pub fn GetExitCodeProcess(hProcess: HANDLE, lpExitCode: *mut u32) -> BOOL;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn TerminateProcess(hProcess: HANDLE, uExitCode: u32) -> BOOL;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn DuplicateTokenEx(hExistingToken: HANDLE, dwDesiredAccess: u32, lpTokenAttributes: *mut c_void, ImpersonationLevel: i32, TokenType: i32, phNewToken: *mut HANDLE) -> BOOL;
    pub fn CreateRestrictedToken(ExistingTokenHandle: HANDLE, Flags: u32, DisableSidCount: u32, SidsToDisable: *const SID_AND_ATTRIBUTES, DeletePrivilegeCount: u32, PrivilegesToDelete: *const c_void, RestrictedSidCount: u32, SidsToRestrict: *const SID_AND_ATTRIBUTES, NewTokenHandle: *mut HANDLE) -> BOOL;
    pub fn SetTokenInformation(TokenHandle: HANDLE, TokenInformationClass: i32, TokenInformation: *mut c_void, TokenInformationLength: u32) -> BOOL;
    pub fn ConvertStringSidToSidW(StringSid: *const u16, Sid: *mut *mut c_void) -> BOOL;
    pub fn GetLengthSid(pSid: *mut c_void) -> u32;
    pub fn CreateProcessAsUserW(hToken: HANDLE, lpApplicationName: *const u16, lpCommandLine: *mut u16, lpProcessAttributes: *mut c_void, lpThreadAttributes: *mut c_void, bInheritHandles: BOOL, dwCreationFlags: u32, lpEnvironment: *mut c_void, lpCurrentDirectory: *const u16, lpStartupInfo: *mut STARTUPINFOW, lpProcessInformation: *mut PROCESS_INFORMATION) -> BOOL;
    pub fn RegCreateKeyExW(hKey: HANDLE, lpSubKey: *const u16, Reserved: u32, lpClass: *mut u16, dwOptions: u32, samDesired: u32, lpSecurityAttributes: *mut c_void, phkResult: *mut HANDLE, lpdwDisposition: *mut u32) -> i32;
    pub fn RegCloseKey(hKey: HANDLE) -> i32;
    pub fn RegDeleteTreeW(hKey: HANDLE, lpSubKey: *const u16) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn LocalFree(hMem: *mut c_void) -> *mut c_void;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn OpenProcessToken(ProcessHandle: HANDLE, DesiredAccess: u32, TokenHandle: *mut HANDLE) -> BOOL;
    pub fn GetTokenInformation(TokenHandle: HANDLE, TokenInformationClass: i32, TokenInformation: *mut c_void, TokenInformationLength: u32, ReturnLength: *mut u32) -> BOOL;
    pub fn GetSidSubAuthorityCount(pSid: *mut c_void) -> *mut u8;
    pub fn GetSidSubAuthority(pSid: *mut c_void, nSubAuthority: u32) -> *mut u32;
    pub fn IsTokenRestricted(TokenHandle: HANDLE) -> BOOL;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    pub fn NtQuerySystemInformation(SystemInformationClass: u32, SystemInformation: *mut c_void, SystemInformationLength: u32, ReturnLength: *mut u32) -> i32;
}

#[link(name = "iphlpapi")]
unsafe extern "system" {
    pub fn GetExtendedTcpTable(pTcpTable: *mut c_void, pdwSize: *mut u32, bOrder: BOOL, ulAf: u32, TableClass: i32, Reserved: u32) -> u32;
    pub fn GetExtendedUdpTable(pUdpTable: *mut c_void, pdwSize: *mut u32, bOrder: BOOL, ulAf: u32, TableClass: i32, Reserved: u32) -> u32;
}

#[link(name = "dnsapi")]
unsafe extern "system" {
    pub fn DnsQuery_W(pszName: *const u16, wType: u16, Options: u32, pExtra: *mut c_void, ppQueryResults: *mut *mut DNS_RECORDW, pReserved: *mut c_void) -> i32;
    pub fn DnsFree(pData: *mut c_void, FreeType: i32);
}

/// Closes a handle when dropped.
pub struct Handle(pub HANDLE);

impl Handle {
    pub fn is_valid(&self) -> bool {
        !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if self.is_valid() {
            // SAFETY: the handle came from a successful Win32 call and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Encodes a Rust string as a null-terminated UTF-16 buffer.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

/// Reads a null-terminated UTF-16 string.
///
/// # Safety
/// `p` must be null or point to a null-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    // SAFETY: caller guarantees termination.
    unsafe {
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(core::slice::from_raw_parts(p, len))
    }
}

/// Opens a process for querying. Full query rights are tried first because
/// GetProcessMitigationPolicy needs them; limited rights still allow token and
/// memory reads when full rights are refused.
pub fn open_process(pid: u32) -> Option<Handle> {
    for access in [PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION] {
        // SAFETY: plain Win32 call; the result is checked before use.
        let h = Handle(unsafe { OpenProcess(access, 0, pid) });
        if h.is_valid() {
            return Some(h);
        }
    }
    None
}
