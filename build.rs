//! Links the exe's resources: the icon (drawn here: the floating button itself), version details, and the manifest
//! (modern controls, no administrator). The object file is written by hand, so no resource compiler is needed.
#[allow(dead_code)]
#[path = "src/draw.rs"]
mod draw;

const SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

/// One image of the icon: a 32-bit DIB, bottom row first, then an empty mask.
fn image(n: usize) -> Vec<u8> {
    // the button leaves room for its glow: draw it larger and keep the middle
    let big = (n * 64).div_ceil(48) / 2 * 2 + n % 2;
    let mut px = vec![0u32; big * big];
    draw::render(&mut px, big, draw::Look::Idle, 0.0, 0.0);
    let off = (big - n) / 2;
    let mut b = Vec::new();
    for v in [40, n as u32, 2 * n as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { b.extend(v.to_le_bytes()) }
    for y in (0..n).rev() {
        for x in 0..n {
            let p = px[(y + off) * big + x + off];
            let a = p >> 24;
            let c = |s: u32| if a == 0 { 0 } else { ((p >> s & 255) * 255 / a).min(255) }; // icons are not premultiplied
            // only the disc: its shadow would be cut off by the icon's edge
            let mid = |v: usize| (v + off) as f32 + 0.5 - big as f32 / 2.0;
            let a = (a as f32 * (0.5 + 23.5 * big as f32 / 64.0 - mid(x).hypot(mid(y))).clamp(0.0, 1.0)) as u32;
            b.extend((a << 24 | c(16) << 16 | c(8) << 8 | c(0)).to_le_bytes());
        }
    }
    b.resize(b.len() + n.div_ceil(32) * 4 * n, 0);
    b
}

/// A node of the version resource: sizes, type (1: text), name, value, children; all on 4-byte boundaries.
fn node(name: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let pad = |b: &mut Vec<u8>| b.resize(b.len().next_multiple_of(4), 0);
    let mut b = vec![0, 0];
    b.extend((if text { value.len() / 2 } else { value.len() } as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(utf16(name));
    pad(&mut b);
    b.extend(value);
    for c in children { pad(&mut b); b.extend(c) }
    let n = b.len() as u16;
    b[..2].copy_from_slice(&n.to_le_bytes());
    b
}
fn utf16(s: &str) -> Vec<u8> { s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }

fn version() -> Vec<u8> {
    let v = env!("CARGO_PKG_VERSION");
    let n: Vec<u32> = v.split('.').map(|x| x.parse().unwrap()).collect();
    let (hi, lo) = (n[0] << 16 | n[1], n[2] << 16);
    let fixed: Vec<u8> = [0xFEEF04BDu32, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "Reza Ahmadi - rezaahmadi.ir"), ("FileDescription", "AvaType"), ("FileVersion", v), ("ProductName", "AvaType"),
        ("ProductVersion", v), ("LegalCopyright", "Reza Ahmadi, GPL-3.0-or-later"),
    ].iter().map(|(k, v)| node(k, true, &utf16(v), &[])).collect();
    let table = node("StringFileInfo", true, &[], &[node("040904B0", true, &[], &strings)]);
    let lang = node("VarFileInfo", true, &[], &[node("Translation", false, &[9, 4, 0xB0, 4], &[])]);
    node("VS_VERSION_INFO", false, &fixed, &[table, lang])
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return }
    println!("cargo:rerun-if-changed=src/draw.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let images: Vec<Vec<u8>> = SIZES.iter().map(|&n| image(n)).collect();
    let mut group: Vec<u8> = [0u16, 1, SIZES.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect();
    for (i, (&n, im)) in SIZES.iter().zip(&images).enumerate() {
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]); // 256 is written as 0
        group.extend((im.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
    }

    // resource tree: type -> id -> language -> data; types 3 (images), 14 (the group), 16 (version), 24 (manifest)
    let version = version();
    let types: [(u32, Vec<&[u8]>); 4] = [(3, images.iter().map(|v| &v[..]).collect()), (14, vec![&group[..]]), (16, vec![&version[..]]), (24, vec![MANIFEST.as_bytes()])];
    let count: usize = types.iter().map(|t| t.1.len()).sum();
    let dir = |n: usize| 16 + 8 * n;
    let langs = dir(types.len()) + types.iter().map(|t| dir(t.1.len())).sum::<usize>();
    let entries = langs + count * dir(1);
    let mut at_data = entries + count * 16;
    let head = |n: usize| { let mut v = vec![0u8; 14]; v.extend((n as u16).to_le_bytes()); v };
    let pair = |a: u32, b: u32| [a.to_le_bytes(), b.to_le_bytes()].concat();
    const SUB: u32 = 1 << 31;
    let (mut l0, mut l1, mut l2, mut l3, mut data, mut relocs) = (head(types.len()), vec![], vec![], vec![], vec![], vec![]);
    let mut k = 0;
    for (ty, items) in &types {
        l0.extend(pair(*ty, SUB | (dir(types.len()) + l1.len()) as u32));
        l1.extend(head(items.len()));
        for (i, item) in items.iter().enumerate() {
            l1.extend(pair(i as u32 + 1, SUB | (langs + k * dir(1)) as u32));
            l2.extend(head(1));
            l2.extend(pair(0x409, (entries + k * 16) as u32));
            relocs.push(entries + k * 16);
            l3.extend(pair(at_data as u32, item.len() as u32));
            l3.extend([0; 8]);
            data.extend_from_slice(item);
            data.resize(data.len().next_multiple_of(8), 0);
            at_data = entries + count * 16 + data.len();
            k += 1;
        }
    }
    let rsrc = [l0, l1, l2, l3, data].concat();

    // COFF object: header, one section, its relocations, one symbol (the section), an empty string table
    let (raw, rel) = (60u32, 60 + rsrc.len() as u32);
    let mut o = Vec::new();
    o.extend([0x64, 0x86, 1, 0, 0, 0, 0, 0]);
    o.extend((rel + relocs.len() as u32 * 10).to_le_bytes());
    o.extend([1, 0, 0, 0, 0, 0, 0, 0]);
    o.extend(b".rsrc\0\0\0");
    for v in [0, 0, rsrc.len() as u32, raw, rel, 0, relocs.len() as u32, 0x4030_0040] { o.extend(v.to_le_bytes()) }
    o.extend(&rsrc);
    for r in relocs {
        o.extend((r as u32).to_le_bytes());
        o.extend([0, 0, 0, 0, 3, 0]); // symbol 0, address relative to the image
    }
    o.extend(b".rsrc\0\0\0\0\0\0\0\x01\0\0\0\x03\0");
    o.extend(4u32.to_le_bytes());

    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.o");
    std::fs::write(&out, o).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
