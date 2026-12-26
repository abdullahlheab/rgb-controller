//! Puts the logo in the program file, so that its shortcuts and the taskbar show it.

use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let icon = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/icon.ico");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let (script, resource) = (out.join("icon.rc"), out.join("icon.res"));
    // The number is the one that `main.rs` loads the logo by.
    let text = format!(
        "1 ICON \"{}\"\n",
        icon.display().to_string().replace('\\', "/")
    );
    fs::write(&script, text).unwrap();

    let status = Command::new(resource_compiler())
        .args(["/nologo", "/fo"])
        .args([&resource, &script])
        .status()
        .expect("rc.exe did not start");
    assert!(status.success(), "rc.exe could not read the logo");
    println!("cargo:rustc-link-arg-bins={}", resource.display());
}

/// The newest `rc.exe` of the Windows SDK, which Rust's MSVC toolchain needs anyway.
fn resource_compiler() -> PathBuf {
    let kits = PathBuf::from(env::var("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    fs::read_dir(kits)
        .expect("the Windows SDK is not installed")
        .flatten()
        .map(|version| version.path().join("x64/rc.exe"))
        .filter(|path| path.exists())
        .max()
        .expect("the Windows SDK has no rc.exe")
}
