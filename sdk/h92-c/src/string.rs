//! `string.h` and `strings.h`, but for the functions that the compiler's own library brings: `memcpy`, `memmove`,
//! `memset`, `memcmp`, `strlen`.
use core::cmp::Ordering;
use core::ffi::{c_char, c_int, c_void, CStr};

fn order(o: Ordering) -> c_int {
    o as c_int
}

/// Compares up to `n` letters, each changed by `like` first.
unsafe fn compare(a: *const c_char, b: *const c_char, n: usize, like: fn(u8) -> u8) -> c_int {
    for i in 0..n {
        // SAFETY: neither text has ended yet
        let (x, y) = unsafe { (like(*a.cast::<u8>().add(i)), like(*b.cast::<u8>().add(i))) };
        if x != y || x == 0 {
            return order(x.cmp(&y));
        }
    }
    0
}
fn small(b: u8) -> u8 {
    b.to_ascii_lowercase()
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strcmp(a: *const c_char, b: *const c_char) -> c_int {
    // SAFETY: the caller's texts
    unsafe { compare(a, b, usize::MAX, |b| b) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> c_int {
    // SAFETY: the caller's texts
    unsafe { compare(a, b, n, |b| b) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strcasecmp(a: *const c_char, b: *const c_char) -> c_int {
    // SAFETY: the caller's texts
    unsafe { compare(a, b, usize::MAX, small) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strncasecmp(a: *const c_char, b: *const c_char, n: usize) -> c_int {
    // SAFETY: the caller's texts
    unsafe { compare(a, b, n, small) }
}

/// Copies up to `n` letters; how many.
unsafe fn copy(to: *mut c_char, from: *const c_char, n: usize) -> usize {
    let mut i = 0;
    // SAFETY: up to the end of `from`; `to` has the space, as the callers promise
    unsafe {
        while i < n && *from.add(i) != 0 {
            *to.add(i) = *from.add(i);
            i += 1;
        }
    }
    i
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strcpy(to: *mut c_char, from: *const c_char) -> *mut c_char {
    // SAFETY: the caller's text and space
    unsafe { *to.add(copy(to, from, usize::MAX)) = 0 };
    to
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strncpy(to: *mut c_char, from: *const c_char, n: usize) -> *mut c_char {
    // SAFETY: the caller's text, and space for `n`
    unsafe {
        let len = copy(to, from, n);
        to.add(len).write_bytes(0, n - len);
    }
    to
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strcat(to: *mut c_char, from: *const c_char) -> *mut c_char {
    // SAFETY: the caller's texts and space
    unsafe { strcpy(to.add(CStr::from_ptr(to).count_bytes()), from) };
    to
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strncat(to: *mut c_char, from: *const c_char, n: usize) -> *mut c_char {
    // SAFETY: the caller's texts and space
    unsafe {
        let end = to.add(CStr::from_ptr(to).count_bytes());
        *end.add(copy(end, from, n)) = 0;
    }
    to
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strdup(s: *const c_char) -> *mut c_char {
    // SAFETY: the caller's text; the copy has its size
    unsafe {
        let to = crate::heap::malloc(CStr::from_ptr(s).count_bytes() + 1).cast::<c_char>();
        if to.is_null() {
            to
        } else {
            strcpy(to, s)
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn memchr(p: *const c_void, c: c_int, n: usize) -> *mut c_void {
    let p = p.cast::<u8>();
    for i in 0..n {
        // SAFETY: the caller's `n` bytes
        unsafe {
            if *p.add(i) == c as u8 {
                return p.add(i).cast_mut().cast();
            }
        }
    }
    core::ptr::null_mut()
}
/// The place of `c` in a text, its end included.
unsafe fn place(s: *const c_char, c: c_int, last: bool) -> *mut c_char {
    // SAFETY: the caller's text
    let bytes = unsafe { CStr::from_ptr(s) }.to_bytes_with_nul();
    let mut found = bytes.iter().enumerate().filter(|b| *b.1 == c as u8).map(|b| b.0);
    let at = if last { found.next_back() } else { found.next() };
    at.map_or(core::ptr::null_mut(), |i| s.wrapping_add(i).cast_mut())
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strchr(s: *const c_char, c: c_int) -> *mut c_char {
    // SAFETY: the caller's text
    unsafe { place(s, c, false) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strrchr(s: *const c_char, c: c_int) -> *mut c_char {
    // SAFETY: the caller's text
    unsafe { place(s, c, true) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strstr(s: *const c_char, what: *const c_char) -> *mut c_char {
    // SAFETY: the caller's texts
    let (text, what) = unsafe { (CStr::from_ptr(s).to_bytes(), CStr::from_ptr(what).to_bytes()) };
    (0..=text.len())
        .find(|i| text[*i..].starts_with(what))
        .map_or(core::ptr::null_mut(), |i| s.wrapping_add(i).cast_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparing() {
        // SAFETY: texts of this file
        unsafe {
            assert!(strcmp(c"ab".as_ptr(), c"abc".as_ptr()) < 0);
            assert_eq!(strcmp(c"ab".as_ptr(), c"ab".as_ptr()), 0);
            assert!(strcmp(c"\xff".as_ptr(), c"a".as_ptr()) > 0);
            assert_eq!(strncmp(c"abX".as_ptr(), c"abY".as_ptr(), 2), 0);
            assert_eq!(strcasecmp(c"DooM".as_ptr(), c"dOOm".as_ptr()), 0);
            assert!(strncasecmp(c"Ab".as_ptr(), c"aC".as_ptr(), 2) < 0);
        }
    }
    #[test]
    fn copying() {
        let mut b = [9 as c_char; 8];
        let to = b.as_mut_ptr();
        // SAFETY: at most 7 letters
        unsafe {
            strncpy(to, c"ab".as_ptr(), 4);
            assert_eq!(b, [97, 98, 0, 0, 9, 9, 9, 9]);
            strcat(to, c"cd".as_ptr());
            strncat(to, c"efgh".as_ptr(), 2);
            assert_eq!(CStr::from_ptr(to), c"abcdef");
        }
    }
    #[test]
    fn searching() {
        let s = c"abcabc".as_ptr();
        // SAFETY: texts of this file
        unsafe {
            assert_eq!(strchr(s, 98), s.add(1).cast_mut());
            assert_eq!(strrchr(s, 98), s.add(4).cast_mut());
            assert_eq!(strchr(s, 0), s.add(6).cast_mut());
            assert!(strchr(s, 100).is_null() && memchr(s.cast(), 99, 2).is_null());
            assert_eq!(strstr(s, c"cab".as_ptr()), s.add(2).cast_mut());
            assert_eq!(strstr(s, c"".as_ptr()), s.cast_mut());
            assert!(strstr(s, c"abd".as_ptr()).is_null());
        }
    }
}
