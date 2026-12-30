//! Gives the program its icons, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    dark();
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/nova-desktop.ico")
        .set_manifest_file("res/nova-desktop.manifest")
        .set("ProductName", "Nova Desktop")
        .set("FileDescription", "Nova Desktop")
        .set("CompanyName", "Nova Desktop")
        .set("OriginalFilename", "nova-desktop.exe")
        .set("InternalName", "nova-desktop")
        .set("LegalCopyright", "Nova Desktop contributors, Smooth contributors, GPL-3.0. Files and Task Manager: (c) 2026 Lemxy, MIT or Apache-2.0");
    // The windows of the file manager, one icon for each look: see winrust_common::icons.
    for look in 0..8 {
        r.set_icon_with_id(&format!("res/files/c{look}.ico"), &(120 + look).to_string());
    }
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
/// The library for `dark.rs` goes into the program: `cargo build -p nova-dark` with the same profile makes it, before this.
/// Without it the program does without that switch.
fn dark() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    // target/<profile>/build/…/out: how deep it is depends on the version of cargo.
    let build = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).expect("a build folder");
    let made = build.with_file_name("nova_dark.dll");
    println!("cargo:rerun-if-changed={}", made.display());
    let library = std::fs::read(made).unwrap_or_default();
    if library.is_empty() {
        println!("cargo:warning=without the dark look for old windows: build nova-dark first");
    }
    std::fs::write(out.join("dark.dll"), library).unwrap();
}
