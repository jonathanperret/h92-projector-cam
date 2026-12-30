//! The card of the window: a file in the user's folder for programs' data, made at the first start. The camera's
//! writes go to it at once, so that what a game saves outlives the program, however that ends.
use fat::{Disk, DiskError, Entry, Mode, Volume};
use h92emu::cardimage;
use h92emu::periph::sdc::{Card, Storage, BLOCK};
use std::cell::RefCell;
use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const NAME: &str = "card.img";
/// The folders where `cardimage::placed` gives numbers for names
const NUMBERED: [&str; 2] = ["PHOTO", "VIDEO"];

/// The folder of the program's data for this user. `variable` gives an environment variable.
pub fn folder(variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    // A path that is not absolute counts as none, as the XDG specification has it
    let path = |name| {
        variable(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let data = if cfg!(windows) {
        path("APPDATA")
    } else if cfg!(target_os = "macos") {
        path("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        path("XDG_DATA_HOME").or_else(|| path("HOME").map(|h| h.join(".local/share")))
    };
    let data = data.ok_or("the folder for programs' data is not known")?;
    Ok(data.join("h92emu"))
}

/// The kept card. The file is locked for as long as this, or the `Card` made of it, lives.
pub struct Kept {
    file: File,
    pub path: PathBuf,
    size: usize,
}

impl Kept {
    /// Opens the card in `folder`, or makes it. A file that is in use or not sound stays as it is, and the error says
    /// what is wrong.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let path = folder.join(NAME);
        let failed = |e: io::Error| format!("{}: {e}", path.display());
        std::fs::create_dir_all(folder).map_err(failed)?;
        let mut options = File::options();
        options.read(true).write(true).create(true).truncate(false);
        let file = options.open(&path).map_err(failed)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(format!("another window uses {}", path.display()));
            }
            Err(TryLockError::Error(e)) => return Err(failed(e)),
        }
        if file.metadata().map_err(failed)?.len() == 0 {
            make(&file).map_err(failed)?;
        }
        let size = file.metadata().map_err(failed)?.len() as usize;
        check(&file, size).map_err(|e| {
            let path = path.display();
            format!("{path} is damaged ({e}). It stays as it is; repair it, or delete it for a new card")
        })?;
        Ok(Kept { file, path, size })
    }

    /// Puts files on the card where `cardimage::placed` has them. One with the same name is replaced if its contents
    /// are others; all else stays.
    pub fn put(&self, files: Vec<(String, Vec<u8>)>) -> Result<(), String> {
        if files.is_empty() {
            return Ok(());
        }
        let mut volume: Volume<Blocks> = Volume::new(Blocks(self));
        let failed = |e| format!("{}: {e:?}", self.path.display());
        volume.mount().map_err(failed)?;
        let mut there = vec![];
        for folder in NUMBERED {
            let Ok(mut list) = volume.list(&format!("/{folder}")) else {
                continue; // no such folder yet
            };
            let mut e = Entry::EMPTY;
            while volume.next(&mut list, &mut e).map_err(failed)? {
                there.push(format!("{folder}/{}", e.name().collect::<String>()));
            }
        }
        let placed = cardimage::placed_among(files, &there, |path, d| {
            matches!(same(&mut volume, &format!("/{path}"), d), Ok(true))
        });
        for (path, d) in placed {
            put(&mut volume, &path, &d).map_err(|e| {
                let card = self.path.display();
                match e {
                    fat::Error::Full => format!("{path}: no room for it on the card {card}"),
                    e => format!("{path}: cannot be put on the card {card}: {e:?}"),
                }
            })?;
        }
        volume.unmount().map_err(failed)
    }

    /// The card for the camera's slot
    pub fn card(self) -> Card {
        let size = self.size;
        Card::with_storage(Box::new(Written(self, false)), size)
    }
}

/// An empty card. Its unused part takes no room on the disk.
fn make(mut file: &File) -> io::Result<()> {
    let card = cardimage::with_files(&[]).map_err(io::Error::other)?;
    sparse(file);
    file.write_all(&card)?;
    file.set_len(Card::new(card).size as u64)
}

/// The other systems do so by themselves.
#[cfg(not(windows))]
fn sparse(_: &File) {}
#[cfg(windows)]
fn sparse(file: &File) {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::{null, null_mut};
    const FSCTL_SET_SPARSE: u32 = 0x900c4;
    #[link(name = "kernel32")]
    extern "system" {
        fn DeviceIoControl(
            file: *mut c_void,
            code: u32,
            input: *const c_void,
            input_len: u32,
            output: *mut c_void,
            output_len: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }
    let mut returned = 0;
    // SAFETY: the handle is open, and this request has neither input nor output. If it fails the file is only larger.
    unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            null(),
            0,
            null_mut(),
            0,
            &mut returned,
            null_mut(),
        )
    };
}

fn read_at(mut file: &File, at: usize, to: &mut [u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(at as u64))?;
    file.read_exact(to)
}
fn write_at(mut file: &File, at: usize, from: &[u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(at as u64))?;
    file.write_all(from)
}

fn check(file: &File, size: usize) -> Result<(), String> {
    let trouble = RefCell::new(None);
    // The table of clusters is read a few bytes at a time
    let page = RefCell::new((usize::MAX, vec![]));
    const PAGE: usize = 0x1_0000;
    let read = |at: usize, n: usize| {
        let mut d = vec![0; n];
        // What lies beyond the end is found missing by the length
        let have = n.min(size.saturating_sub(at));
        if let Err(e) = read_at(file, at, &mut d[..have]) {
            trouble.borrow_mut().get_or_insert(e);
        }
        d
    };
    let result = cardimage::check(size, &|at, n| {
        let inside = at % PAGE;
        if inside + n > PAGE {
            return read(at, n);
        }
        let mut page = page.borrow_mut();
        if page.0 != at - inside {
            *page = (at - inside, read(at - inside, PAGE));
        }
        page.1[inside..inside + n].to_vec()
    });
    match trouble.into_inner() {
        Some(e) => Err(e.to_string()),
        None => result,
    }
}

/// The file at `path` has the contents `d`.
fn same(volume: &mut Volume<Blocks>, path: &str, d: &[u8]) -> Result<bool, fat::Error> {
    let mut e = Entry::EMPTY;
    match volume.stat(path, &mut e) {
        Err(fat::Error::NotFound) => return Ok(false),
        r => r?,
    }
    if e.is_dir() || e.size() != d.len() as u64 {
        return Ok(false);
    }
    let file = volume.open(path, Mode::Read)?;
    let mut have = vec![0; d.len()];
    let read = volume.read(file, &mut have);
    volume.close(file)?;
    Ok(read? == d.len() && have == d)
}

fn put(volume: &mut Volume<Blocks>, path: &str, d: &[u8]) -> Result<(), fat::Error> {
    for (end, _) in path.match_indices('/') {
        match volume.create_dir(&format!("/{}", &path[..end])) {
            Ok(()) | Err(fat::Error::Exists) => {}
            Err(e) => return Err(e),
        }
    }
    let path = format!("/{path}");
    if same(volume, &path, d)? {
        return Ok(());
    }
    // An old file is not emptied for one that has no room
    let mut e = Entry::EMPTY;
    let old = volume.stat(&path, &mut e).map_or(0, |()| e.size());
    let cluster = volume.cluster_bytes() as u64;
    let room = volume.free_bytes()? + old.next_multiple_of(cluster);
    if (d.len() as u64).next_multiple_of(cluster) > room {
        return Err(fat::Error::Full);
    }
    let file = volume.open(&path, Mode::Replace)?;
    let written = volume.write(file, d);
    volume.close(file)?;
    written
}

/// The card as the crate `fat` wants it
struct Blocks<'a>(&'a Kept);

impl Blocks<'_> {
    fn done(&self, r: io::Result<()>) -> Result<(), DiskError> {
        r.map_err(|e| {
            eprintln!("{}: {e}", self.0.path.display());
            DiskError::Failed
        })
    }
}

impl Disk for Blocks<'_> {
    fn sectors(&self) -> u32 {
        (self.0.size / BLOCK).try_into().unwrap_or(u32::MAX)
    }
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError> {
        self.done(read_at(&self.0.file, sector as usize * BLOCK, to))
    }
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError> {
        self.done(write_at(&self.0.file, sector as usize * BLOCK, from))
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        Ok(()) // what is written outlives the program without
    }
}

/// The card in the camera's slot, and whether a fault has been reported
struct Written(Kept, bool);

impl Written {
    fn report(&mut self, what: &str, r: io::Result<()>) {
        if let (Err(e), false) = (r, self.1) {
            self.1 = true;
            eprintln!("the card {} cannot be {what}: {e}", self.0.path.display());
        }
    }
}

impl Storage for Written {
    fn read(&mut self, at: usize, to: &mut [u8]) {
        let r = read_at(&self.0.file, at, to);
        self.report("read", r);
    }
    fn write(&mut self, at: usize, from: &[u8]) {
        let r = write_at(&self.0.file, at, from);
        self.report("written; what is saved from now on may be lost", r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, gone at its end. Nothing here asks for the user's folder.
    struct Temporary(PathBuf);
    impl Temporary {
        fn new(name: &str) -> Self {
            let name = format!("h92emu-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&folder);
            Temporary(folder)
        }
        fn open(&self) -> Kept {
            Kept::open(&self.0.join("data")).unwrap()
        }
        fn image(&self) -> PathBuf {
            self.0.join("data").join(NAME)
        }
        fn files(&self) -> Vec<(String, Vec<u8>)> {
            let mut files = cardimage::files(&start_of(&self.image())).unwrap();
            files.sort();
            files
        }
    }
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// 16 MiB: nothing here fills more, and the rest takes long to read.
    fn start_of(image: &Path) -> Vec<u8> {
        let mut d = vec![];
        let start = File::open(image).unwrap().take(16 << 20);
        { start }.read_to_end(&mut d).unwrap();
        d
    }
    fn file(name: &str, len: usize, fill: u8) -> (String, Vec<u8>) {
        (name.into(), vec![fill; len])
    }
    /// What an app does when it saves a game, through the camera's blocks
    fn save(kept: &Kept, path: &str, d: &[u8]) {
        let mut v: Volume<Blocks> = Volume::new(Blocks(kept));
        v.mount().unwrap();
        let f = v.open(path, Mode::Replace).unwrap();
        v.write(f, d).unwrap();
        v.unmount().unwrap();
    }

    #[test]
    fn kept_between_runs() {
        let t = Temporary::new("runs");
        let game = file("A game with a long name.gba", 70_000, 1);
        let kept = t.open();
        assert_eq!(kept.path, t.image());
        assert_eq!(std::fs::metadata(t.image()).unwrap().len(), 1 << 31);
        kept.put(vec![game.clone(), file("note.txt", 3, 2)])
            .unwrap();
        save(&kept, "/ROMS/GBA/A game with a long name.sav", &[9; 40_000]);
        drop(kept);

        let expected = |game: (String, Vec<u8>)| {
            vec![
                (format!("ROMS/GBA/{}", game.0), game.1),
                file("ROMS/GBA/A game with a long name.sav", 40_000, 9),
                file("note.txt", 3, 2),
            ]
        };
        assert_eq!(t.files(), expected(game.clone()));
        // The same file changes nothing; others replace it, larger and smaller
        let before = std::fs::metadata(t.image()).unwrap().modified().unwrap();
        t.open().put(vec![game.clone()]).unwrap();
        let after = std::fs::metadata(t.image()).unwrap().modified().unwrap();
        assert_eq!(before, after);
        for (len, fill) in [(300_000, 3), (10, 4), (0, 5), (70_000, 6)] {
            let game = file(&game.0, len, fill);
            t.open().put(vec![game.clone()]).unwrap();
            assert_eq!(t.files(), expected(game));
            t.open(); // sound
        }
        // Another capitalisation is the same name
        t.open().put(vec![file("NOTE.TXT", 5, 7)]).unwrap();
        assert_eq!(t.files().len(), 3);
        assert_eq!(t.files()[2].1, [7; 5]);
    }

    #[cfg(unix)]
    #[test]
    fn takes_little_room() {
        use std::os::unix::fs::MetadataExt;
        let t = Temporary::new("room");
        t.open();
        let blocks = std::fs::metadata(t.image()).unwrap().blocks();
        assert!(blocks * 512 < 4 << 20, "{blocks}");
    }

    #[test]
    fn photos_get_free_numbers() {
        let t = Temporary::new("photos");
        t.open().put(vec![file("a.jpg", 10, 1)]).unwrap();
        t.open().put(vec![file("b.jpg", 10, 2)]).unwrap();
        t.open().put(vec![file("a.jpg", 10, 1)]).unwrap();
        let expected = [
            file("PHOTO/PHO00000.JPG", 10, 1),
            file("PHOTO/PHO00001.JPG", 10, 2),
        ];
        assert_eq!(t.files(), expected);
    }

    #[test]
    fn one_window_at_a_time() {
        let t = Temporary::new("windows");
        let first = t.open();
        let second = Kept::open(&t.0.join("data")).err().unwrap();
        assert!(second.contains("another window"), "{second}");
        // The lock goes with the card into the slot
        let card = first.card();
        assert!(Kept::open(&t.0.join("data")).is_err());
        drop(card);
        t.open();
    }

    #[test]
    fn damaged() {
        let t = Temporary::new("damaged");
        t.open().put(vec![file("a.gba", 100_000, 1)]).unwrap();
        let sound = start_of(&t.image());
        let mut no_table = sound.clone();
        no_table[(0x800 + 4) * BLOCK..][..BLOCK].fill(0);
        for (start, len) in [
            (&sound[..], 1 << 20),
            (&sound, (1 << 31) - 512),
            (&no_table, 1 << 31),
            (b"text", 4),
        ] {
            std::fs::write(t.image(), start).unwrap();
            let image = File::options().write(true).open(t.image()).unwrap();
            image.set_len(len).unwrap();
            let before = start_of(&t.image());
            let e = Kept::open(&t.0.join("data")).err().unwrap();
            assert!(e.contains("damaged"), "{e}");
            assert_eq!(std::fs::metadata(t.image()).unwrap().len(), len);
            assert!(start_of(&t.image()) == before, "it was changed");
        }
        std::fs::remove_file(t.image()).unwrap();
        t.open();
        assert!(t.files().is_empty());
    }

    #[test]
    fn too_large_a_file_leaves_the_old_one() {
        let t = Temporary::new("full");
        let kept = t.open();
        kept.put(vec![file("a.bin", 10, 1)]).unwrap();
        // Another file takes all but 1 MiB: only its size is written, not its contents
        let mut v: Volume<Blocks> = Volume::new(Blocks(&kept));
        v.mount().unwrap();
        let f = v.open("/large", Mode::CreateNew).unwrap();
        let free = v.free_bytes().unwrap();
        v.seek(f, free - (1 << 20)).unwrap();
        v.unmount().unwrap();
        let e = kept.put(vec![file("a.bin", 2 << 20, 2)]).unwrap_err();
        assert!(e.contains("no room"), "{e}");
        assert_eq!(contents(&kept, "/a.bin"), [1; 10], "the old file is there");
        kept.put(vec![file("a.bin", 1 << 20, 2)]).unwrap();
    }
    fn contents(kept: &Kept, path: &str) -> Vec<u8> {
        let mut v: Volume<Blocks> = Volume::new(Blocks(kept));
        v.mount().unwrap();
        let f = v.open(path, Mode::Read).unwrap();
        let mut d = vec![0; 100];
        let n = v.read(f, &mut d).unwrap();
        d.truncate(n);
        d
    }

    #[test]
    fn places() {
        let one = |name: &'static str, value: &'static str| {
            folder(move |n| (n == name).then(|| value.into()))
        };
        assert!(folder(|_| None).is_err());
        if cfg!(target_os = "macos") {
            let expected = Path::new("/somewhere/Library/Application Support/h92emu");
            assert_eq!(one("HOME", "/somewhere").unwrap(), expected);
        } else if cfg!(unix) {
            let expected = Path::new("/somewhere/.local/share/h92emu");
            assert_eq!(one("HOME", "/somewhere").unwrap(), expected);
            assert_eq!(one("XDG_DATA_HOME", "/d").unwrap(), Path::new("/d/h92emu"));
            assert!(one("XDG_DATA_HOME", "d").is_err());
        }
    }
}
