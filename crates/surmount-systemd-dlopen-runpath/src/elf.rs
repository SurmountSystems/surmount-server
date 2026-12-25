//! ELF64 little-endian notes, DT_NEEDED, and DT_RUNPATH.

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_NOTE: u32 = 4;
const SHT_NOTE: u32 = 7;
const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_STRTAB: i64 = 5;
const DT_RPATH: i64 = 15;
const DT_RUNPATH: i64 = 29;
const ELF_NOTE_FDO_DLOPEN: u32 = 0x407c0c0a;

pub fn is_elf64_le(path: &std::path::Path) -> bool {
    let mut hdr = [0u8; 6];
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    use std::io::Read;
    if f.read(&mut hdr).ok() != Some(6) {
        return false;
    }
    hdr[0] == 0x7f
        && hdr[1] == b'E'
        && hdr[2] == b'L'
        && hdr[3] == b'F'
        && hdr[4] == 2
        && hdr[5] == 1
}

pub struct ElfImage {
    buf: Vec<u8>,
}

impl ElfImage {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let buf = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if buf.len() < 64 || buf[0] != 0x7f || buf[1] != b'E' || buf[4] != 2 || buf[5] != 1 {
            return Err(format!("{} is not ELF64 LE", path.display()));
        }
        Ok(Self { buf })
    }

    pub fn fdo_note_payloads(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for (off, size) in self.note_spans() {
            parse_notes(&self.buf, off, size, &mut out);
        }
        out
    }

    pub fn dt_needed(&self) -> Vec<String> {
        let Some(dynsec) = self.dynamic() else {
            return Vec::new();
        };
        let mut needed_offs = Vec::new();
        let mut strtab_va = None;
        for (tag, val) in dynsec {
            if tag == DT_NEEDED {
                needed_offs.push(val);
            }
            if tag == DT_STRTAB {
                strtab_va = Some(val);
            }
        }
        let Some(strtab_va) = strtab_va else {
            return Vec::new();
        };
        let Some(str_off) = self.vaddr_to_off(strtab_va) else {
            return Vec::new();
        };
        needed_offs
            .into_iter()
            .filter_map(|off| cstr_at(&self.buf, str_off as usize + off as usize))
            .collect()
    }

    pub fn runpath_entries(&self) -> Vec<String> {
        let Some(dynsec) = self.dynamic() else {
            return Vec::new();
        };
        let mut strtab_va = None;
        let mut runpath_off = None;
        let mut rpath_off = None;
        for (tag, val) in dynsec {
            if tag == DT_STRTAB {
                strtab_va = Some(val);
            }
            if tag == DT_RUNPATH {
                runpath_off = Some(val);
            }
            if tag == DT_RPATH {
                rpath_off = Some(val);
            }
        }
        let Some(strtab_va) = strtab_va else {
            return Vec::new();
        };
        let Some(str_off) = self.vaddr_to_off(strtab_va) else {
            return Vec::new();
        };
        let chosen = runpath_off.or(rpath_off);
        let Some(off) = chosen else {
            return Vec::new();
        };
        let Some(joined) = cstr_at(&self.buf, str_off as usize + off as usize) else {
            return Vec::new();
        };
        joined
            .split(':')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    fn dynamic(&self) -> Option<Vec<(i64, u64)>> {
        let (off, size) = self.phdr(PT_DYNAMIC)?;
        if off + size > self.buf.len() {
            return None;
        }
        let mut out = Vec::new();
        let mut i = off;
        let end = off + size;
        while i + 16 <= end {
            let tag = i64::from_le_bytes(self.buf[i..i + 8].try_into().ok()?);
            let val = u64::from_le_bytes(self.buf[i + 8..i + 16].try_into().ok()?);
            i += 16;
            if tag == DT_NULL {
                break;
            }
            out.push((tag, val));
        }
        Some(out)
    }

    fn note_spans(&self) -> Vec<(usize, usize)> {
        let mut spans = Vec::new();
        if let Some(phoff) = self.u64_at(32) {
            if let (Some(phentsize), Some(phnum)) = (self.u16_at(54), self.u16_at(56)) {
                for i in 0..phnum as usize {
                    let at = phoff as usize + i * phentsize as usize;
                    if at + 56 > self.buf.len() {
                        break;
                    }
                    let p_type =
                        u32::from_le_bytes(self.buf[at..at + 4].try_into().unwrap_or([0; 4]));
                    if p_type == PT_NOTE {
                        let offset = u64::from_le_bytes(
                            self.buf[at + 8..at + 16].try_into().unwrap_or([0; 8]),
                        ) as usize;
                        let filesz = u64::from_le_bytes(
                            self.buf[at + 32..at + 40].try_into().unwrap_or([0; 8]),
                        ) as usize;
                        spans.push((offset, filesz));
                    }
                }
            }
        }
        if let Some(shoff) = self.u64_at(40) {
            if shoff == 0 {
                return spans;
            }
            if let (Some(shentsize), Some(shnum)) = (self.u16_at(58), self.u16_at(60)) {
                for i in 0..shnum as usize {
                    let at = shoff as usize + i * shentsize as usize;
                    if at + 64 > self.buf.len() {
                        break;
                    }
                    let sh_type =
                        u32::from_le_bytes(self.buf[at + 4..at + 8].try_into().unwrap_or([0; 4]));
                    if sh_type == SHT_NOTE {
                        let offset = u64::from_le_bytes(
                            self.buf[at + 24..at + 32].try_into().unwrap_or([0; 8]),
                        ) as usize;
                        let size = u64::from_le_bytes(
                            self.buf[at + 32..at + 40].try_into().unwrap_or([0; 8]),
                        ) as usize;
                        spans.push((offset, size));
                    }
                }
            }
        }
        spans
    }

    fn phdr(&self, want: u32) -> Option<(usize, usize)> {
        let phoff = self.u64_at(32)? as usize;
        let phentsize = self.u16_at(54)? as usize;
        let phnum = self.u16_at(56)? as usize;
        for i in 0..phnum {
            let at = phoff + i * phentsize;
            if at + 56 > self.buf.len() {
                return None;
            }
            let p_type = u32::from_le_bytes(self.buf[at..at + 4].try_into().ok()?);
            if p_type == want {
                let offset =
                    u64::from_le_bytes(self.buf[at + 8..at + 16].try_into().ok()?) as usize;
                let filesz =
                    u64::from_le_bytes(self.buf[at + 32..at + 40].try_into().ok()?) as usize;
                return Some((offset, filesz));
            }
        }
        None
    }

    fn vaddr_to_off(&self, va: u64) -> Option<u64> {
        let phoff = self.u64_at(32)? as usize;
        let phentsize = self.u16_at(54)? as usize;
        let phnum = self.u16_at(56)? as usize;
        for i in 0..phnum {
            let at = phoff + i * phentsize;
            if at + 56 > self.buf.len() {
                break;
            }
            let p_type = u32::from_le_bytes(self.buf[at..at + 4].try_into().ok()?);
            if p_type != PT_LOAD {
                continue;
            }
            let offset = u64::from_le_bytes(self.buf[at + 8..at + 16].try_into().ok()?);
            let vaddr = u64::from_le_bytes(self.buf[at + 16..at + 24].try_into().ok()?);
            let filesz = u64::from_le_bytes(self.buf[at + 32..at + 40].try_into().ok()?);
            if va >= vaddr && va < vaddr + filesz {
                return Some(offset + (va - vaddr));
            }
        }
        None
    }

    fn u16_at(&self, off: usize) -> Option<u16> {
        self.buf
            .get(off..off + 2)?
            .try_into()
            .ok()
            .map(u16::from_le_bytes)
    }

    fn u64_at(&self, off: usize) -> Option<u64> {
        self.buf
            .get(off..off + 8)?
            .try_into()
            .ok()
            .map(u64::from_le_bytes)
    }
}

fn parse_notes(buf: &[u8], off: usize, size: usize, out: &mut Vec<Vec<u8>>) {
    let end = off.saturating_add(size).min(buf.len());
    let mut i = off;
    while i + 12 <= end {
        let namesz = u32::from_le_bytes(buf[i..i + 4].try_into().unwrap_or([0; 4])) as usize;
        let descsz = u32::from_le_bytes(buf[i + 4..i + 8].try_into().unwrap_or([0; 4])) as usize;
        let n_type = u32::from_le_bytes(buf[i + 8..i + 12].try_into().unwrap_or([0; 4]));
        i += 12;
        if i + namesz > end {
            break;
        }
        let name = &buf[i..i + namesz];
        i += align4(namesz);
        if i + descsz > end {
            break;
        }
        let desc = &buf[i..i + descsz];
        i += align4(descsz);
        if n_type == ELF_NOTE_FDO_DLOPEN && is_fdo_name(name) {
            out.push(desc.to_vec());
        }
    }
}

fn is_fdo_name(name: &[u8]) -> bool {
    name == b"FDO\0" || name == b"FDO"
}

fn align4(n: usize) -> usize {
    n.div_ceil(4) * 4
}

fn cstr_at(buf: &[u8], off: usize) -> Option<String> {
    if off >= buf.len() {
        return None;
    }
    let end = buf[off..].iter().position(|&b| b == 0).map(|n| off + n)?;
    Some(String::from_utf8_lossy(&buf[off..end]).into_owned())
}
