//! Records when crisp.exe was built, so it can say how old it is without asking any server, and embeds
//! crisp.exe.manifest (Windows 10 and 11 support, so the user agent says "Windows NT 10.0").

fn main() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("crisp.exe.manifest");
    println!("cargo:rustc-link-arg-bin=crisp=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=crisp=/MANIFESTINPUT:{}", manifest.display());
    println!("cargo:rerun-if-changed=crisp.exe.manifest");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    println!("cargo:rustc-env=CRISP_BUILD_UNIX={now}");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=update-key.pub");
    println!("cargo:rerun-if-env-changed=CRISP_VERSION_OVERRIDE");
}
