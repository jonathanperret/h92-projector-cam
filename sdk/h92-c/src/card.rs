//! The memory card and its files, and what can be read of the flash.
use crate::board::camera;
use crate::heap::{free, malloc};
use core::ffi::{c_char, c_int, c_void, CStr};
use h92::card::{Entry, Error, File, Fs, Mode};

/// `h92_card_problem` of the header.
fn code(e: Error) -> c_int {
    match e {
        Error::NoCard => -1,
        Error::CardFails => -2,
        Error::NoFileSystem => -3,
        Error::Damaged => -4,
        Error::NotFound => -5,
        Error::Exists => -6,
        Error::BadName => -7,
        Error::Denied => -8,
        Error::Full => -9,
        Error::InUse => -10,
        Error::TooManyOpen => -11,
        Error::NoMemory => -12,
    }
}
fn result(r: Result<(), Error>) -> c_int {
    r.map_or_else(code, |()| 0)
}

#[no_mangle]
pub extern "C" fn h92_card_text(problem: c_int) -> *const c_char {
    let text: &CStr = match problem {
        -1 => c"no memory card",
        -2 => c"the memory card fails",
        -3 => c"the card is not formatted as FAT32",
        -4 => c"the card's files are damaged",
        -5 => c"not found on the card",
        -6 => c"the name is taken",
        -7 => c"not a possible name",
        -8 => c"not allowed for this file or folder",
        -9 => c"the card is full",
        -10 => c"the file is in use",
        -11 => c"too many open files",
        -12 => c"not enough memory",
        _ => c"",
    };
    text.as_ptr()
}

fn files() -> Result<Fs, Error> {
    camera().card.mount()
}
unsafe fn path(p: *const c_char) -> Result<&'static str, Error> {
    if p.is_null() {
        return Err(Error::BadName);
    }
    // SAFETY: a C string that stays as long as the call, as the caller promises
    unsafe { CStr::from_ptr(p) }.to_str().map_err(|_| Error::BadName)
}
unsafe fn bytes<'a>(p: *const c_void, size: usize) -> &'a [u8] {
    match size {
        0 => &[],
        // SAFETY: the caller's block
        _ => unsafe { core::slice::from_raw_parts(p.cast(), size) },
    }
}

#[no_mangle]
pub extern "C" fn h92_card_mount() -> c_int {
    result(files().map(|_| ()))
}
#[no_mangle]
pub extern "C" fn h92_card_is_present() -> bool {
    camera().card.is_present()
}

#[no_mangle]
pub unsafe extern "C" fn h92_card_load(name: *const c_char, data: *mut *mut c_void, size: *mut usize) -> c_int {
    let load = || -> Result<(), Error> {
        // SAFETY: the caller's text and variables
        unsafe {
            data.write(core::ptr::null_mut());
            size.write(0);
            let mut file = files()?.open(path(name)?)?;
            let room = usize::try_from(file.size()).map_err(|_| Error::NoMemory)?;
            // One more, so that a text can be ended with a 0, as it is
            let to = malloc(room.checked_add(1).ok_or(Error::NoMemory)?).cast::<u8>();
            if to.is_null() {
                return Err(Error::NoMemory);
            }
            to.write_bytes(0, room + 1);
            match file.read(core::slice::from_raw_parts_mut(to, room)) {
                Ok(n) => size.write(n),
                Err(e) => {
                    free(to.cast());
                    return Err(e);
                }
            }
            data.write(to.cast());
        }
        Ok(())
    };
    result(load())
}
#[no_mangle]
pub unsafe extern "C" fn h92_card_save(name: *const c_char, data: *const c_void, size: usize) -> c_int {
    // SAFETY: the caller's text and block
    result((|| unsafe { files()?.write(path(name)?, bytes(data, size)) })())
}
#[no_mangle]
pub unsafe extern "C" fn h92_card_append(name: *const c_char, data: *const c_void, size: usize) -> c_int {
    // SAFETY: the caller's text and block
    result((|| unsafe { files()?.append(path(name)?, bytes(data, size)) })())
}
#[no_mangle]
pub unsafe extern "C" fn h92_card_delete(name: *const c_char) -> c_int {
    // SAFETY: the caller's text
    result((|| unsafe { files()?.delete(path(name)?) })())
}
#[no_mangle]
pub unsafe extern "C" fn h92_card_rename(from: *const c_char, to: *const c_char) -> c_int {
    // SAFETY: the caller's texts
    result((|| unsafe { files()?.rename(path(from)?, path(to)?) })())
}
#[no_mangle]
pub unsafe extern "C" fn h92_card_create_folder(name: *const c_char) -> c_int {
    // SAFETY: the caller's text
    result((|| unsafe { files()?.create_folder(path(name)?) })())
}

/// `h92_card_entry` of the header.
#[repr(C)]
pub struct CardEntry {
    size: u64,
    is_folder: bool,
    is_hidden: bool,
    /// 255 characters of up to 3 bytes, and a 0
    name: [u8; 766],
}
impl CardEntry {
    fn new(e: &Entry) -> CardEntry {
        let mut name = [0; 766];
        let mut n = e.name.len().min(765);
        while !e.name.is_char_boundary(n) {
            n -= 1;
        }
        name[..n].copy_from_slice(&e.name.as_bytes()[..n]);
        CardEntry {
            size: e.size,
            is_folder: e.is_folder,
            is_hidden: e.is_hidden,
            name,
        }
    }
}
type Each = unsafe extern "C" fn(entry: *const CardEntry, data: *mut c_void) -> bool;
#[no_mangle]
pub unsafe extern "C" fn h92_card_list(folder: *const c_char, each: Each, data: *mut c_void) -> c_int {
    // SAFETY: the caller's text and function. The camera is not borrowed while `each` runs: it may use the card.
    result((|| unsafe {
        for e in files()?.list(path(folder)?)? {
            if !each(&CardEntry::new(&e), data) {
                break;
            }
        }
        Ok(())
    })())
}
#[no_mangle]
pub unsafe extern "C" fn h92_card_look(name: *const c_char, entry: *mut CardEntry) -> c_int {
    // SAFETY: the caller's text and variable
    result((|| unsafe {
        let e = files()?.entry(path(name)?)?;
        if !entry.is_null() {
            entry.write(CardEntry::new(&e));
        }
        Ok(())
    })())
}

/// An open file belongs to the program until it closes it.
#[no_mangle]
pub unsafe extern "C" fn h92_file_open(file: *mut *mut File, name: *const c_char, mode: c_int) -> c_int {
    let open = || {
        let mode = match mode {
            0 => Mode::Read,
            1 => Mode::Edit,
            2 => Mode::Replace,
            3 => Mode::Append,
            _ => return Err(Error::Denied),
        };
        // SAFETY: the caller's text
        files()?.open_with(unsafe { path(name) }?, mode)
    };
    let opened = open();
    let (f, r) = match opened {
        Ok(f) => (alloc::boxed::Box::into_raw(alloc::boxed::Box::new(f)), 0),
        Err(e) => (core::ptr::null_mut(), code(e)),
    };
    // SAFETY: the caller's variable
    unsafe { file.write(f) };
    r
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_read(file: *mut File, to: *mut c_void, size: usize) -> isize {
    if size == 0 {
        return 0;
    }
    // SAFETY: a file of h92_file_open, and the caller's block
    let (file, to) = unsafe { (&mut *file, core::slice::from_raw_parts_mut(to.cast::<u8>(), size)) };
    file.read(to).map_or_else(|e| code(e) as isize, |n| n as isize)
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_write(file: *mut File, from: *const c_void, size: usize) -> c_int {
    // SAFETY: a file of h92_file_open, and the caller's block
    result(unsafe { (*file).write(bytes(from, size)) })
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_seek(file: *mut File, to: u64) -> c_int {
    // SAFETY: a file of h92_file_open
    result(unsafe { &mut *file }.seek(to))
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_position(file: *const File) -> u64 {
    // SAFETY: a file of h92_file_open
    unsafe { &*file }.position()
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_size(file: *const File) -> u64 {
    // SAFETY: a file of h92_file_open
    unsafe { &*file }.size()
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_flush(file: *mut File) -> c_int {
    // SAFETY: a file of h92_file_open
    result(unsafe { &mut *file }.flush())
}
#[no_mangle]
pub unsafe extern "C" fn h92_file_close(file: *mut File) -> c_int {
    if file.is_null() {
        return 0;
    }
    // SAFETY: a file of h92_file_open, which the caller gives up
    result(unsafe { alloc::boxed::Box::from_raw(file) }.close())
}

#[no_mangle]
pub unsafe extern "C" fn h92_flash(size: *mut usize) -> *const u8 {
    let camera = camera();
    let flash = camera.flash.contents();
    if !size.is_null() {
        // SAFETY: the caller's variable
        unsafe { size.write(flash.len()) }
    }
    flash.as_ptr()
}
#[no_mangle]
pub unsafe extern "C" fn h92_unique_number(to: *mut [u8; 16]) -> bool {
    let n = camera().flash.unique_number();
    // SAFETY: the caller's 16 bytes
    n.map(|n| unsafe { to.write(n) }).is_ok()
}
