// GA-376 (Windows only): the hersir program and the test programs in tests/ carry an app manifest that asks for Common
// Controls v6. hersir gets it from tauri-build, and the test programs from build.rs (cargo:rustc-link-arg-tests).
// Without it Windows loads comctl32 v5, which lacks functions that muda's menus and Tauri's window runtime import by
// name, and the program stops before it runs (0xc0000139, STATUS_ENTRYPOINT_NOT_FOUND). These tests read the manifest
// from each program's resources.

/// The app manifest in a Windows program (a PE file): its RT_MANIFEST resource, as text. None when it has none.
fn manifest(pe: &[u8]) -> Option<String> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(pe.get(at..at.checked_add(2)?)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(pe.get(at..at.checked_add(4)?)?.try_into().ok()?));
    let header = u32_at(0x3c)? as usize;
    if pe.get(header..header + 4)? != b"PE\0\0" {
        return None;
    }
    let (coff, optional) = (header + 4, header + 24);
    let sections = u16_at(coff + 2)? as usize;
    let section_table = optional + u16_at(coff + 16)? as usize;
    // The resource table is the third data directory: at 96 in a PE32 header, at 112 in a PE32+ one.
    let directories = optional + if u16_at(optional)? == 0x20b { 112 } else { 96 };
    // From an address in memory (an RVA) to where it is in the file, by the section that holds it.
    let in_file = |rva: u32| -> Option<usize> {
        (0..sections).find_map(|i| {
            let section = section_table + i * 40;
            let size = u32_at(section + 8)?.max(u32_at(section + 16)?);
            let (start, raw) = (u32_at(section + 12)?, u32_at(section + 20)?);
            (start..start.checked_add(size)?).contains(&rva).then(|| (rva - start + raw) as usize)
        })
    };
    let root = in_file(u32_at(directories + 2 * 8)?)?;
    // A resource directory's entries: its id, the offset from the root, and whether that is another directory.
    let entries = |dir: usize| -> Option<Vec<(u32, usize, bool)>> {
        let count = u16_at(dir + 12)? as usize + u16_at(dir + 14)? as usize;
        (0..count)
            .map(|i| {
                let (id, to) = (u32_at(dir + 16 + i * 8)?, u32_at(dir + 20 + i * 8)?);
                Some((id, (to & 0x7fff_ffff) as usize, to & 0x8000_0000 != 0))
            })
            .collect()
    };
    const RT_MANIFEST: u32 = 24;
    // Its type, then its name (1 for a program's manifest), then its language.
    let (_, names, _) = entries(root)?.into_iter().find(|&(id, _, dir)| id == RT_MANIFEST && dir)?;
    let (_, languages, _) = *entries(root + names)?.first()?;
    let (_, data, _) = *entries(root + languages)?.first()?;
    let (rva, size) = (u32_at(root + data)?, u32_at(root + data + 4)? as usize);
    let start = in_file(rva)?;
    Some(String::from_utf8_lossy(pe.get(start..start.checked_add(size)?)?).into_owned())
}

/// The version of Common Controls a manifest asks for: tauri-build's writes its attributes with ", the linker with '.
fn common_controls(manifest: &str) -> Option<String> {
    let manifest = manifest.replace('\'', "\"");
    let identity = manifest.split('<').find(|element| element.contains("name=\"Microsoft.Windows.Common-Controls\""))?;
    let version = identity.split("version=\"").nth(1)?;
    Some(version[..version.find('"')?].to_string())
}

#[test]
fn the_hersir_program_keeps_its_manifest_for_common_controls_v6() {
    let pe = std::fs::read(env!("CARGO_BIN_EXE_hersir")).unwrap();
    let manifest = manifest(&pe).expect("hersir.exe has an app manifest");
    assert_eq!(common_controls(&manifest).as_deref(), Some("6.0.0.0"), "{manifest}");
    // tauri-build's default manifest, as before GA-376: it asks for no other rights than the user's
    assert!(!manifest.contains("requestedExecutionLevel"), "{manifest}");
}

#[test]
fn a_test_program_has_the_manifest_for_common_controls_v6_too() {
    let pe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    let manifest = manifest(&pe).expect("the test program has an app manifest (build.rs, cargo:rustc-link-arg-tests)");
    assert_eq!(common_controls(&manifest).as_deref(), Some("6.0.0.0"), "{manifest}");
    assert!(!manifest.contains("requestedExecutionLevel"), "/MANIFESTUAC:NO leaves the UAC part out: {manifest}");
}
