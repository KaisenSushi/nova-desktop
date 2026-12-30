//! Which programs are made dark. Nova looks here before it loads anything, and the library itself once more.

/// All of them in the folder of Windows.
pub const TOOLS: &[&str] = &[
    "mmc.exe", "regedit.exe", "control.exe", "rundll32.exe", "msinfo32.exe", "cleanmgr.exe", "dfrgui.exe", "msconfig.exe", "dxdiag.exe", "odbcad32.exe",
    "perfmon.exe", "resmon.exe", "eudcedit.exe", "charmap.exe", "fsquirt.exe", "colorcpl.exe", "optionalfeatures.exe", "systempropertiesadvanced.exe",
    "systempropertiescomputername.exe", "systempropertieshardware.exe", "systempropertiesperformance.exe", "systempropertiesprotection.exe", "systempropertiesremote.exe",
];
/// Is the program at this path one of them, and Windows' own?
pub fn listed(path: &str, windows: &str) -> bool {
    let (path, windows) = (path.to_lowercase(), windows.trim_end_matches('\\').to_lowercase());
    let Some(rest) = path.strip_prefix(&windows).and_then(|r| r.strip_prefix('\\')) else { return false };
    TOOLS.contains(&rest.strip_prefix("system32\\").unwrap_or(rest))
}
/// Explorer shows the pages of the Control Panel, and may do so in a program that has nothing else to do. The one that
/// is the desktop, with all its folders, is left alone.
pub fn host(path: &str, windows: &str, line: &str) -> bool {
    path.eq_ignore_ascii_case(&format!("{}\\explorer.exe", windows.trim_end_matches('\\'))) && line.to_lowercase().contains(" /factory,{")
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_tools_of_windows() {
        let w = r"C:\Windows";
        for p in [r"C:\Windows\System32\mmc.exe", r"c:\windows\regedit.exe", r"C:\WINDOWS\system32\rundll32.exe"] {
            assert!(super::listed(p, w), "{p}");
        }
        for p in [r"C:\Games\mmc.exe", r"C:\Windows\explorer.exe", r"C:\WindowsX\System32\mmc.exe", r"C:\Windows\System32\evil\mmc.exe", r"C:\Riot Games\VALORANT\live\VALORANT.exe", r"C:\Windows\Temp\regedit.exe", ""] {
            assert!(!super::listed(p, w), "{p}");
        }
        let (e, line) = (r"C:\Windows\explorer.exe", r#""C:\Windows\explorer.exe" /factory,{75DFF2B7-6936-4C06-A8BB-676A7B00B24B} -Embedding"#);
        assert!(super::host(e, w, line));
        assert!(!super::host(e, w, r"C:\Windows\explorer.exe") && !super::host(r"C:\Games\explorer.exe", w, line));
    }
}
