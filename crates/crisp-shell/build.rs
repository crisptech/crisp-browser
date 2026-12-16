//! Records when crisp.exe was built, so it can say how old it is without asking any server.

fn main() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    println!("cargo:rustc-env=CRISP_BUILD_UNIX={now}");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=update-key.pub");
    println!("cargo:rerun-if-env-changed=CRISP_VERSION_OVERRIDE");
}
