//! Crockford Base32 digest text from git-bolt SPEC.md section 2.2.
//! 52 lowercase characters hold 256 bits plus a 4-bit version.

const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
pub const LEN: usize = 52;

const VALUES: [Option<u8>; 256] = {
    let mut values = [None; 256];
    let mut i = 0;
    while i < 32 {
        values[ALPHABET[i] as usize] = Some(i as u8);
        i += 1;
    }
    values
};

pub fn encode(digest: &[u8; 32], version: u8) -> String {
    assert!(version < 16, "a version has four bits");
    let mut bytes = [0; 33];
    bytes[..32].copy_from_slice(digest);
    bytes[32] = version << 4;
    let value = |i: usize| {
        let (at, shift) = (5 * i / 8, 5 * i % 8);
        let two = u16::from(bytes[at]) << 8 | u16::from(bytes.get(at + 1).copied().unwrap_or(0));
        two >> (11 - shift) & 31
    };
    (0..LEN)
        .map(|i| char::from(ALPHABET[usize::from(value(i))]))
        .collect()
}

pub fn decode(text: &str) -> Result<([u8; 32], u8), String> {
    let value = |c: char| {
        u8::try_from(c as u32)
            .ok()
            .and_then(|b| VALUES[usize::from(b)])
    };
    if let Some(c) = text.chars().find(|c| value(*c).is_none()) {
        return Err(format!("no {c:?} in a digest"));
    }
    if text.len() != LEN {
        return Err(format!("a digest has {LEN} characters, not {}", text.len()));
    }
    let mut bytes = [0; 33];
    for (i, value) in text.chars().filter_map(value).enumerate() {
        let (at, shift) = (5 * i / 8, 5 * i % 8);
        let two = u16::from(value) << (11 - shift);
        bytes[at] |= (two >> 8) as u8;
        bytes[at + 1] |= two as u8;
    }
    let (digest, rest) = bytes.split_first_chunk().expect("33 bytes");
    Ok((*digest, rest[0] >> 4))
}
