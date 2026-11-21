// SPDX-License-Identifier: GPL-3.0-or-later
//! Compiles the canonical application icon into a relocatable GTK resource.

/// Rebuilds the icon resource whenever its manifest or canonical SVG changes.
fn main() {
    println!("cargo:rerun-if-changed=resources/bezziator.gresource.xml");
    println!("cargo:rerun-if-changed=../../assets/appicon.svg");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let status = std::process::Command::new("glib-compile-resources")
        .arg("--sourcedir=resources")
        .arg("--target")
        .arg(output.join("bezziator.gresource"))
        .arg("resources/bezziator.gresource.xml")
        .status()
        .expect("GTK development dependencies provide glib-compile-resources");
    assert!(
        status.success(),
        "Bezziator icon resource compilation failed"
    );
}
