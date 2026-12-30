//! A freshly formatted card in memory: a partition table and one FAT16 volume, with files in its root folder
//! or in others (`PHOTO/PHO00001.JPG`). Laid out after Microsoft's FAT specification; nothing here
//! comes from the camera. Only the part of the card in use is made: `Card` holds the rest as zeros.

use std::cell::RefCell;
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

/// A folder to be made: the records of its files, and the folders in it
#[derive(Default)]
struct Folder {
    records: Vec<u8>,
    inner: BTreeMap<[u8; 11], Folder>,
}

impl Folder {
    /// Stores it with all that is in it, and gives its first cluster. `parent` is that of the folder around it, 0 for
    /// the root folder.
    fn store(&self, store: &mut Clusters, parent: usize) -> Result<usize, String> {
        // Its clusters come first, since the folders in it name them. It ends with an empty record
        let len = (3 + self.inner.len()) * 32 + self.records.len();
        let own = store.add(&vec![0; len.next_multiple_of(CLUSTER)])?;
        let mut d = record(b".          ", FOLDER, own, 0).to_vec();
        d.extend(record(b"..         ", FOLDER, parent, 0));
        d.extend(&self.records);
        for (name, folder) in &self.inner {
            d.extend(record(name, FOLDER, folder.store(store, own)?, 0));
        }
        store.contents[(own - 2) * CLUSTER..][..d.len()].copy_from_slice(&d);
        Ok(own)
    }
}

/// Puts photos and videos where Album looks for them, and MP3 files where My music does; ELF and WAD files and
/// DOOM's saved game go to `APPS`, where the H92 SDK's launcher looks, GBA files and other saved games to `ROMS/GBA`. Album takes only names like `PHO00001.JPG` and
/// `MOV00001.AVI` (read, 0x43D34), so files with other names get the first free number. Other kinds stay in the root
/// folder.
pub fn placed(files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    placed_among(files, &[], |_, _| false)
}

/// The same for a card that has files already, `there`. A photo or video gets a number that is free there, but for one
/// that is there already: `same` tells whether the file of that path has these contents.
pub fn placed_among(
    files: Vec<(String, Vec<u8>)>,
    there: &[String],
    mut same: impl FnMut(&str, &[u8]) -> bool,
) -> Vec<(String, Vec<u8>)> {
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
    let other = |name: &str| {
        let ending = name.rsplit_once('.')?.1.to_ascii_uppercase();
        let folder = match &*ending {
            "MP3" => "MP3",
            "ELF" | "WAD" => "APPS",
            "SAV" if name.eq_ignore_ascii_case("doom.sav") => "APPS",
            "GBA" | "SAV" => "ROMS/GBA",
            _ => return None,
        };
        Some(format!("{folder}/{name}"))
    };
    let given: BTreeSet<String> = files.iter().filter_map(|(n, _)| own(n)).collect();
    let mut used = given.clone();
    used.extend(there.iter().map(|p| p.to_ascii_uppercase()));
    files
        .into_iter()
        .map(|(name, d)| {
            let path = own(&name).or_else(|| other(&name)).or_else(|| {
                let (start, end) = kind(&name)?;
                let mut old = there.iter().map(|p| p.to_ascii_uppercase());
                let old = old.find(|p| p.starts_with(start) && !given.contains(p) && same(p, &d));
                old.or_else(|| {
                    (0..10000)
                        .map(|i| format!("{start}{i:05}{end}"))
                        .find(|p| used.insert(p.clone()))
                })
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
    let mut root = Folder::default();
    for (i, (path, d)) in files.iter().enumerate() {
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut folder = &mut root;
        for name in folders.split('/').filter(|_| !folders.is_empty()) {
            let short = short_name(name).ok_or(format!("{path}: no such folder can be made"))?;
            folder = folder.inner.entry(short).or_default();
        }
        let cluster = store.add(d).map_err(|e| format!("{path}: {e}"))?;
        folder
            .records
            .extend(records(name, i + 1, cluster, d.len()));
    }
    let mut inner = vec![];
    for (name, folder) in &root.inner {
        inner.extend(record(name, FOLDER, folder.store(&mut store, 0)?, 0));
    }
    let root = [root.records, inner].concat();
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

/// All the files on a card, FAT16 or FAT32, with the path of each: folders before the name, separated by `/`.
pub fn files(card: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    // The image may end early; zeros follow
    let get = |at: usize, n: usize| {
        let have = card.get(at..).unwrap_or(&[]);
        let mut d = have[..n.min(have.len())].to_vec();
        d.resize(n, 0);
        d
    };
    let fs = Volume::new(&get)?;
    let mut out = vec![];
    fs.folder(&fs.root()?, "", 0, &mut |name, clusters, len| {
        if !name.ends_with('/') {
            let mut d = fs.contents(&clusters);
            d.truncate(len);
            out.push((name, d));
        }
        Ok(())
    })?;
    Ok(out)
}

/// Looks whether a card of `size` bytes is sound: a volume that is all there, each file and folder with its chain of
/// clusters, and no cluster in two of them. Clusters that belong to nothing are no fault: they stay behind when a card
/// is taken out during a write. `get` gives the bytes from a place on.
pub fn check(size: usize, get: &dyn Fn(usize, usize) -> Vec<u8>) -> Result<(), String> {
    let fs = Volume::new(get)?;
    if fs.end > size {
        return Err(format!("{size} bytes of {} are there", fs.end));
    }
    let used = RefCell::new(vec![false; fs.clusters + 2]);
    let take = |name: &str, clusters: &[usize]| {
        let mut used = used.borrow_mut();
        match clusters
            .iter()
            .find(|c| std::mem::replace(&mut used[**c], true))
        {
            Some(c) => Err(format!("{name}: its cluster {c} is in use twice")),
            None => Ok(()),
        }
    };
    if fs.root_cluster != 0 {
        take("the root folder", &fs.chain(fs.root_cluster)?)?;
    }
    fs.folder(&fs.root()?, "", 0, &mut |name, clusters, _| {
        take(&name, &clusters)
    })
}

/// What `Volume::folder` calls for each file and folder
type Each<'a> = dyn FnMut(String, Vec<usize>, usize) -> Result<(), String> + 'a;

/// A volume being read; places are in bytes from the start of the card
struct Volume<'a> {
    get: &'a dyn Fn(usize, usize) -> Vec<u8>,
    /// Where it ends
    end: usize,
    fat: usize,
    /// FAT32: 4 bytes for each cluster
    wide: bool,
    /// FAT16's root folder, and the first cluster
    root: usize,
    data: usize,
    cluster: usize,
    clusters: usize,
    /// FAT32's; 0 on FAT16
    root_cluster: usize,
}

impl<'a> Volume<'a> {
    fn new(get: &'a dyn Fn(usize, usize) -> Vec<u8>) -> Result<Self, String> {
        let mut v = Volume {
            get,
            end: 0,
            fat: 0,
            wide: false,
            root: 0,
            data: 0,
            cluster: 0,
            clusters: 0,
            root_cluster: 0,
        };
        if v.number(510, 2) != 0xaa55 {
            return Err("the card is not formatted".into());
        }
        // A card without a partition table begins with the volume itself: a jump
        let start = match v.number(0, 1) {
            0xeb | 0xe9 => 0,
            _ => v.number(454, 4) * SECTOR,
        };
        let field = |at, n| v.number(start + at, n);
        if field(510, 2) != 0xaa55 || field(11, 2) != SECTOR || field(13, 1) == 0 {
            return Err("no FAT volume of 512-byte sectors on the card".into());
        }
        let fat_size = match field(22, 2) {
            0 => field(36, 4),
            n => n,
        };
        let total = match field(19, 2) {
            0 => field(32, 4),
            n => n,
        };
        let fat = start + field(14, 2) * SECTOR;
        let root = fat + field(16, 1) * fat_size * SECTOR;
        let data = root + (field(17, 2) * 32).next_multiple_of(SECTOR);
        let cluster = field(13, 1) * SECTOR;
        let clusters = (start + total * SECTOR).saturating_sub(data) / cluster;
        if clusters < 4085 {
            return Err("FAT12 is not supported".into());
        }
        let wide = clusters >= 65525;
        let root_cluster = if wide { field(44, 4) } else { 0 };
        (v.fat, v.wide, v.root, v.data) = (fat, wide, root, data);
        v.end = start + total * SECTOR;
        (v.cluster, v.clusters, v.root_cluster) = (cluster, clusters, root_cluster);
        Ok(v)
    }
    fn number(&self, at: usize, n: usize) -> usize {
        let bytes = (self.get)(at, n);
        bytes.iter().rev().fold(0, |v, b| v << 8 | *b as usize)
    }
    /// The records of the root folder
    fn root(&self) -> Result<Vec<u8>, String> {
        Ok(if self.root_cluster == 0 {
            (self.get)(self.root, self.data - self.root)
        } else {
            self.contents(&self.chain(self.root_cluster)?)
        })
    }
    fn contents(&self, clusters: &[usize]) -> Vec<u8> {
        let get = |c: &usize| (self.get)(self.data + (c - 2) * self.cluster, self.cluster);
        clusters.iter().flat_map(get).collect()
    }
    /// The clusters of a chain
    fn chain(&self, first: usize) -> Result<Vec<usize>, String> {
        let mut out = vec![];
        let (mut c, mut left) = (first, self.clusters);
        while (2..self.clusters + 2).contains(&c) && left > 0 {
            out.push(c);
            c = if self.wide {
                self.number(self.fat + 4 * c, 4) & 0xfff_ffff
            } else {
                self.number(self.fat + 2 * c, 2)
            };
            left -= 1;
        }
        let end = if self.wide { 0xfff_fff8 } else { 0xfff8 };
        if c < end {
            return Err(format!("a chain of clusters goes to {c:#x}"));
        }
        Ok(out)
    }
    /// Gives each file and folder in a folder to `each`: path, clusters, length. A folder's path ends with `/`.
    fn folder(
        &self,
        records: &[u8],
        path: &str,
        depth: usize,
        each: &mut Each,
    ) -> Result<(), String> {
        if depth > 16 {
            return Err(format!("{path}: too deep"));
        }
        // The long name's parts come before the record, last part first
        let mut long: Vec<u16> = vec![];
        for r in records.as_chunks::<32>().0 {
            let number = |at: usize| r[at] as usize | (r[at + 1] as usize) << 8;
            match (r[0], r[11]) {
                (0, _) => break,
                (0xe5, _) => long.clear(),
                (_, 0x0f) => {
                    let at = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
                    let part = at.map(|at| number(at) as u16);
                    let units = part.into_iter().take_while(|u| *u != 0);
                    long.splice(0..0, units);
                }
                // The volume's name
                (_, a) if a & 8 != 0 => long.clear(),
                (first, a) => {
                    let name = match std::mem::take(&mut long) {
                        l if l.is_empty() => plain_name(r),
                        l => String::from_utf16_lossy(&l),
                    };
                    let cluster = number(26) | if self.wide { number(20) << 16 } else { 0 };
                    let len = number(28) | number(30) << 16;
                    let name = format!("{path}{name}");
                    let chain = || self.chain(cluster).map_err(|e| format!("{name}: {e}"));
                    if a & FOLDER == 0 {
                        let clusters = if len == 0 { vec![] } else { chain()? };
                        if clusters.len() * self.cluster < len {
                            return Err(format!("{name}: shorter than its {len} bytes"));
                        }
                        each(name, clusters, len)?;
                    } else if first != b'.' {
                        let clusters = chain()?;
                        let inner = self.contents(&clusters);
                        let name = name + "/";
                        each(name.clone(), clusters, 0)?;
                        self.folder(&inner, &name, depth + 1, each)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// The name in a record that has no long one; bits 3 and 4 of byte 12 put its parts in small letters
fn plain_name(r: &[u8; 32]) -> String {
    let part = |d: &[u8], small: bool| {
        let s = String::from_utf8_lossy(d).trim_end().to_string();
        if small {
            s.to_lowercase()
        } else {
            s
        }
    };
    let (stem, ending) = (
        part(&r[..8], r[12] & 8 != 0),
        part(&r[8..11], r[12] & 16 != 0),
    );
    if ending.is_empty() {
        stem
    } else {
        format!("{stem}.{ending}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_back() {
        let files = [
            ("a long name.txt", vec![1; 5]),
            ("NOTE.TXT", vec![]),
            ("PHOTO/PHO00001.JPG", vec![7; CLUSTER + 1]),
        ]
        .map(|(n, d)| (n.to_string(), d));
        let card = with_files(&files).unwrap();
        assert_eq!(super::files(&card).unwrap(), files);
        assert!(super::files(&[0; 512]).is_err() && super::files(&[]).is_err());
    }

    #[test]
    fn checked() {
        let files = [("A.TXT", 1), ("APPS/B.TXT", CLUSTER + 1), ("C.TXT", 9)];
        let files = files.map(|(n, len)| (n.to_string(), vec![7; len]));
        let card = with_files(&files).unwrap();
        let check = |card: &[u8], size| {
            super::check(size, &|at, n| {
                let mut d = card.get(at..).unwrap_or(&[]).to_vec();
                d.resize(n, 0);
                d
            })
        };
        let all = TOTAL * SECTOR;
        assert_eq!(check(&card, all), Ok(()));
        assert!(check(&card, all - 1).is_err());
        assert!(check(&[], all).is_err());
        // Clusters: 2 for A, 3 and 4 for B, 5 for C, 6 the folder
        for (cluster, next, sound) in [
            (3, 0u16, false),  // B ends early
            (3, 5, false),     // and goes on in C
            (6, 6, false),     // the folder goes round
            (9, 0xffff, true), // belongs to nothing
        ] {
            let mut bad = card.clone();
            bad[(START + RESERVED) * SECTOR + 2 * cluster..][..2]
                .copy_from_slice(&next.to_le_bytes());
            assert_eq!(check(&bad, all).is_ok(), sound, "{cluster} {next}");
        }
    }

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
    fn folders_in_folders() {
        let paths = [
            "A.TXT",
            "ROMS/b.txt",
            "ROMS/GBA/A long name.gba",
            "ROMS/GBA/C.TXT",
            "ROMS/NES/D.TXT",
        ];
        let mut files: Vec<(String, Vec<u8>)> = paths.map(|p| (p.into(), p.into())).into();
        let card = with_files(&files).unwrap();
        let get = |at: usize, n: usize| {
            let mut d = card.get(at..).unwrap_or(&[]).to_vec();
            d.resize(n, 0);
            d
        };
        assert_eq!(super::check(TOTAL * SECTOR, &get), Ok(()));
        let mut there = super::files(&card).unwrap();
        there.sort();
        files.sort();
        assert_eq!(there, files);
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
            "doom1.wad",
            "game.gba",
            "game.sav",
            "DOOM.SAV",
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
            "APPS/doom1.wad",
            "ROMS/GBA/game.gba",
            "ROMS/GBA/game.sav",
            "APPS/DOOM.SAV",
        ];
        assert_eq!(placed, expected);

        // On a card with photos
        let there = [
            "PHOTO/PHO00000.JPG",
            "photo/pho00002.jpg",
            "ROMS/GBA/game.gba",
        ];
        let there = there.map(String::from);
        let files = ["a.jpg", "b.jpg", "PHO00000.JPG", "game.gba"];
        let files = files.map(|n| (n.to_string(), n.into())).into();
        let placed = placed_among(files, &there, |path, d| {
            path.contains("00002") && d == b"b.jpg"
        });
        let placed: Vec<String> = placed.into_iter().map(|f| f.0).collect();
        let expected = [
            "PHOTO/PHO00001.JPG",
            "PHOTO/PHO00002.JPG",
            "PHOTO/PHO00000.JPG",
            "ROMS/GBA/game.gba",
        ];
        assert_eq!(placed, expected);
    }
}
