//! A freshly formatted card in memory: a partition table and one FAT16 volume, with files in its root folder.
//! Laid out after Microsoft's FAT specification; nothing here comes from the camera. Only the part of the card in
//! use is made: `Card` holds the rest as zeros.

const SECTOR: usize = 512;
/// 512 MiB. The Video app records only with 400 MiB free: twice the 200 MiB that it counts for a minute (0x21A8C).
const TOTAL: usize = 0x10_0000;
const START: usize = 0x800;
const PER_CLUSTER: usize = 16;
const RESERVED: usize = 4;
const FAT: usize = 256;
const ROOT_ENTRIES: usize = 512;
const CLUSTER: usize = PER_CLUSTER * SECTOR;
/// Where the root folder and the first cluster are, in bytes from the start of the volume
const ROOT: usize = (RESERVED + 2 * FAT) * SECTOR;
const DATA: usize = ROOT + ROOT_ENTRIES * 32;

/// Sum over the 8.3 name, which ties the long name's records to it.
fn checksum(short: &[u8; 11]) -> u8 {
    short
        .iter()
        .fold(0u8, |s, b| s.rotate_right(1).wrapping_add(*b))
}

/// Root folder records for one file: its long name, last part first, then the 8.3 record.
fn records(name: &str, index: usize, cluster: usize, len: usize) -> Vec<u8> {
    let short: [u8; 11] = format!("FILE~{index:<3}BIN")
        .into_bytes()
        .try_into()
        .unwrap();
    let mut units: Vec<u16> = name.encode_utf16().collect();
    if !units.len().is_multiple_of(13) {
        units.push(0);
        units.resize(units.len().next_multiple_of(13), 0xffff);
    }
    let parts: Vec<&[u16]> = units.chunks(13).collect();
    let mut out = vec![];
    for (i, p) in parts.iter().enumerate().rev() {
        let last = if i + 1 == parts.len() { 0x40 } else { 0 };
        let mut r = [0u8; 32];
        r[0] = last | (i + 1) as u8;
        r[11] = 0x0f;
        r[13] = checksum(&short);
        let places = (1..11)
            .step_by(2)
            .chain((14..26).step_by(2))
            .chain([28, 30]);
        for (at, u) in places.zip(*p) {
            r[at..at + 2].copy_from_slice(&u.to_le_bytes());
        }
        out.extend(r);
    }
    let mut r = [0u8; 32];
    r[..11].copy_from_slice(&short);
    r[11] = 0x20;
    r[24..26].copy_from_slice(&0x5c21u16.to_le_bytes()); // changed on 2026-01-01
    r[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    r[28..32].copy_from_slice(&(len as u32).to_le_bytes());
    out.extend(r);
    out
}

/// A 512 MiB card holding `files` (name, contents).
pub fn with_files(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut card = vec![0u8; START * SECTOR + DATA];
    let size = TOTAL - START;
    let e = 446;
    card[e + 4] = 6; // FAT16
    card[e + 8..e + 12].copy_from_slice(&(START as u32).to_le_bytes());
    card[e + 12..e + 16].copy_from_slice(&(size as u32).to_le_bytes());
    card[510..512].copy_from_slice(&[0x55, 0xaa]);

    let vol = &mut card[START * SECTOR..];
    vol[..11].copy_from_slice(b"\xeb\x3c\x90MSDOS5.0");
    vol[11..13].copy_from_slice(&(SECTOR as u16).to_le_bytes());
    vol[13] = PER_CLUSTER as u8;
    vol[14..16].copy_from_slice(&(RESERVED as u16).to_le_bytes());
    vol[16] = 2;
    vol[17..19].copy_from_slice(&(ROOT_ENTRIES as u16).to_le_bytes());
    vol[21] = 0xf8;
    vol[22..24].copy_from_slice(&(FAT as u16).to_le_bytes());
    vol[24] = 63;
    vol[26] = 255;
    vol[28..32].copy_from_slice(&(START as u32).to_le_bytes());
    vol[32..36].copy_from_slice(&(size as u32).to_le_bytes());
    vol[36] = 0x80;
    vol[38] = 0x29;
    vol[43..62].copy_from_slice(b"EMULATOR   FAT16   ");
    vol[510..512].copy_from_slice(&[0x55, 0xaa]);

    let clusters = (size * SECTOR - DATA) / CLUSTER;
    let mut fat = vec![0u16; FAT * SECTOR / 2];
    fat[0] = 0xfff8;
    fat[1] = 0xffff;
    let mut next = 2;
    let mut folder = vec![];
    let mut contents = vec![];
    for (i, (name, d)) in files.iter().enumerate() {
        let n = d.len().div_ceil(CLUSTER);
        if next - 2 + n > clusters {
            return Err(format!("{name}: the 512 MiB card is full"));
        }
        // Each cluster of the file gives the next one, the last one a mark
        for (c, link) in fat.iter_mut().enumerate().skip(next).take(n) {
            *link = if c + 1 == next + n {
                0xffff
            } else {
                c as u16 + 1
            };
        }
        contents.extend(d);
        contents.resize((next + n - 2) * CLUSTER, 0);
        folder.extend(records(name, i + 1, if n > 0 { next } else { 0 }, d.len()));
        next += n;
    }
    if folder.len() > ROOT_ENTRIES * 32 {
        return Err("too many files for the root folder".into());
    }
    vol[ROOT..ROOT + folder.len()].copy_from_slice(&folder);
    let bytes: Vec<u8> = fat.iter().flat_map(|w| w.to_le_bytes()).collect();
    for copy in 0..2 {
        let at = (RESERVED + copy * FAT) * SECTOR;
        vol[at..at + bytes.len()].copy_from_slice(&bytes);
    }
    card.extend(contents);
    Ok(card)
}
