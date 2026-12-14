//! Process facts read from Windows: the process tree, memory, token
//! (integrity level, AppContainer, restricted) and exploit mitigations.

use crate::ffi::*;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcEntry {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
}

/// Snapshot of every process on the machine.
pub fn snapshot() -> Vec<ProcEntry> {
    let mut out = Vec::new();
    // SAFETY: snapshot handle is checked and closed by `Handle`; the entry struct
    // is initialised with its size as the API requires.
    unsafe {
        let snap = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
        if !snap.is_valid() {
            return out;
        }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap.0, &mut e) != 0 {
            loop {
                out.push(ProcEntry { pid: e.th32ProcessID, ppid: e.th32ParentProcessID, name: from_wide_array(&e.szExeFile) });
                if Process32NextW(snap.0, &mut e) == 0 {
                    break;
                }
            }
        }
    }
    out
}

/// The root and all its descendants, root first, breadth-first.
/// Windows reuses PIDs, so a child only counts if its parent was seen first.
pub fn tree(all: &[ProcEntry], root: u32) -> Vec<ProcEntry> {
    let Some(r) = all.iter().find(|p| p.pid == root) else { return Vec::new() };
    let mut children: std::collections::HashMap<u32, Vec<&ProcEntry>> = std::collections::HashMap::with_capacity(all.len());
    for p in all.iter().filter(|p| p.pid != p.ppid) {
        children.entry(p.ppid).or_default().push(p);
    }
    let mut seen = std::collections::HashSet::from([r.pid]);
    let mut out = vec![r.clone()];
    let mut i = 0;
    while i < out.len() {
        if let Some(kids) = children.get(&out[i].pid) {
            for k in kids {
                if seen.insert(k.pid) {
                    out.push((*k).clone());
                }
            }
        }
        i += 1;
    }
    out
}

/// Top-level processes with this executable name (their parent has a different name).
pub fn roots_by_name(all: &[ProcEntry], exe: &str) -> Vec<u32> {
    let is = |p: &ProcEntry| p.name.eq_ignore_ascii_case(exe);
    all.iter()
        .filter(|p| is(p) && !all.iter().any(|q| q.pid == p.ppid && is(q)))
        .map(|p| p.pid)
        .collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Memory {
    /// What Task Manager's "Memory" column shows.
    pub private_working_set: u64,
    pub working_set: u64,
    pub private_commit: u64,
}

pub fn memory(h: &Handle) -> Option<Memory> {
    let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    // SAFETY: buffer is the size we pass.
    let ok = unsafe { K32GetProcessMemoryInfo(h.0, &mut c, c.cb) };
    (ok != 0).then_some(Memory {
        private_working_set: c.PrivateWorkingSetSize as u64,
        working_set: c.WorkingSetSize as u64,
        private_commit: c.PrivateUsage as u64,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Integrity {
    Untrusted,
    Low,
    Medium,
    MediumPlus,
    High,
    System,
    Protected,
}

impl Integrity {
    pub fn from_rid(rid: u32) -> Integrity {
        match rid {
            r if r < 0x1000 => Integrity::Untrusted,
            r if r < 0x2000 => Integrity::Low,
            r if r < 0x2100 => Integrity::Medium,
            r if r < 0x3000 => Integrity::MediumPlus,
            r if r < 0x4000 => Integrity::High,
            r if r < 0x5000 => Integrity::System,
            _ => Integrity::Protected,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Integrity::Untrusted => "Untrusted",
            Integrity::Low => "Low",
            Integrity::Medium => "Medium",
            Integrity::MediumPlus => "Medium+",
            Integrity::High => "High",
            Integrity::System => "System",
            Integrity::Protected => "Protected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenFacts {
    pub integrity: Integrity,
    pub rid: u32,
    pub app_container: bool,
    pub restricted: bool,
}

impl TokenFacts {
    /// Sandboxed means a page exploit cannot act with the user's full rights.
    pub fn sandboxed(&self) -> bool {
        self.integrity < Integrity::Medium || self.app_container
    }
}

pub fn token(h: &Handle) -> Option<TokenFacts> {
    // SAFETY: every out-pointer points at a live buffer of the size given; the
    // SID pointer is read only while `buf` is alive.
    unsafe {
        let mut t: HANDLE = core::ptr::null_mut();
        if OpenProcessToken(h.0, TOKEN_QUERY, &mut t) == 0 {
            return None;
        }
        let t = Handle(t);
        // u64 backing gives the 8-byte alignment TOKEN_MANDATORY_LABEL needs.
        let mut buf = [0u64; 32];
        let mut len = 0u32;
        if GetTokenInformation(t.0, TOKEN_INTEGRITY_LEVEL, buf.as_mut_ptr() as *mut c_void, size_of_val(&buf) as u32, &mut len) == 0 {
            return None;
        }
        let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid) as u32;
        if count == 0 {
            return None;
        }
        let rid = *GetSidSubAuthority(sid, count - 1);
        let mut ac = 0u32;
        let ac_ok = GetTokenInformation(t.0, TOKEN_IS_APP_CONTAINER, &mut ac as *mut u32 as *mut c_void, 4, &mut len) != 0;
        Some(TokenFacts {
            integrity: Integrity::from_rid(rid),
            rid,
            app_container: ac_ok && ac != 0,
            restricted: IsTokenRestricted(t.0) != 0,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mitigations {
    /// Data Execution Prevention: data pages cannot run as code.
    pub dep: bool,
    /// Address randomisation with bottom-up and high-entropy layout.
    pub aslr: bool,
    /// Control Flow Guard: indirect calls are checked.
    pub cfg: bool,
    /// Arbitrary Code Guard: the process cannot create new executable code.
    pub no_dynamic_code: bool,
}

impl Mitigations {
    pub fn count(&self) -> u32 {
        [self.dep, self.aslr, self.cfg, self.no_dynamic_code].iter().filter(|&&b| b).count() as u32
    }
}

fn policy_u32(h: &Handle, policy: i32) -> Option<u32> {
    let mut v = 0u32;
    // SAFETY: 4-byte buffer for a DWORD-sized policy.
    let ok = unsafe { GetProcessMitigationPolicy(h.0, policy, &mut v as *mut u32 as *mut c_void, 4) };
    (ok != 0).then_some(v)
}

pub fn mitigations(h: &Handle) -> Option<Mitigations> {
    let mut dep = PROCESS_MITIGATION_DEP_POLICY::default();
    // SAFETY: buffer matches the DEP policy struct size.
    let dep_ok = unsafe {
        GetProcessMitigationPolicy(h.0, PROCESS_DEP_POLICY, &mut dep as *mut _ as *mut c_void, size_of::<PROCESS_MITIGATION_DEP_POLICY>())
    } != 0;
    let aslr = policy_u32(h, PROCESS_ASLR_POLICY)?;
    let dyn_code = policy_u32(h, PROCESS_DYNAMIC_CODE_POLICY)?;
    let cfg = policy_u32(h, PROCESS_CONTROL_FLOW_GUARD_POLICY)?;
    Some(Mitigations {
        // On 64-bit Windows DEP is always on and cannot be turned off; the query
        // reports it with the Enable bit (and Permanent) set.
        dep: dep_ok && (dep.Flags & 1 != 0 || dep.Permanent != 0),
        aslr: aslr & 0b001 != 0 && aslr & 0b100 != 0,
        cfg: cfg & 1 != 0,
        no_dynamic_code: dyn_code & 1 != 0,
    })
}

/// Total CPU time (user + kernel) in milliseconds.
pub fn cpu_ms(h: &Handle) -> Option<u64> {
    let (mut c, mut e, mut k, mut u) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: FILETIMEs are 64-bit values; out-pointers are valid.
    let ok = unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) };
    (ok != 0).then_some((k + u) / 10_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, ppid: u32, name: &str) -> ProcEntry {
        ProcEntry { pid, ppid, name: name.into() }
    }

    #[test]
    fn tree_collects_descendants_only() {
        let all = vec![p(1, 0, "root.exe"), p(2, 1, "child.exe"), p(3, 2, "grandchild.exe"), p(4, 9, "other.exe"), p(5, 1, "child2.exe")];
        let pids: Vec<u32> = tree(&all, 1).iter().map(|e| e.pid).collect();
        assert_eq!(pids, vec![1, 2, 5, 3]);
        assert!(tree(&all, 42).is_empty());
    }

    #[test]
    fn tree_survives_parent_cycles() {
        // A reused PID can make a process look like its own ancestor.
        let all = vec![p(1, 2, "a.exe"), p(2, 1, "b.exe")];
        assert_eq!(tree(&all, 1).len(), 2);
    }

    #[test]
    fn roots_by_name_skips_child_copies() {
        let all = vec![p(10, 1, "brave.exe"), p(11, 10, "brave.exe"), p(12, 10, "brave.exe"), p(20, 1, "brave.exe")];
        assert_eq!(roots_by_name(&all, "BRAVE.EXE"), vec![10, 20]);
    }

    #[test]
    fn integrity_levels_map_from_rids() {
        assert_eq!(Integrity::from_rid(0x0000), Integrity::Untrusted);
        assert_eq!(Integrity::from_rid(0x1000), Integrity::Low);
        assert_eq!(Integrity::from_rid(0x2000), Integrity::Medium);
        assert_eq!(Integrity::from_rid(0x3000), Integrity::High);
        assert_eq!(Integrity::from_rid(0x4000), Integrity::System);
    }

    #[test]
    fn sandboxed_means_below_medium_or_appcontainer() {
        let t = |i, ac| TokenFacts { integrity: i, rid: 0, app_container: ac, restricted: false };
        assert!(t(Integrity::Untrusted, false).sandboxed());
        assert!(t(Integrity::Low, false).sandboxed());
        assert!(!t(Integrity::Medium, false).sandboxed());
        assert!(t(Integrity::Medium, true).sandboxed());
    }

    #[test]
    fn reads_own_process() {
        let me = std::process::id();
        let all = snapshot();
        assert!(all.iter().any(|e| e.pid == me), "own pid missing from snapshot");
        let h = open_process(me).expect("open own process");
        let m = memory(&h).expect("memory");
        assert!(m.private_working_set > 0 && m.working_set >= m.private_working_set);
        let t = token(&h).expect("token");
        assert!(t.integrity >= Integrity::Medium, "test runs as a normal user process");
        let mit = mitigations(&h).expect("mitigations");
        assert!(mit.dep, "DEP is always on for 64-bit processes");
        assert!(cpu_ms(&h).is_some());
    }

    #[test]
    fn finds_spawned_child() {
        let mut child = std::process::Command::new("cmd").args(["/c", "ping", "-n", "3", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let me = std::process::id();
        let t = tree(&snapshot(), me);
        let found = t.iter().any(|e| e.pid == child.id());
        child.kill().ok();
        child.wait().ok();
        assert!(found, "spawned child not in tree");
    }
}
