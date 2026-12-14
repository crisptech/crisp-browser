//! Starts real test copies of crisp-guard.exe (about 1 s). At Low integrity, writes to user
//! folders, the registry and this (Medium) process are refused; reading and connecting still
//! work. With the test's own token everything is allowed.

use crisp_guard::probe::{cleanup_registry, own_token_at_integrity, own_token, run_as, SECRET};
use std::net::TcpListener;
use std::path::Path;

#[test]
fn low_integrity_copy_is_refused_writes() {
    let exe = Path::new(env!("CARGO_BIN_EXE_crisp-guard"));
    let dir = std::env::temp_dir().join(format!("crisp-guard-probe-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("existing.txt"), SECRET).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let me = std::process::id();

    let low = run_as(exe, &own_token_at_integrity(0x1000).unwrap(), &dir, me, port);
    cleanup_registry();
    let own = run_as(exe, &own_token().unwrap(), &dir, me, port);
    cleanup_registry();
    let _ = std::fs::remove_dir_all(&dir);

    // writeFile, readFile, writeRegistry, writeBrowserMemory, takeBrowserHandles, startProgram, connectOut
    assert_eq!(low.unwrap(), vec![false, true, false, false, false, true, true]);
    assert_eq!(own.unwrap(), vec![true; 7]);
}
