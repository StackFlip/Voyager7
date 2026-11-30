use crate::{EXE, TARGET, TaskResult, run};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

const BUDGET_BYTES: u64 = 5_000_000;
/// Temporary hard ceiling while the owner allows the build over the 5 MB
/// budget (kitty graphics and the 2026-11-29 feature round); a size pass
/// brings it back under `BUDGET_BYTES`, then this goes back to the budget.
const CEILING_BYTES: u64 = 5_400_000;
const RUST_CRATES: &[&str] = &[
    "cosmic_text",
    "harfrust",
    "swash",
    "skrifa",
    "read_fonts",
    "font_types",
    "fontdb",
    "ttf_parser",
    "unicode_bidi",
    "unicode_linebreak",
    "unicode_script",
    "unicode_segmentation",
    "unicode_properties",
    "v7_text",
    "v7_vt",
    "v7_core",
    "v7_gpu_d3d11",
    "v7_platform_windows",
    "v7_backend_conpty",
    "v7_backend_scraper",
    "v7_tab_strip",
    "v7_defterm",
    "miniz_oxide",
    "libm",
    "voyager7",
];

pub fn size() -> TaskResult {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let (exe_path, map_path) = if let [exe, map] = args.as_slice() {
        (exe.clone(), std::path::PathBuf::from(map))
    } else if args.is_empty() {
        run(Command::new("cargo").args([
            "build",
            "--release",
            "--target",
            TARGET,
            "-p",
            "voyager7",
        ]))?;
        (EXE.into(), map_path()?)
    } else {
        return Err("usage: cargo xtask size [exe map]".into());
    };
    let exe = fs::read(exe_path)?;
    let map = fs::read_to_string(map_path)?;
    let mut totals = breakdown(&map, &exe)?;
    let attributed: u64 = totals.values().sum();
    if attributed == 0 {
        return Err("map has no on-disk contributions".into());
    }
    for &name in ["Ghostty Zig std", "Ghostty Unicode", "Ghostty Wuffs"]
        .iter()
        .chain(RUST_CRATES)
    {
        totals.entry(name.into()).or_default();
    }
    let length = u64::try_from(exe.len())?;
    totals.insert(
        "PE headers/padding/linker".into(),
        length
            .checked_sub(attributed)
            .ok_or("map overcounts executable")?,
    );
    println!("Estimated attribution of on-disk bytes (LTO shares code and anonymous tables):");
    for (name, bytes) in totals {
        println!("{name:32} {bytes:10}");
    }
    println!("Total {length} bytes; budget {BUDGET_BYTES} bytes");
    gate(length)
}
fn gate(bytes: u64) -> TaskResult {
    if bytes > CEILING_BYTES {
        Err("executable exceeds the temporary 5.4 MB ceiling".into())
    } else if bytes > BUDGET_BYTES {
        eprintln!(
            "warning: executable exceeds the 5 MB budget by {} bytes (allowed until the size pass)",
            bytes - BUDGET_BYTES
        );
        Ok(())
    } else {
        Ok(())
    }
}
fn map_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    // Cargo publishes the executable from deps but does not copy its sidecar map.
    let binary = fs::read(EXE)?;
    for entry in fs::read_dir(Path::new(EXE).parent().ok_or("exe parent")?.join("deps"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "map")
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("voyager7-"))
        {
            let artifact = path.with_extension("");
            if fs::read(artifact).is_ok_and(|candidate| candidate == binary) {
                return Ok(path);
            }
        }
    }
    Err("matching linker map missing; touch scripts/zig-link-windows.py and relink voyager7".into())
}
fn category(symbol: &str, contribution: &str) -> &'static str {
    let (object, section) = contribution
        .rsplit_once(":(")
        .map_or((contribution, ""), |(object, section)| {
            (object, section.trim_end_matches(')'))
        });
    let section_kind = section.split_once('$').map_or(section, |(kind, _)| kind);
    match section_kind {
        ".pdata" | ".xdata" => return "PE unwind tables",
        ".rsrc" => return "PE resources",
        _ => {}
    }
    if object.contains("wuffs") {
        return "Ghostty Wuffs";
    }
    if object.ends_with("/compiler_rt.obj") || object == "compiler_rt.obj" {
        return "Zig compiler runtime";
    }
    if object.contains("ghostty-vt") {
        if symbol.contains("unicode") || symbol.contains("uucode") || symbol.starts_with("props.") {
            return "Ghostty Unicode";
        }
        if [
            "std.",
            "debug.",
            "mem.",
            "heap.",
            "Io.",
            "array_list.",
            "array_hash_map.",
            "hash_map.",
            "hash.",
            "sort.",
            "math.",
            "os.",
            "fmt.",
            "multi_array_list.",
            "compress.",
            "base64.",
        ]
        .iter()
        .any(|prefix| symbol.starts_with(prefix))
        {
            return "Ghostty Zig std";
        }
        if symbol.is_empty() || symbol.starts_with("__anon") {
            return "Ghostty anonymous/shared";
        }
        return "Ghostty terminal/core";
    }
    // On the Windows GNU target, Rust emits a single data section with
    // unnamed constants between named statics. The map gives no symbol
    // sizes, so intervals between these statics cannot establish ownership.
    if object.ends_with(".rcgu.o") && matches!(section, ".rdata" | ".data") {
        return "Rust shared data";
    }
    for &name in RUST_CRATES {
        if symbol.contains(name) {
            return name;
        }
    }
    match symbol {
        _ if symbol.starts_with("core::") || symbol.contains("$as$u20$core..") => "Rust core",
        _ if symbol.starts_with("alloc::") || symbol.contains("$as$u20$alloc..") => "Rust alloc",
        _ if symbol.starts_with("compiler_builtins::") => "Rust compiler builtins",
        _ if object.ends_with(".rcgu.o") => "Rust shared/other",
        _ => "Other linked objects",
    }
}
fn number(bytes: &[u8], offset: usize) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(u32::from_le_bytes(
        bytes
            .get(offset..offset + 4)
            .ok_or("PE truncated")?
            .try_into()?,
    ))
}
fn disk_ranges(exe: &[u8]) -> Result<Vec<(u64, u64)>, Box<dyn std::error::Error>> {
    let pe = usize::try_from(number(exe, 60)?)?;
    let count = number(exe, pe + 4)? & 0xffff_0000;
    let optional = number(exe, pe + 20)? & 0xffff;
    let table = pe + 24 + usize::try_from(optional)?;
    let mut ranges = Vec::new();
    for index in 0..usize::try_from(count >> 16)? {
        let section = table + index * 40;
        let start = u64::from(number(exe, section + 12)?);
        let size = u64::from(number(exe, section + 8)?.min(number(exe, section + 16)?));
        ranges.push((start, start + size));
    }
    Ok(ranges)
}
fn breakdown(map: &str, exe: &[u8]) -> Result<BTreeMap<String, u64>, Box<dyn std::error::Error>> {
    let ranges = disk_ranges(exe)?;
    let mut totals = BTreeMap::new();
    let (mut object, mut cursor, mut end, mut symbol) = ("", 0, 0, "");
    for line in map.lines().skip(1) {
        let mut fields = line.split_whitespace();
        let address = u64::from_str_radix(fields.next().ok_or("map address")?, 16)?;
        let size = u64::from_str_radix(fields.next().ok_or("map size")?, 16)?;
        let name = line.get(24..).ok_or("map columns")?;
        if name.starts_with(' ') && !name.starts_with("                ") {
            add(&mut totals, &ranges, cursor, end, category(symbol, object));
            object = name.trim();
            cursor = address;
            end = address + size;
            symbol = "";
        } else if name.starts_with("                ") && address >= cursor && address < end {
            if address > cursor {
                add(
                    &mut totals,
                    &ranges,
                    cursor,
                    address,
                    category(symbol, object),
                );
                cursor = address;
            }
            // Aliases at one address are charged once.
            symbol = name.trim();
        }
    }
    add(&mut totals, &ranges, cursor, end, category(symbol, object));
    Ok(totals)
}
fn add(
    totals: &mut BTreeMap<String, u64>,
    ranges: &[(u64, u64)],
    start: u64,
    end: u64,
    category: &str,
) {
    let bytes: u64 = ranges
        .iter()
        .map(|&(low, high)| end.min(high).saturating_sub(start.max(low)))
        .sum();
    *totals.entry(category.into()).or_default() += bytes;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attribution_distinguishes_engines_and_runtime() {
        assert_eq!(
            category("terminal.Screen.write", "ghostty-vt-static_zcu.obj"),
            "Ghostty terminal/core"
        );
        assert_eq!(
            category("std.debug.panic", "ghostty-vt-static_zcu.obj"),
            "Ghostty Zig std"
        );
        assert_eq!(category("harfrust::hb::shape", "app.rcgu.o"), "harfrust");
        assert_eq!(category("", "wuffs-v0.4.obj"), "Ghostty Wuffs");
        assert_eq!(category("", "app.rcgu.o"), "Rust shared/other");
        assert_eq!(
            category("unicode_linebreak::PAIR_TABLE", "app.rcgu.o:(.rdata)"),
            "Rust shared data"
        );
        assert_eq!(category("", "app.rcgu.o:(.pdata)"), "PE unwind tables");
        assert_eq!(
            category("core::fmt::write", "app.rcgu.o:(.text)"),
            "Rust core"
        );
        assert_eq!(
            category(
                "v7_backend_conpty::windows::ConPty::barrier",
                "app.rcgu.o:(.text)"
            ),
            "v7_backend_conpty"
        );
    }
    #[test]
    fn map_aliases_and_virtual_bytes_are_not_double_counted()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut pe = vec![0_u8; 512];
        for (offset, value) in [
            (60, 128_u32),
            (132, 0x0001_8664),
            (148, 0),
            (160, 32),
            (164, 4096),
            (168, 16),
        ] {
            pe.get_mut(offset..offset + 4)
                .ok_or("fixture range")?
                .copy_from_slice(&value.to_le_bytes());
        }
        let map = "Address  Size     Align Out     In      Symbol\n\
00001000 00000020  4096 .text\n\
00001000 00000008    16         app.rcgu.o:(.text)\n\
00001000 00000000     0                 harfrust::shape\n\
00001000 00000000     0                 harfrust::alias\n\
00001008 00000018    16         wuffs.obj:(.text)\n";
        let totals = breakdown(map, &pe)?;
        assert_eq!(totals.get("harfrust"), Some(&8));
        assert_eq!(totals.get("Ghostty Wuffs"), Some(&8));
        assert_eq!(totals.values().sum::<u64>(), 16);
        Ok(())
    }
    #[test]
    fn gate_uses_decimal_megabytes() {
        assert!(gate(BUDGET_BYTES).is_ok());
        assert!(gate(CEILING_BYTES).is_ok());
        assert!(gate(CEILING_BYTES + 1).is_err());
    }
}
