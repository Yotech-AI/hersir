fn main() {
    // Linux (GA-222): the hersir binary exports its own gtk_clipboard_request_targets (src/paste_guard.rs), so WebKitGTK's
    // calls reach it rather than GTK's. Exported, it is also never dropped as unused when the binary is linked. The
    // target's system, not this build script's: cfg!(target_os) here would be the one building.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg-bin=hersir=-Wl,--export-dynamic-symbol=gtk_clipboard_request_targets");
    }
    // Windows (GA-376): the test programs in tests/ get the hersir binary's app manifest too, which asks for Common
    // Controls v6. tauri_build::build() links it into the binaries alone (cargo:rustc-link-arg-bins), and a test that
    // builds a tauri::test mock app (tests/it, GA-373) links muda's menu code, whose imports from comctl32.dll by name
    // (RemoveWindowSubclass, DefSubclassProc, SetWindowSubclass) only Common Controls v6 has. Without the manifest
    // Windows loads v5, and the program stops before its first test (0xc0000139, STATUS_ENTRYPOINT_NOT_FOUND). MSVC's
    // linker makes the manifest and embeds it; /MANIFESTUAC:NO leaves out the UAC part, which hersir's doesn't have.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-tests=/MANIFESTDEPENDENCY:{COMMON_CONTROLS_V6}");
        println!("cargo:rustc-link-arg-tests=/MANIFESTUAC:NO");
    }
    tauri_build::build()
}

/// The one dependency in tauri-build's default app manifest (its windows-app-manifest.xml), which hersir has.
const COMMON_CONTROLS_V6: &str = "type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'";
