//! `stdlib.h`, but for the heap; `ctype.h` is all in its header.
use core::cell::Cell;
use core::ffi::{c_char, c_int, c_long, c_ulong, c_void};
use core::ptr::null_mut;
use critical_section::Mutex;

/// A number at the start of a text: whether it is negative, its value (`None` when it is too large), where it ends.
unsafe fn number(s: *const c_char, base: c_int) -> (bool, Option<c_ulong>, *const c_char) {
    let start = s;
    let mut p = s.cast::<u8>();
    // SAFETY: nothing after the end is read: each step follows a byte that is not 0
    unsafe {
        while matches!(*p, b' ' | b'\t'..=b'\r') {
            p = p.add(1);
        }
        let negative = *p == b'-';
        if negative || *p == b'+' {
            p = p.add(1);
        }
        let hex = *p == b'0' && *p.add(1) | 0x20 == b'x' && (*p.add(2)).is_ascii_hexdigit();
        let base = match base {
            0 | 16 if hex => {
                p = p.add(2);
                16
            }
            0 if *p == b'0' => 8,
            0 => 10,
            2..=36 => base as u32,
            _ => return (false, Some(0), start),
        };
        let first = p;
        let mut value = Some(0 as c_ulong);
        while let Some(d) = (*p as char).to_digit(base) {
            value = value.and_then(|v| v.checked_mul(base as c_ulong)?.checked_add(d as c_ulong));
            p = p.add(1);
        }
        (negative, value, if p == first { start } else { p.cast() })
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strtoul(s: *const c_char, end: *mut *mut c_char, base: c_int) -> c_ulong {
    // SAFETY: the caller's text
    let (negative, value, stop) = unsafe { number(s, base) };
    if !end.is_null() {
        // SAFETY: the caller's, not null
        unsafe { *end = stop.cast_mut() };
    }
    match value {
        Some(v) if negative => v.wrapping_neg(),
        Some(v) => v,
        None => c_ulong::MAX,
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strtol(s: *const c_char, end: *mut *mut c_char, base: c_int) -> c_long {
    // SAFETY: the caller's text
    let (negative, value, stop) = unsafe { number(s, base) };
    if !end.is_null() {
        // SAFETY: the caller's, not null
        unsafe { *end = stop.cast_mut() };
    }
    match (value.and_then(|v| c_long::try_from(v).ok()), negative) {
        (Some(v), true) => -v,
        (Some(v), false) => v,
        (None, true) => c_long::MIN,
        (None, false) => c_long::MAX,
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn atoi(s: *const c_char) -> c_int {
    // SAFETY: the caller's text
    unsafe { strtol(s, null_mut(), 10) as c_int }
}

type Compare = unsafe extern "C" fn(*const c_void, *const c_void) -> c_int;

/// Heapsort: no memory of its own, and never slow.
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn qsort(base: *mut c_void, count: usize, size: usize, compare: Compare) {
    let at = |i: usize| base.cast::<u8>().wrapping_add(i * size);
    let sink = |mut i: usize, count: usize| loop {
        let mut child = 2 * i + 1;
        if child >= count {
            return;
        }
        // SAFETY: elements below `count`; two different ones are swapped
        unsafe {
            if child + 1 < count && compare(at(child).cast(), at(child + 1).cast()) < 0 {
                child += 1;
            }
            if compare(at(i).cast(), at(child).cast()) >= 0 {
                return;
            }
            core::ptr::swap_nonoverlapping(at(i), at(child), size);
        }
        i = child;
    };
    for i in (0..count / 2).rev() {
        sink(i, count);
    }
    for last in (1..count).rev() {
        // SAFETY: as above
        unsafe { core::ptr::swap_nonoverlapping(at(0), at(last), size) };
        sink(0, last);
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn bsearch(
    key: *const c_void,
    base: *const c_void,
    count: usize,
    size: usize,
    compare: Compare,
) -> *mut c_void {
    let (mut from, mut to) = (0, count);
    while from < to {
        let middle = from + (to - from) / 2;
        let p = base.wrapping_byte_add(middle * size);
        // SAFETY: an element below `count`
        match unsafe { compare(key, p) } {
            0 => return p.cast_mut(),
            ..0 => to = middle,
            _ => from = middle + 1,
        }
    }
    null_mut()
}

static SEED: Mutex<Cell<u32>> = Mutex::new(Cell::new(1));
#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn srand(seed: u32) {
    critical_section::with(|cs| SEED.borrow(cs).set(seed))
}
/// The generator that the C standard shows.
#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn rand() -> c_int {
    critical_section::with(|cs| {
        let s = SEED.borrow(cs);
        s.set(s.get().wrapping_mul(1_103_515_245).wrapping_add(12_345));
        (s.get() >> 16 & 0x7FFF) as c_int
    })
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn abort() -> ! {
    panic!("abort()")
}
#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn exit(status: c_int) -> ! {
    if status != 0 {
        panic!("exit({status})")
    }
    h92::restart()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn long(s: &core::ffi::CStr, base: c_int) -> (c_long, usize) {
        let mut end = null_mut();
        // SAFETY: a text
        let v = unsafe { strtol(s.as_ptr(), &mut end, base) };
        (v, end as usize - s.as_ptr() as usize)
    }
    #[test]
    fn numbers() {
        assert_eq!(long(c"  -42x", 10), (-42, 5));
        assert_eq!(long(c"0x1F", 0), (31, 4));
        assert_eq!(long(c"0xg", 0), (0, 1));
        assert_eq!(long(c"017", 0), (15, 3));
        assert_eq!(long(c"zz", 36), (35 * 37, 2));
        assert_eq!(long(c" x", 10), (0, 0));
        assert_eq!(long(c"99999999999999999999", 10).0, c_long::MAX);
        assert_eq!(long(c"-99999999999999999999", 10).0, c_long::MIN);
    }
    extern "C" fn by_value(a: *const c_void, b: *const c_void) -> c_int {
        // SAFETY: elements of the array below
        unsafe { *a.cast::<i32>() }.cmp(&unsafe { *b.cast::<i32>() }) as c_int
    }
    #[test]
    fn sorting_and_searching() {
        for n in 0..50usize {
            let mut a: alloc::vec::Vec<i32> = (0..n).map(|i| (i * 7919 % 31) as i32).collect();
            let mut b = a.clone();
            b.sort();
            // SAFETY: the array's own size
            unsafe { qsort(a.as_mut_ptr().cast(), n, 4, by_value) };
            assert_eq!(a, b);
            for key in 0..32i32 {
                // SAFETY: as above
                let p = unsafe { bsearch((&raw const key).cast(), a.as_ptr().cast(), n, 4, by_value) };
                assert_eq!(!p.is_null(), a.contains(&key));
            }
        }
    }
}
