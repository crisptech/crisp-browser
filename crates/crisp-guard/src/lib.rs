//! crisp-guard: the privacy and safety monitor behind the Crisp browser's dashboard.
//!
//! It watches the browser from outside, through Windows' own records: the process
//! tree, each process's token and exploit protections, memory, and the network
//! connections each process owns. It reads names for remote servers from the
//! Windows DNS cache only, so the monitor never sends a packet of its own, and it
//! never reads page content, history, cookies or passwords.

pub mod ffi;
pub mod hosts;
pub mod json;
pub mod net;
pub mod probe;
pub mod process;
pub mod score;

use json::J;
use net::{TcpConn, UdpSocket};
use process::{Memory, Mitigations, ProcEntry, TokenFacts};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Processes that are part of a tree but not part of the browser (console hosts
/// attached to console programs). They are listed but not scored.
pub fn is_ignored(name: &str) -> bool {
    name.eq_ignore_ascii_case("conhost.exe")
}

#[derive(Debug, Clone)]
pub struct ProcReport {
    pub entry: ProcEntry,
    pub memory: Option<Memory>,
    pub token: Option<TokenFacts>,
    pub mitigations: Option<Mitigations>,
    pub cpu_ms: Option<u64>,
    pub ignored: bool,
}

#[derive(Debug, Clone)]
pub struct Endpoint {
    pub process: String,
    pub pid: u32,
    pub remote: IpAddr,
    pub port: u16,
    pub state: String,
    pub names: Vec<String>,
    pub google: bool,
    pub local_network: bool,
}

#[derive(Debug, Clone)]
pub struct IdleResult {
    pub seconds: u64,
    pub samples: u32,
    /// Distinct (address, port) pairs contacted by the browser while idle.
    pub endpoints: Vec<Endpoint>,
    /// UDP sockets the browser opened (port numbers), which may carry DNS, mDNS or QUIC.
    pub udp_ports: Vec<u16>,
    /// Names that appeared in this machine's DNS cache during the test. Other
    /// programs can add names too, so this is a hint, not part of the score.
    pub new_dns_names: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub root_pid: u32,
    pub root_name: String,
    pub unix_time: u64,
    pub processes: Vec<ProcReport>,
    pub endpoints: Vec<Endpoint>,
    pub udp: Vec<UdpSocket>,
    pub ram_cap_mb: f64,
    pub idle: Option<IdleResult>,
    pub score: score::Score,
    pub took_ms: u128,
}

impl Report {
    pub fn total_private_working_set(&self) -> u64 {
        self.processes.iter().filter_map(|p| p.memory).map(|m| m.private_working_set).sum()
    }
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn endpoints(conns: &[TcpConn], tree: &[ProcEntry], names: &HashMap<IpAddr, BTreeSet<String>>) -> Vec<Endpoint> {
    let pids: BTreeSet<u32> = tree.iter().map(|p| p.pid).collect();
    net::outbound_for(conns, &pids)
        .into_iter()
        .map(|c| {
            let n: Vec<String> = names.get(&c.remote).map(|s| s.iter().cloned().collect()).unwrap_or_default();
            Endpoint {
                process: tree.iter().find(|p| p.pid == c.pid).map(|p| p.name.clone()).unwrap_or_default(),
                pid: c.pid,
                google: n.iter().any(|h| hosts::is_google(h)),
                local_network: net::is_local_network(&c.remote),
                names: n,
                remote: c.remote,
                port: c.remote_port,
                state: net::tcp_state_name(c.state).to_string(),
            }
        })
        .collect()
}

/// Reads everything crisp-guard knows about a browser rooted at `root_pid`.
pub fn inspect(root_pid: u32, ram_cap_mb: f64, idle: Option<IdleResult>) -> Option<Report> {
    let t0 = Instant::now();
    let all = process::snapshot();
    let tree = process::tree(&all, root_pid);
    let root = tree.first()?.clone();

    let processes: Vec<ProcReport> = tree
        .iter()
        .map(|e| {
            let h = ffi::open_process(e.pid);
            ProcReport {
                entry: e.clone(),
                memory: h.as_ref().and_then(process::memory),
                token: h.as_ref().and_then(process::token),
                mitigations: h.as_ref().and_then(process::mitigations),
                cpu_ms: h.as_ref().and_then(process::cpu_ms),
                ignored: is_ignored(&e.name),
            }
        })
        .collect();

    let names = net::reverse_map_from_cache();
    let conns = net::tcp_all();
    let eps = endpoints(&conns, &tree, &names);
    let pids: BTreeSet<u32> = tree.iter().map(|p| p.pid).collect();
    let udp: Vec<UdpSocket> = net::udp_all().into_iter().filter(|u| pids.contains(&u.pid)).collect();

    let scored: Vec<&ProcReport> = processes.iter().filter(|p| !p.ignored).collect();
    let children: Vec<&&ProcReport> = scored.iter().filter(|p| p.entry.pid != root_pid).collect();
    let with_mit: Vec<&Mitigations> = scored.iter().filter_map(|p| p.mitigations.as_ref()).collect();
    let pws: u64 = scored.iter().filter_map(|p| p.memory).map(|m| m.private_working_set).sum();

    let inputs = score::Inputs {
        child_processes: children.len() as u32,
        sandboxed_children: children.iter().filter(|p| p.token.is_some_and(|t| t.sandboxed())).count() as u32,
        mitigations_on: with_mit.iter().map(|m| m.count()).sum(),
        mitigation_processes: with_mit.len() as u32,
        private_working_set_mb: pws as f64 / 1_048_576.0,
        ram_cap_mb,
        google_endpoints: eps.iter().filter(|e| e.google).count() as u32
            + idle.as_ref().map_or(0, |i| i.endpoints.iter().filter(|e| e.google).count() as u32),
        idle_endpoints: idle.as_ref().map(|i| i.endpoints.len() as u32),
    };

    Some(Report {
        root_pid,
        root_name: root.name,
        unix_time: now_unix(),
        processes,
        endpoints: eps,
        udp,
        ram_cap_mb,
        idle,
        score: score::score(&inputs),
        took_ms: t0.elapsed().as_millis(),
    })
}

/// Watches a browser tree for `seconds`, sampling connections every `interval`,
/// and returns every distinct outbound endpoint it contacted. The caller starts
/// the browser on a blank page and does not touch it.
pub fn idle_watch(root_pid: u32, seconds: u64, interval: Duration) -> IdleResult {
    let dns_before: BTreeSet<String> = net::dns_cache_names().into_iter().collect();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut seen: BTreeMap<(IpAddr, u16), TcpConn> = BTreeMap::new();
    let mut names_of_pid: HashMap<u32, String> = HashMap::new();
    let mut udp_ports = BTreeSet::new();
    let mut samples = 0u32;
    // The process list changes rarely and costs far more to read than the connection
    // tables, so it is refreshed once a second while connections are sampled every interval.
    let mut pids: BTreeSet<u32> = BTreeSet::new();
    let mut last_tree: Option<Instant> = None;
    while Instant::now() < deadline {
        if last_tree.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            let tree = process::tree(&process::snapshot(), root_pid);
            if tree.is_empty() {
                break; // browser exited
            }
            for p in &tree {
                names_of_pid.entry(p.pid).or_insert_with(|| p.name.clone());
            }
            pids = tree.iter().map(|p| p.pid).collect();
            last_tree = Some(Instant::now());
        }
        for c in net::outbound_for(&net::tcp_all(), &pids) {
            seen.entry((c.remote, c.remote_port)).or_insert(c);
        }
        for u in net::udp_all().into_iter().filter(|u| pids.contains(&u.pid)) {
            udp_ports.insert(u.local_port);
        }
        samples += 1;
        std::thread::sleep(interval);
    }
    let names = net::reverse_map_from_cache();
    let dns_after: BTreeSet<String> = net::dns_cache_names().into_iter().collect();
    let pseudo_tree: Vec<ProcEntry> = names_of_pid.iter().map(|(pid, n)| ProcEntry { pid: *pid, ppid: 0, name: n.clone(), started: 0 }).collect();
    let conns: Vec<TcpConn> = seen.into_values().collect();
    IdleResult {
        seconds,
        samples,
        endpoints: endpoints(&conns, &pseudo_tree, &names),
        udp_ports: udp_ports.into_iter().collect(),
        new_dns_names: dns_after.difference(&dns_before).cloned().collect(),
    }
}

fn mb(b: u64) -> J {
    J::Num(b as f64 / 1_048_576.0)
}

fn endpoint_json(e: &Endpoint) -> J {
    J::obj(vec![
        ("process", J::str(&e.process)),
        ("pid", J::Int(e.pid as i64)),
        ("remote", J::str(e.remote.to_string())),
        ("port", J::Int(e.port as i64)),
        ("state", J::str(&e.state)),
        ("names", J::Arr(e.names.iter().map(J::str).collect())),
        ("google", J::Bool(e.google)),
        ("localNetwork", J::Bool(e.local_network)),
    ])
}

/// The report as JSON, the format the dashboard reads.
pub fn report_json(r: &Report) -> J {
    let procs = r
        .processes
        .iter()
        .map(|p| {
            J::obj(vec![
                ("pid", J::Int(p.entry.pid as i64)),
                ("ppid", J::Int(p.entry.ppid as i64)),
                ("name", J::str(&p.entry.name)),
                ("ignored", J::Bool(p.ignored)),
                ("privateWorkingSetMB", p.memory.map_or(J::Null, |m| mb(m.private_working_set))),
                ("workingSetMB", p.memory.map_or(J::Null, |m| mb(m.working_set))),
                ("privateCommitMB", p.memory.map_or(J::Null, |m| mb(m.private_commit))),
                ("integrity", p.token.map_or(J::Null, |t| J::str(t.integrity.as_str()))),
                ("integrityRid", p.token.map_or(J::Null, |t| J::Int(t.rid as i64))),
                ("appContainer", p.token.map_or(J::Null, |t| J::Bool(t.app_container))),
                ("restricted", p.token.map_or(J::Null, |t| J::Bool(t.restricted))),
                ("sandboxed", p.token.map_or(J::Null, |t| J::Bool(t.sandboxed()))),
                (
                    "mitigations",
                    p.mitigations.map_or(J::Null, |m| {
                        J::obj(vec![("dep", J::Bool(m.dep)), ("aslr", J::Bool(m.aslr)), ("cfg", J::Bool(m.cfg)), ("noDynamicCode", J::Bool(m.no_dynamic_code))])
                    }),
                ),
                ("cpuMs", p.cpu_ms.map_or(J::Null, |c| J::Int(c as i64))),
            ])
        })
        .collect();
    let cats = r
        .score
        .categories
        .iter()
        .map(|c| {
            J::obj(vec![("key", J::str(c.key)), ("name", J::str(c.name)), ("points", J::Num(c.points)), ("max", J::Num(c.max)), ("measured", J::Bool(c.measured)), ("detail", J::str(&c.detail))])
        })
        .collect();
    let idle = r.idle.as_ref().map_or(J::Null, |i| {
        J::obj(vec![
            ("seconds", J::Int(i.seconds as i64)),
            ("samples", J::Int(i.samples as i64)),
            ("endpoints", J::Arr(i.endpoints.iter().map(endpoint_json).collect())),
            ("udpPorts", J::Arr(i.udp_ports.iter().map(|p| J::Int(*p as i64)).collect())),
            ("newDnsNamesOnMachine", J::Arr(i.new_dns_names.iter().map(J::str).collect())),
        ])
    });
    J::obj(vec![
        ("tool", J::str(concat!("crisp-guard ", env!("CARGO_PKG_VERSION")))),
        ("unixTime", J::Int(r.unix_time as i64)),
        ("rootPid", J::Int(r.root_pid as i64)),
        ("rootName", J::str(&r.root_name)),
        ("score", J::Int(r.score.total as i64)),
        ("categories", J::Arr(cats)),
        ("ramCapMB", J::Num(r.ram_cap_mb)),
        ("totalPrivateWorkingSetMB", mb(r.total_private_working_set())),
        ("processes", J::Arr(procs)),
        ("connections", J::Arr(r.endpoints.iter().map(endpoint_json).collect())),
        ("udpPorts", J::Arr(r.udp.iter().map(|u| J::Int(u.local_port as i64)).collect())),
        ("idle", idle),
        ("inspectMs", J::Int(r.took_ms as i64)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_own_process_tree() {
        let me = std::process::id();
        let r = inspect(me, 1000.0, None).expect("report");
        assert_eq!(r.root_pid, me);
        assert!(r.total_private_working_set() > 0);
        assert!(r.score.total <= 100);
        let j = report_json(&r).pretty();
        assert!(j.contains("\"score\":") && j.contains("\"categories\":"));
        // No idle test ran, so that category must be marked unmeasured.
        assert!(r.score.categories.iter().any(|c| c.key == "idle" && !c.measured));
    }

    #[test]
    fn idle_watch_sees_a_child_connection() {
        // A child process that holds a TCP connection to a local listener. Loopback is
        // excluded from outbound traffic, so the watch must report zero endpoints.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("$c = New-Object Net.Sockets.TcpClient('127.0.0.1', {port}); Start-Sleep 4; $c.Close()")])
            .spawn()
            .unwrap();
        let _ = l.accept();
        let r = idle_watch(std::process::id(), 2, Duration::from_millis(200));
        child.kill().ok();
        child.wait().ok();
        assert!(r.samples >= 5, "sampled {} times", r.samples);
        assert!(r.endpoints.is_empty(), "loopback must not count as outbound: {:?}", r.endpoints);
    }
}

#[cfg(test)]
mod cost {
    //! Run with: cargo test --release cost -- --ignored --nocapture
    use super::*;

    #[test]
    #[ignore]
    fn cost_of_each_sample_step() {
        let n = 200u32;
        let t = Instant::now();
        for _ in 0..n {
            std::hint::black_box(process::snapshot());
        }
        let snap_us = t.elapsed().as_micros() / n as u128;
        let all = process::snapshot();
        let t = Instant::now();
        for _ in 0..n {
            std::hint::black_box(process::tree(&all, std::process::id()));
        }
        let tree_us = t.elapsed().as_micros() / n as u128;
        let t = Instant::now();
        for _ in 0..n {
            std::hint::black_box(net::tcp_all());
        }
        let tcp_us = t.elapsed().as_micros() / n as u128;
        let t = Instant::now();
        for _ in 0..n {
            std::hint::black_box(net::udp_all());
        }
        let udp_us = t.elapsed().as_micros() / n as u128;
        println!("per call: snapshot {snap_us} us, tree walk {tree_us} us, tcp table {tcp_us} us, udp table {udp_us} us");
    }
}
