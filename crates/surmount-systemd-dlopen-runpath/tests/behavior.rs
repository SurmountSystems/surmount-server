//! Synthetic ELF64 LE contracts for `surmount-systemd-dlopen-runpath`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use surmount_systemd_dlopen_runpath::run;

const ELF_NOTE_FDO_DLOPEN: u32 = 0x407c0c0a;
const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_STRTAB: i64 = 5;
const DT_STRSZ: i64 = 10;
const DT_RUNPATH: i64 = 29;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_NOTE: u32 = 4;

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "surmount-dlopen-runpath-{}-{}",
        label,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_elf(path: &Path, notes_json: &[&str], needed: &[&str], runpath: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, elf64_le(notes_json, needed, runpath)).unwrap();
}

fn elf64_le(notes_json: &[&str], needed: &[&str], runpath: &str) -> Vec<u8> {
    let mut strtab = vec![0u8];
    let mut needed_offs = Vec::new();
    for name in needed {
        needed_offs.push(strtab.len() as u64);
        strtab.extend_from_slice(name.as_bytes());
        strtab.push(0);
    }
    let runpath_off = strtab.len() as u64;
    strtab.extend_from_slice(runpath.as_bytes());
    strtab.push(0);
    strtab.resize(strtab.len() + 1024, 0);

    let mut dyn_entries: Vec<(i64, u64)> = Vec::new();
    dyn_entries.push((DT_STRTAB, 0));
    dyn_entries.push((DT_STRSZ, strtab.len() as u64));
    for off in needed_offs {
        dyn_entries.push((DT_NEEDED, off));
    }
    dyn_entries.push((DT_RUNPATH, runpath_off));
    for _ in 0..8 {
        dyn_entries.push((DT_NULL, 0));
    }

    let mut note = Vec::new();
    for json in notes_json {
        let json_bytes = json.as_bytes();
        note.extend_from_slice(&4u32.to_le_bytes());
        note.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        note.extend_from_slice(&ELF_NOTE_FDO_DLOPEN.to_le_bytes());
        note.extend_from_slice(b"FDO\0");
        note.extend_from_slice(json_bytes);
        while note.len() % 4 != 0 {
            note.push(0);
        }
    }

    let shstrtab = b"\0.dynamic\0.dynstr\0.note.dlopen\0.shstrtab\0";
    let name_dynamic = 1u32;
    let name_dynstr = 10u32;
    let name_note = 18u32;
    let name_shstrtab = 31u32;

    let ehdr = 64usize;
    let phdr = 56usize;
    let phoff = ehdr;
    let phnum = 3usize;
    let payload = phoff + phdr * phnum;
    let dyn_off = payload;
    let dyn_used = dyn_entries.len() * 16;
    let str_off = dyn_off + dyn_used;
    let note_off = str_off + strtab.len();
    let shstr_off = note_off + note.len();
    let shoff = shstr_off + shstrtab.len();
    let shnum = 5usize;
    let shentsize = 64usize;
    let total = shoff + shentsize * shnum;

    dyn_entries[0].1 = str_off as u64;

    let mut buf = vec![0u8; total];
    buf[0] = 0x7f;
    buf[1] = b'E';
    buf[2] = b'L';
    buf[3] = b'F';
    buf[4] = 2;
    buf[5] = 1;
    buf[6] = 1;
    put_u16(&mut buf, 16, 3);
    put_u16(&mut buf, 18, 62);
    put_u32(&mut buf, 20, 1);
    put_u64(&mut buf, 24, 0);
    put_u64(&mut buf, 32, phoff as u64);
    put_u64(&mut buf, 40, shoff as u64);
    put_u32(&mut buf, 48, 0);
    put_u16(&mut buf, 52, 64);
    put_u16(&mut buf, 54, 56);
    put_u16(&mut buf, 56, phnum as u16);
    put_u16(&mut buf, 58, 64);
    put_u16(&mut buf, 60, shnum as u16);
    put_u16(&mut buf, 62, 4);

    write_phdr(
        &mut buf,
        phoff,
        Phdr {
            p_type: PT_LOAD,
            flags: 7,
            offset: 0,
            vaddr: 0,
            paddr: 0,
            filesz: total as u64,
            memsz: total as u64,
            align: 8,
        },
    );
    write_phdr(
        &mut buf,
        phoff + phdr,
        Phdr {
            p_type: PT_DYNAMIC,
            flags: 6,
            offset: dyn_off as u64,
            vaddr: dyn_off as u64,
            paddr: dyn_off as u64,
            filesz: dyn_used as u64,
            memsz: dyn_used as u64,
            align: 8,
        },
    );
    write_phdr(
        &mut buf,
        phoff + phdr * 2,
        Phdr {
            p_type: PT_NOTE,
            flags: 4,
            offset: note_off as u64,
            vaddr: note_off as u64,
            paddr: note_off as u64,
            filesz: note.len() as u64,
            memsz: note.len() as u64,
            align: 4,
        },
    );

    let mut d = dyn_off;
    for (tag, val) in dyn_entries {
        put_u64(&mut buf, d, tag as u64);
        put_u64(&mut buf, d + 8, val);
        d += 16;
    }
    buf[str_off..str_off + strtab.len()].copy_from_slice(&strtab);
    buf[note_off..note_off + note.len()].copy_from_slice(&note);
    buf[shstr_off..shstr_off + shstrtab.len()].copy_from_slice(shstrtab);

    write_shdr(&mut buf, shoff, Shdr::default());
    write_shdr(
        &mut buf,
        shoff + shentsize,
        Shdr {
            name: name_dynamic,
            sh_type: 6,
            flags: 3,
            addr: dyn_off as u64,
            offset: dyn_off as u64,
            size: dyn_used as u64,
            link: 2,
            info: 0,
            addralign: 8,
            entsize: 16,
        },
    );
    write_shdr(
        &mut buf,
        shoff + shentsize * 2,
        Shdr {
            name: name_dynstr,
            sh_type: 3,
            flags: 2,
            addr: str_off as u64,
            offset: str_off as u64,
            size: strtab.len() as u64,
            link: 0,
            info: 0,
            addralign: 1,
            entsize: 0,
        },
    );
    write_shdr(
        &mut buf,
        shoff + shentsize * 3,
        Shdr {
            name: name_note,
            sh_type: 7,
            flags: 2,
            addr: note_off as u64,
            offset: note_off as u64,
            size: note.len() as u64,
            link: 0,
            info: 0,
            addralign: 4,
            entsize: 0,
        },
    );
    write_shdr(
        &mut buf,
        shoff + shentsize * 4,
        Shdr {
            name: name_shstrtab,
            sh_type: 3,
            flags: 0,
            addr: 0,
            offset: shstr_off as u64,
            size: shstrtab.len() as u64,
            link: 0,
            info: 0,
            addralign: 1,
            entsize: 0,
        },
    );
    buf
}

#[derive(Clone, Copy, Default)]
struct Shdr {
    name: u32,
    sh_type: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    addralign: u64,
    entsize: u64,
}

#[derive(Clone, Copy)]
struct Phdr {
    p_type: u32,
    flags: u32,
    offset: u64,
    vaddr: u64,
    paddr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
}

fn write_shdr(buf: &mut [u8], at: usize, sh: Shdr) {
    put_u32(buf, at, sh.name);
    put_u32(buf, at + 4, sh.sh_type);
    put_u64(buf, at + 8, sh.flags);
    put_u64(buf, at + 16, sh.addr);
    put_u64(buf, at + 24, sh.offset);
    put_u64(buf, at + 32, sh.size);
    put_u32(buf, at + 40, sh.link);
    put_u32(buf, at + 44, sh.info);
    put_u64(buf, at + 48, sh.addralign);
    put_u64(buf, at + 56, sh.entsize);
}

fn write_phdr(buf: &mut [u8], at: usize, ph: Phdr) {
    put_u32(buf, at, ph.p_type);
    put_u32(buf, at + 4, ph.flags);
    put_u64(buf, at + 8, ph.offset);
    put_u64(buf, at + 16, ph.vaddr);
    put_u64(buf, at + 24, ph.paddr);
    put_u64(buf, at + 32, ph.filesz);
    put_u64(buf, at + 40, ph.memsz);
    put_u64(buf, at + 48, ph.align);
}

fn put_u16(buf: &mut [u8], at: usize, v: u16) {
    buf[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(buf: &mut [u8], at: usize, v: u32) {
    buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u64(buf: &mut [u8], at: usize, v: u64) {
    buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

fn elf_runpath(path: &Path) -> String {
    let buf = fs::read(path).unwrap();
    if buf.len() < 64 || buf[0] != 0x7f || buf[1] != b'E' {
        return String::new();
    }
    let phoff = u64::from_le_bytes(buf[32..40].try_into().unwrap()) as usize;
    let phentsize = u16::from_le_bytes(buf[54..56].try_into().unwrap()) as usize;
    let phnum = u16::from_le_bytes(buf[56..58].try_into().unwrap()) as usize;
    let mut loads = Vec::new();
    let mut dyn_off = None;
    let mut dyn_sz = 0usize;
    for i in 0..phnum {
        let at = phoff + i * phentsize;
        if at + 56 > buf.len() {
            break;
        }
        let p_type = u32::from_le_bytes(buf[at..at + 4].try_into().unwrap());
        let offset = u64::from_le_bytes(buf[at + 8..at + 16].try_into().unwrap());
        let vaddr = u64::from_le_bytes(buf[at + 16..at + 24].try_into().unwrap());
        let filesz = u64::from_le_bytes(buf[at + 32..at + 40].try_into().unwrap());
        if p_type == PT_LOAD {
            loads.push((vaddr, offset, filesz));
        }
        if p_type == PT_DYNAMIC {
            dyn_off = Some(offset as usize);
            dyn_sz = filesz as usize;
        }
    }
    let Some(dyn_off) = dyn_off else {
        return String::new();
    };
    if dyn_off + dyn_sz > buf.len() {
        return String::new();
    }
    let mut strtab_va = None;
    let mut runpath_off = None;
    let mut i = dyn_off;
    while i + 16 <= dyn_off + dyn_sz {
        let tag = i64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
        let val = u64::from_le_bytes(buf[i + 8..i + 16].try_into().unwrap());
        if tag == DT_NULL {
            break;
        }
        if tag == DT_STRTAB {
            strtab_va = Some(val);
        }
        if tag == DT_RUNPATH {
            runpath_off = Some(val);
        }
        i += 16;
    }
    let (Some(strtab_va), Some(runpath_off)) = (strtab_va, runpath_off) else {
        return String::new();
    };
    let Some(str_file) = vaddr_to_off(&loads, strtab_va) else {
        return String::new();
    };
    let start = str_file as usize + runpath_off as usize;
    if start >= buf.len() {
        return String::new();
    }
    let end = buf[start..]
        .iter()
        .position(|&b| b == 0)
        .map(|n| start + n)
        .unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[start..end]).into_owned()
}

fn vaddr_to_off(loads: &[(u64, u64, u64)], va: u64) -> Option<u64> {
    for &(vaddr, offset, filesz) in loads {
        if va >= vaddr && va < vaddr + filesz {
            return Some(offset + (va - vaddr));
        }
    }
    None
}

fn json_note(feature: &str, priority: &str, sonames: &[&str]) -> String {
    let names: Vec<String> = sonames.iter().map(|s| format!("\"{s}\"")).collect();
    format!(
        r#"[{{"feature":"{feature}","description":"{feature}","priority":"{priority}","soname":[{}]}}]"#,
        names.join(",")
    )
}

#[test]
fn unresolved_dlopen_note_fails() {
    let root = scratch("unresolved");
    let lib = root.join("lib");
    fs::create_dir_all(&lib).unwrap();
    let elf = root.join("lib/libsystemd-shared-262.so");
    let note = json_note("missing", "required", &["libmissing.so.1"]);
    write_elf(&elf, &[&note], &[], "");
    let out = run(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--lib-dir".into(),
        lib.to_string_lossy().into_owned(),
    ]);
    assert_eq!(
        out.code, 1,
        "unresolved FDO note must exit 1: {}",
        out.stderr
    );
    assert!(
        out.stderr.contains("libmissing.so.1"),
        "stderr must name the unsatisfied soname, got {}",
        out.stderr
    );
}

#[test]
fn alternative_soname_sets_runpath() {
    let root = scratch("alternative");
    let lib = root.join("deps");
    fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("libssl.so.3"), []).unwrap();
    let elf = root.join("lib/libsystemd-shared-262.so");
    let note = json_note("libssl", "recommended", &["libssl.so.4", "libssl.so.3"]);
    write_elf(&elf, &[&note], &[], "");
    let out = run(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--lib-dir".into(),
        lib.to_string_lossy().into_owned(),
    ]);
    assert_eq!(
        out.code, 0,
        "alternative soname must succeed: {}",
        out.stderr
    );
    let rpath = elf_runpath(&elf);
    assert!(
        rpath.split(':').any(|p| Path::new(p) == lib),
        "RUNPATH {rpath} must include {}",
        lib.display()
    );
}

#[test]
fn suggested_priority_still_resolves() {
    let root = scratch("suggested");
    let lib = root.join("pam-lib");
    fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("libpam.so.0"), []).unwrap();
    let elf = root.join("lib/libsystemd-shared-262.so");
    let note = json_note("pam", "suggested", &["libpam.so.0"]);
    write_elf(&elf, &[&note], &[], "");
    let out = run(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--lib-dir".into(),
        lib.to_string_lossy().into_owned(),
        "--require-soname".into(),
        "libpam.so.0".into(),
    ]);
    assert_eq!(
        out.code, 0,
        "suggested priority must still resolve: {}",
        out.stderr
    );
    let rpath = elf_runpath(&elf);
    assert!(
        rpath.split(':').any(|p| Path::new(p) == lib),
        "RUNPATH {rpath} must include {} for suggested libpam",
        lib.display()
    );
}

#[test]
fn symlink_outside_root_is_skipped() {
    let root = scratch("symlink-root");
    let outside = scratch("symlink-outside");
    fs::create_dir_all(root.join("lib")).unwrap();
    let evil = outside.join("evil.so");
    let note = json_note("evil", "required", &["libdoesnotexist.so.0"]);
    write_elf(&evil, &[&note], &[], "");
    symlink(&evil, root.join("lib/evil.so")).unwrap();
    let lib = root.join("empty-lib");
    fs::create_dir_all(&lib).unwrap();
    let out = run(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--lib-dir".into(),
        lib.to_string_lossy().into_owned(),
    ]);
    assert_eq!(
        out.code, 0,
        "outside symlink must be skipped, got {}",
        out.stderr
    );
}
