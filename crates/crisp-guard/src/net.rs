//! Network facts: which remote endpoints each process is connected to (TCP),
//! which UDP sockets it holds, and names for remote addresses taken from the
//! Windows DNS cache only. crisp-guard itself never sends a packet.

use crate::ffi::*;
use core::ffi::c_void;
use core::mem::size_of;
use std::collections::{BTreeSet, HashMap};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TcpConn {
    pub pid: u32,
    pub remote: IpAddr,
    pub remote_port: u16,
    pub local_port: u16,
    pub state: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UdpSocket {
    pub pid: u32,
    pub local: IpAddr,
    pub local_port: u16,
}

pub fn tcp_state_name(s: u32) -> &'static str {
    match s {
        1 => "closed",
        2 => "listen",
        3 => "syn-sent",
        4 => "syn-received",
        5 => "established",
        6 => "fin-wait-1",
        7 => "fin-wait-2",
        8 => "close-wait",
        9 => "closing",
        10 => "last-ack",
        11 => "time-wait",
        12 => "delete-tcb",
        _ => "unknown",
    }
}

/// Port fields hold the port in network byte order in their low 16 bits.
fn port(dw: u32) -> u16 {
    u16::from_be((dw & 0xffff) as u16)
}

/// IPv4 fields hold the address bytes in network order as laid out in memory.
fn v4(dw: u32) -> Ipv4Addr {
    Ipv4Addr::from(dw.to_ne_bytes())
}

/// Calls a GetExtended*Table function, growing the buffer until it fits.
fn table(f: impl Fn(*mut c_void, *mut u32) -> u32) -> Option<Vec<u32>> {
    let mut size = 16 * 1024u32;
    for _ in 0..8 {
        // u32 backing keeps the rows correctly aligned.
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let mut sz = (buf.len() * 4) as u32;
        let rc = f(buf.as_mut_ptr() as *mut c_void, &mut sz);
        if rc == NO_ERROR {
            return Some(buf);
        }
        if rc != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
        size = sz + 4096;
    }
    None
}

/// Rows of a table buffer: entry count first, then `count` rows of type T.
///
/// # Safety
/// `buf` must hold a table whose rows are of type T.
unsafe fn rows<T>(buf: &[u32]) -> &[T] {
    let n = buf[0] as usize;
    let avail = (buf.len() * 4 - 4) / size_of::<T>();
    // SAFETY: rows start right after the count; length clamped to the buffer.
    unsafe { core::slice::from_raw_parts(buf.as_ptr().add(1) as *const T, n.min(avail)) }
}

/// All TCP connections on the machine with their owning process.
pub fn tcp_all() -> Vec<TcpConn> {
    let mut out = Vec::new();
    // SAFETY: table() supplies a buffer of the reported size; rows() reads within it.
    unsafe {
        if let Some(b) = table(|p, s| GetExtendedTcpTable(p, s, 0, AF_INET, TCP_TABLE_OWNER_PID_ALL, 0)) {
            for r in rows::<MIB_TCPROW_OWNER_PID>(&b) {
                out.push(TcpConn { pid: r.dwOwningPid, remote: IpAddr::V4(v4(r.dwRemoteAddr)), remote_port: port(r.dwRemotePort), local_port: port(r.dwLocalPort), state: r.dwState });
            }
        }
        if let Some(b) = table(|p, s| GetExtendedTcpTable(p, s, 0, AF_INET6, TCP_TABLE_OWNER_PID_ALL, 0)) {
            for r in rows::<MIB_TCP6ROW_OWNER_PID>(&b) {
                out.push(TcpConn { pid: r.dwOwningPid, remote: IpAddr::V6(Ipv6Addr::from(r.ucRemoteAddr)), remote_port: port(r.dwRemotePort), local_port: port(r.dwLocalPort), state: r.dwState });
            }
        }
    }
    out
}

/// All UDP sockets on the machine with their owning process.
pub fn udp_all() -> Vec<UdpSocket> {
    let mut out = Vec::new();
    // SAFETY: as in tcp_all.
    unsafe {
        if let Some(b) = table(|p, s| GetExtendedUdpTable(p, s, 0, AF_INET, UDP_TABLE_OWNER_PID, 0)) {
            for r in rows::<MIB_UDPROW_OWNER_PID>(&b) {
                out.push(UdpSocket { pid: r.dwOwningPid, local: IpAddr::V4(v4(r.dwLocalAddr)), local_port: port(r.dwLocalPort) });
            }
        }
        if let Some(b) = table(|p, s| GetExtendedUdpTable(p, s, 0, AF_INET6, UDP_TABLE_OWNER_PID, 0)) {
            for r in rows::<MIB_UDP6ROW_OWNER_PID>(&b) {
                out.push(UdpSocket { pid: r.dwOwningPid, local: IpAddr::V6(Ipv6Addr::from(r.ucLocalAddr)), local_port: port(r.dwLocalPort) });
            }
        }
    }
    out
}

/// True for addresses that never leave the machine.
pub fn is_loopback_or_unspecified(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_loopback() || a.is_unspecified(),
        IpAddr::V6(a) => {
            a.is_loopback() || a.is_unspecified() || a.to_ipv4_mapped().is_some_and(|m| m.is_loopback() || m.is_unspecified())
        }
    }
}

/// True for private home or office network ranges (RFC 1918, link-local, ULA).
pub fn is_local_network(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_link_local(),
        IpAddr::V6(a) => (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80,
    }
}

/// Remote endpoints that leave the machine, for the given processes.
/// Listening sockets and loopback traffic are ignored.
pub fn outbound_for(conns: &[TcpConn], pids: &BTreeSet<u32>) -> Vec<TcpConn> {
    let mut v: Vec<TcpConn> = conns
        .iter()
        .filter(|c| pids.contains(&c.pid) && c.state != 2 && !is_loopback_or_unspecified(&c.remote))
        .cloned()
        .collect();
    v.sort();
    v.dedup();
    v
}

type DnsGetCacheDataTableFn = unsafe extern "system" fn(*mut *mut DNS_CACHE_ENTRY) -> BOOL;

/// Names currently in the Windows DNS cache. Uses dnsapi's undocumented
/// DnsGetCacheDataTable, looked up at run time so a future Windows without it
/// degrades to "no names" instead of failing to start.
pub fn dns_cache_names() -> Vec<String> {
    let mut names = BTreeSet::new();
    // SAFETY: the function pointer comes from GetProcAddress on dnsapi.dll and
    // has the documented-by-practice signature; each list entry is freed once.
    unsafe {
        let lib = LoadLibraryW(wide("dnsapi.dll").as_ptr());
        if lib.is_null() {
            return Vec::new();
        }
        let f = GetProcAddress(lib, c"DnsGetCacheDataTable".as_ptr() as *const u8);
        if f.is_null() {
            return Vec::new();
        }
        let f: DnsGetCacheDataTableFn = core::mem::transmute(f);
        let mut head: *mut DNS_CACHE_ENTRY = core::ptr::null_mut();
        if f(&mut head) == 0 {
            return Vec::new();
        }
        let mut cur = head;
        while !cur.is_null() {
            let next = (*cur).pNext;
            let name = from_wide_ptr((*cur).pszName);
            if !name.is_empty() {
                names.insert(name.to_ascii_lowercase());
            }
            DnsFree((*cur).pszName as *mut c_void, DNS_FREE_FLAT);
            DnsFree(cur as *mut c_void, DNS_FREE_FLAT);
            cur = next;
        }
    }
    names.into_iter().collect()
}

/// Addresses for a name, answered from the local cache only (no network query).
pub fn cached_addresses(name: &str) -> Vec<IpAddr> {
    let mut out = Vec::new();
    let w = wide(name);
    for ty in [DNS_TYPE_A, DNS_TYPE_AAAA] {
        let mut rec: *mut DNS_RECORDW = core::ptr::null_mut();
        // SAFETY: DNS_QUERY_NO_WIRE_QUERY keeps this inside the cache; the record
        // list is walked read-only and freed once with the matching free type.
        unsafe {
            let rc = DnsQuery_W(w.as_ptr(), ty, DNS_QUERY_NO_WIRE_QUERY, core::ptr::null_mut(), &mut rec, core::ptr::null_mut());
            if rc != 0 || rec.is_null() {
                continue;
            }
            let mut cur = rec;
            while !cur.is_null() {
                let r = &*cur;
                if r.wType == DNS_TYPE_A {
                    out.push(IpAddr::V4(Ipv4Addr::new(r.data[0], r.data[1], r.data[2], r.data[3])));
                } else if r.wType == DNS_TYPE_AAAA {
                    out.push(IpAddr::V6(Ipv6Addr::from(r.data)));
                }
                cur = r.pNext;
            }
            DnsFree(rec as *mut c_void, DNS_FREE_RECORD_LIST);
        }
    }
    out
}

/// Map from address to every cached name that resolves to it.
pub fn reverse_map_from_cache() -> HashMap<IpAddr, BTreeSet<String>> {
    let mut map: HashMap<IpAddr, BTreeSet<String>> = HashMap::new();
    for name in dns_cache_names() {
        for ip in cached_addresses(&name) {
            map.entry(ip).or_default().insert(name.clone());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn port_and_address_decoding() {
        // Port 443 stored big-endian in the low 16 bits: bytes 0x01 0xBB.
        assert_eq!(port(u32::from(u16::from_ne_bytes([0x01, 0xBB]))), 443);
        assert_eq!(v4(u32::from_ne_bytes([93, 184, 216, 34])), Ipv4Addr::new(93, 184, 216, 34));
    }

    #[test]
    fn classifies_local_and_loopback() {
        assert!(is_loopback_or_unspecified(&"127.0.0.1".parse().unwrap()));
        assert!(is_loopback_or_unspecified(&"::1".parse().unwrap()));
        assert!(is_loopback_or_unspecified(&"::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_loopback_or_unspecified(&"1.1.1.1".parse().unwrap()));
        assert!(is_local_network(&"192.168.1.20".parse().unwrap()));
        assert!(is_local_network(&"fe80::1".parse().unwrap()));
        assert!(!is_local_network(&"9.9.9.9".parse().unwrap()));
    }

    #[test]
    fn sees_own_tcp_connection() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port_no = l.local_addr().unwrap().port();
        let mut c = TcpStream::connect(("127.0.0.1", port_no)).unwrap();
        let (mut s, _) = l.accept().unwrap();
        c.write_all(b"x").unwrap();
        let mut b = [0u8; 1];
        s.read_exact(&mut b).unwrap();
        let me = std::process::id();
        let all = tcp_all();
        assert!(
            all.iter().any(|t| t.pid == me && t.remote_port == port_no && t.state == 5),
            "own established connection to port {port_no} not found among {} rows",
            all.len()
        );
        // Loopback must be filtered out of outbound traffic.
        let pids = BTreeSet::from([me]);
        assert!(outbound_for(&all, &pids).iter().all(|t| t.remote_port != port_no));
    }

    #[test]
    fn sees_own_udp_socket() {
        let u = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let p = u.local_addr().unwrap().port();
        let me = std::process::id();
        assert!(udp_all().iter().any(|s| s.pid == me && s.local_port == p));
    }

    #[test]
    fn dns_cache_is_readable_without_network() {
        // Reading the cache must not fail; contents depend on the machine.
        let names = dns_cache_names();
        for n in names.iter().take(5) {
            let _ = cached_addresses(n);
        }
    }
}
