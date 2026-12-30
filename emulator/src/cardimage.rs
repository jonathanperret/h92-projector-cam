//! A freshly formatted card in memory: a partition table and one FAT16 volume, with files in its root folder
//! or in folders one level down (`PHOTO/PHO00001.JPG`). Laid out after Microsoft's FAT specification; nothing here
//! comes from the camera. Only the part of the card in use is made: `Card` holds the rest as zeros.

use std::collections::{BTreeMap, BTreeSet};

const SECTOR: usize = 512;
/// 2 GiB, the most that FAT16 holds. The Video app records only with 400 MiB free (0x21A8C), and Cyclic Record with
/// 200 MiB for each of its minutes, 10 at most (0x27CC4).
const TOTAL: usize = 0x40_0000;
const START: usize = 0x800;
const PER_CLUSTER: usize = 64;
const RESERVED: usize = 4;
const FAT: usize = 256;
const ROOT_ENTRIES: usize = 512;
const CLUSTER: usize = PER_CLUSTER * SECTOR;
/// Where the root folder and the first cluster are, in bytes from the start of the volume
const ROOT: usize = (RESERVED + 2 * FAT) * SECTOR;
const DATA: usize = ROOT + ROOT_ENTRIES * 32;
/// Attributes in a record
const FILE: u8 = 0x20;
const FOLDER: u8 = 0x10;

/// Sum over the 8.3 name, which ties the long name's records to it.
fn checksum(short: &[u8; 11]) -> u8 {
    short
        .iter()
        .fold(0u8, |s, b| s.rotate_right(1).wrapping_add(*b))
}

/// The name as the 11 letters of a short record, if it is one already: capitals and digits, 8.3
fn short_name(name: &str) -> Option<[u8; 11]> {
    let (stem, ending) = name.split_once('.').unwrap_or((name, ""));
    let plain = |c: u8| c.is_ascii_uppercase() || c.is_ascii_digit() || b"_-~".contains(&c);
    let good = (1..=8).contains(&stem.len()) && ending.len() <= 3;
    if !good || !stem.bytes().chain(ending.bytes()).all(plain) {
        return None;
    }
    format!("{stem:<8}{ending:<3}").into_bytes().try_into().ok()
}

/// The record of a file or folder, after its 11 letters
fn record(short: &[u8; 11], attributes: u8, cluster: usize, len: usize) -> [u8; 32] {
    let mut r = [0u8; 32];
    r[..11].copy_from_slice(short);
    r[11] = attributes;
    r[24..26].copy_from_slice(&0x5c21u16.to_le_bytes()); // changed on 2026-01-01
    r[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    r[28..32].copy_from_slice(&(len as u32).to_le_bytes());
    r
}

/// Records for one file: its 8.3 record, after its long name, last part first, if the name needs one.
fn records(name: &str, index: usize, cluster: usize, len: usize) -> Vec<u8> {
    if let Some(short) = short_name(name) {
        return record(&short, FILE, cluster, len).into();
    }
    // The stock firmware looks for the ending of this one
    let ending = name.rsplit_once('.').map_or("", |(_, e)| e);
    let ending = ending.chars().filter(char::is_ascii_alphanumeric).take(3);
    let ending = ending.collect::<String>().to_ascii_uppercase();
    let short: [u8; 11] = format!("FILE~{index:<3}{ending:<3}")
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
    out.extend(record(&short, FILE, cluster, len));
    out
}

/// The clusters in use, from number 2 on
struct Clusters {
    fat: Vec<u16>,
    contents: Vec<u8>,
}

impl Clusters {
    /// Stores `d` and gives its first cluster, 0 if it is empty.
    fn add(&mut self, d: &[u8]) -> Result<usize, String> {
        let first = self.fat.len();
        let n = d.len().div_ceil(CLUSTER);
        if first - 2 + n > ((TOTAL - START) * SECTOR - DATA) / CLUSTER {
            return Err("the 2 GiB card is full".into());
        }
        if n == 0 {
            return Ok(0);
        }
        // Each cluster gives the next one, the last one a mark
        self.fat.extend((1..n).map(|i| (first + i) as u16));
        self.fat.push(0xffff);
        self.contents.extend(d);
        self.contents.resize((first + n - 2) * CLUSTER, 0);
        Ok(first)
    }
}

/// Puts photos and videos where Album looks for them, and MP3 files where My music does. Album takes only names like `PHO00001.JPG` and `MOV00001.AVI` (read,
/// 0x43D34), so files with other names get the first free number. Other kinds stay in the root folder.
pub fn placed(files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    let kind = |name: &str| {
        let name = name.to_ascii_uppercase();
        match name.rsplit_once('.')?.1 {
            "JPG" | "JPEG" => Some(("PHOTO/PHO", ".JPG")),
            "AVI" => Some(("VIDEO/MOV", ".AVI")),
            _ => None,
        }
    };
    let own = |name: &str| {
        let (start, end) = kind(name)?;
        let path = format!("{}{}", &start[..6], name.to_ascii_uppercase());
        let digits = path.strip_prefix(start)?.strip_suffix(end)?;
        (digits.len() == 5 && digits.bytes().all(|c| c.is_ascii_digit())).then_some(path)
    };
    let music = |name: &str| {
        let ending = name.rsplit_once('.')?.1;
        (ending.eq_ignore_ascii_case("mp3")).then(|| format!("MP3/{name}"))
    };
    let mut used: BTreeSet<String> = files.iter().filter_map(|(n, _)| own(n)).collect();
    files
        .into_iter()
        .map(|(name, d)| {
            let path = own(&name).or_else(|| music(&name)).or_else(|| {
                let (start, end) = kind(&name)?;
                (0..10000)
                    .map(|i| format!("{start}{i:05}{end}"))
                    .find(|p| used.insert(p.clone()))
            });
            (path.unwrap_or(name), d)
        })
        .collect()
}

/// A 2 GiB card holding `files` (name, contents); a name may begin with a folder's, in capitals, and `/`.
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

    let mut store = Clusters {
        fat: vec![0xfff8, 0xffff],
        contents: vec![],
    };
    let mut root = vec![];
    let mut folders: BTreeMap<[u8; 11], Vec<u8>> = BTreeMap::new();
    for (i, (path, d)) in files.iter().enumerate() {
        let (folder, name) = match path.split_once('/') {
            None => (&mut root, path.as_str()),
            Some((folder, name)) => {
                let short = short_name(folder).filter(|_| !name.contains('/'));
                let short = short.ok_or(format!("{path}: no such folder can be made"))?;
                (folders.entry(short).or_default(), name)
            }
        };
        let cluster = store.add(d).map_err(|e| format!("{path}: {e}"))?;
        folder.extend(records(name, i + 1, cluster, d.len()));
    }
    for (name, files) in &folders {
        let own = store.fat.len();
        let mut d = record(b".          ", FOLDER, own, 0).to_vec();
        d.extend(record(b"..         ", FOLDER, 0, 0));
        d.extend(files);
        // Ends with an empty record
        d.resize((d.len() + 32).next_multiple_of(CLUSTER), 0);
        root.extend(record(name, FOLDER, store.add(&d)?, 0));
    }
    if root.len() > ROOT_ENTRIES * 32 {
        return Err("too many files for the root folder".into());
    }
    vol[ROOT..ROOT + root.len()].copy_from_slice(&root);
    let bytes: Vec<u8> = store.fat.iter().flat_map(|w| w.to_le_bytes()).collect();
    for copy in 0..2 {
        let at = (RESERVED + copy * FAT) * SECTOR;
        vol[at..at + bytes.len()].copy_from_slice(&bytes);
    }
    card.extend(store.contents);
    Ok(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_long_names() {
        let file = |n: &str, d: &[u8]| (n.to_string(), d.to_vec());
        let big = vec![7; CLUSTER + 1];
        let card = with_files(&[
            file("a long name.txt", b"one"),
            file("PHOTO/PHO00001.JPG", &big),
            file("PHOTO/PHO00002.JPG", b""),
        ])
        .unwrap();
        let vol = &card[START * SECTOR..];
        let fat = |c: usize| u16::from_le_bytes([vol[2048 + 2 * c], vol[2049 + 2 * c]]);
        // Clusters: 2 the text, 3 and 4 the photo, 5 the folder
        let links = [2, 3, 4, 5, 6].map(fat);
        assert_eq!(links, [0xffff, 4, 0xffff, 0xffff, 0]);
        // Two records of long name, the 8.3 one, then the folder's
        assert_eq!(&vol[ROOT + 96..][..12], b"PHOTO      \x10");
        assert_eq!(vol[ROOT + 96 + 26], 5);
        let folder = &vol[DATA + 3 * CLUSTER..];
        assert_eq!(&folder[64..][..12], b"PHO00001JPG\x20");
        assert_eq!((folder[64 + 26], folder[96 + 26]), (3, 0));
        assert_eq!(vol[DATA + 2 * CLUSTER], 7);
        assert!(with_files(&[file("a/b/c", b"")]).is_err());
    }

    #[test]
    fn each_kind_in_its_folder() {
        let names = [
            "a.jpeg",
            "pho00000.jpg",
            "Film.AVI",
            "b.JPG",
            "xno_upgrade.bin",
            "My song.mp3",
        ];
        let placed = placed(names.iter().map(|n| (n.to_string(), vec![])).collect());
        let placed: Vec<String> = placed.into_iter().map(|f| f.0).collect();
        let expected = [
            "PHOTO/PHO00001.JPG",
            "PHOTO/PHO00000.JPG",
            "VIDEO/MOV00000.AVI",
            "PHOTO/PHO00002.JPG",
            "xno_upgrade.bin",
            "MP3/My song.mp3",
        ];
        assert_eq!(placed, expected);
    }
}
