//! Windows resources for the new window (`leiifa60-he.exe`): app icon, version
//! info (name, description, version), and the manifest (Common-Controls v6 for
//! `comctl32!TaskDialogIndirect` required by GPUI, plus PerMonitorV2 DPI). Only
//! runs with `--features leiifa`; the CLI is not touched.
//!
//! Uses `windres` from the GNU toolchain (MinGW). On newer WinLibs MinGW builds,
//! GCC's built-in `endfile` spec auto-links its own `default-manifest.o` (with a
//! custom `<longPathAware>` manifest that GNU `ld` treats as a second non-default
//! manifest, causing `.rsrc merge failure: multiple non-default manifests`). To
//! prevent the duplicate manifest while keeping our Common-Controls v6 + DPI
//! manifest intact, we shadow `default-manifest.o` in `OUT_DIR` via `-B` with an
//! empty COFF object when compiling with GNU `gcc`.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/windows/leiifa60-he.manifest.xml");
    println!("cargo:rerun-if-changed=assets/windows/leiifa60-he.ico");
    if std::env::var_os("CARGO_FEATURE_LEIIFA").is_none() || std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let manifest = manifest_dir.join("assets/windows/leiifa60-he.manifest.xml");
    let icon = manifest_dir.join("assets/windows/leiifa60-he.ico");
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut nums: Vec<u32> = ver.split(['.', '-']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
    nums.resize(4, 0);
    let commas = nums.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let rc = format!(
        r#"#include <winver.h>
1 ICON "{icon}"
1 24 "{manifest}"
VS_VERSION_INFO VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEOS VOS_NT_WINDOWS32
FILETYPE VFT_APP
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "ProductName", "Leiifa60 HE"
      VALUE "FileDescription", "Better driver for Madlion Mad60 HE v2"
      VALUE "InternalName", "leiifa60-he"
      VALUE "OriginalFilename", "leiifa60-he.exe"
      VALUE "FileVersion", "{ver}"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace(std::path::MAIN_SEPARATOR, "/"),
        manifest = manifest.display().to_string().replace(std::path::MAIN_SEPARATOR, "/"),
    );
    let rc_path = out.join("leiifa60-he.rc");
    let obj = out.join("leiifa60-he-res.o");
    std::fs::write(&rc_path, rc).unwrap();
    let ok = Command::new("windres")
        .args(["-O", "coff", "-i"])
        .arg(&rc_path)
        .arg("-o")
        .arg(&obj)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        // On GNU targets (WinLibs MinGW), shadow GCC's default-manifest.o with an empty
        // object so our manifest is the sole RT_MANIFEST in `.rsrc` (zero merge warnings).
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            let empty_c = out.join("empty-default-manifest.c");
            let empty_o = out.join("default-manifest.o");
            if std::fs::write(&empty_c, "").is_ok()
                && Command::new("gcc")
                    .args(["-c"])
                    .arg(&empty_c)
                    .arg("-o")
                    .arg(&empty_o)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            {
                let mut dir = out.display().to_string();
                if !dir.ends_with(['/', '\\']) {
                    dir.push('/');
                }
                println!("cargo:rustc-link-arg-bin=leiifa60-he=-B{dir}");
            }
        }
        println!("cargo:rustc-link-arg-bin=leiifa60-he={}", obj.display());
    } else {
        println!("cargo:warning=windres not found or failed: leiifa60-he.exe is built without version info");
    }
}
