//! Gives the program its icons, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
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
