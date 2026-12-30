//! `printf` and its family. `include/stdio.h` says which formats there are.
use core::ffi::{c_char, c_int, c_long, c_longlong, c_uint, c_ulong, c_ulonglong, VaList};
use core::fmt::{self, Write};

/// Counts what is written, and hands it on.
struct Counter<F: FnMut(&[u8])> {
    put: F,
    written: usize,
}
impl<F: FnMut(&[u8])> Counter<F> {
    fn bytes(&mut self, b: &[u8]) {
        (self.put)(b);
        self.written += b.len();
    }
    fn repeat(&mut self, b: u8, times: usize) {
        for _ in 0..times {
            self.bytes(&[b]);
        }
    }
}
impl<F: FnMut(&[u8])> Write for Counter<F> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes(s.as_bytes());
        Ok(())
    }
}

/// What stands between `%` and the letter.
#[derive(Clone, Copy, Default)]
struct Spec {
    left: bool,
    zeros: bool,
    /// Before a number that is not negative
    sign: Option<u8>,
    alternate: bool,
    width: usize,
    precision: Option<usize>,
}

/// The digits of a number: the longest is a 64-bit one in octal, or a float.
struct Digits {
    bytes: [u8; 64],
    len: usize,
}
impl Write for Digits {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let to = self.bytes.get_mut(self.len..self.len + s.len()).ok_or(fmt::Error)?;
        to.copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}
fn digits(args: fmt::Arguments) -> Digits {
    let mut d = Digits { bytes: [0; 64], len: 0 };
    if d.write_fmt(args).is_err() {
        d.bytes[..3].copy_from_slice(b"***");
        d.len = 3;
    }
    d
}

impl<F: FnMut(&[u8])> Counter<F> {
    /// `prefix`, then as many zeros as are asked for, then `body`; in a field.
    fn field(&mut self, spec: Spec, prefix: &[u8], zeros: usize, body: &[u8]) {
        let blank = spec.width.saturating_sub(prefix.len() + zeros + body.len());
        let (before, inner, after) = match (spec.left, spec.zeros) {
            (true, _) => (0, 0, blank),
            (false, true) => (0, blank, 0),
            (false, false) => (blank, 0, 0),
        };
        self.repeat(b' ', before);
        self.bytes(prefix);
        self.repeat(b'0', inner + zeros);
        self.bytes(body);
        self.repeat(b' ', after);
    }
    fn integer(&mut self, mut spec: Spec, prefix: &[u8], digits: Digits) {
        let mut body = &digits.bytes[..digits.len];
        if let Some(p) = spec.precision {
            spec.zeros = false;
            if p == 0 && body == b"0" {
                body = b"";
            }
        }
        let zeros = spec.precision.unwrap_or(0).saturating_sub(body.len());
        self.field(spec, prefix, zeros, body);
    }
}

fn sign(spec: Spec, negative: bool) -> ([u8; 1], usize) {
    let s = if negative { Some(b'-') } else { spec.sign };
    ([s.unwrap_or(0)], s.is_some() as usize)
}

/// Reads one byte of the format and goes on.
unsafe fn next(p: &mut *const c_char) -> u8 {
    // SAFETY: not past the end: callers stop at the 0
    unsafe {
        let b = p.cast::<u8>().read();
        *p = p.add(1);
        b
    }
}

/// Formats to `put`; the number of bytes, or -1 for a format that is not known.
unsafe fn format(put: impl FnMut(&[u8]), mut p: *const c_char, mut args: VaList) -> c_int {
    let mut out = Counter { put, written: 0 };
    loop {
        // SAFETY: the format ends with a 0, and has arguments of the types it names, as the caller promises. That holds
        // for all of this loop
        unsafe {
            let from = p.cast::<u8>();
            let mut plain = 0;
            while !matches!(*from.add(plain), 0 | b'%') {
                plain += 1;
            }
            out.bytes(core::slice::from_raw_parts(from, plain));
            p = p.add(plain);
            if next(&mut p) == 0 {
                return out.written as c_int;
            }
            let mut spec = Spec::default();
            let mut c = next(&mut p);
            loop {
                match c {
                    b'-' => spec.left = true,
                    b'0' => spec.zeros = true,
                    b'+' => spec.sign = Some(b'+'),
                    b' ' => spec.sign = spec.sign.or(Some(b' ')),
                    b'#' => spec.alternate = true,
                    _ => break,
                }
                c = next(&mut p);
            }
            let mut number = |p: &mut *const c_char, c: &mut u8| -> c_int {
                if *c == b'*' {
                    *c = next(p);
                    return args.next_arg::<c_int>();
                }
                let mut n: c_int = 0;
                while c.is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add((*c - b'0').into());
                    *c = next(p);
                }
                n
            };
            let width = number(&mut p, &mut c);
            spec.left |= width < 0;
            spec.width = width.unsigned_abs() as usize;
            if c == b'.' {
                c = next(&mut p);
                // Negative: as if it were not there
                spec.precision = usize::try_from(number(&mut p, &mut c)).ok();
            }
            // -2 for hh, up to 2 for ll
            let mut length = 0;
            loop {
                match c {
                    b'h' => length -= 1,
                    b'l' => length += 1,
                    b'z' | b't' => length = 3,
                    b'j' => length = 2,
                    _ => break,
                }
                c = next(&mut p);
            }
            match c {
                b'd' | b'i' => {
                    let v: i64 = match length {
                        1 => args.next_arg::<c_long>() as i64,
                        2 => args.next_arg::<c_longlong>(),
                        3 => args.next_arg::<isize>() as i64,
                        -1 => (args.next_arg::<c_int>() as i16).into(),
                        -2 => (args.next_arg::<c_int>() as i8).into(),
                        _ => args.next_arg::<c_int>().into(),
                    };
                    let (s, n) = sign(spec, v < 0);
                    let d = match u32::try_from(v.unsigned_abs()) {
                        // The division of 64-bit numbers is slow here
                        Ok(small) => digits(format_args!("{small}")),
                        Err(_) => digits(format_args!("{}", v.unsigned_abs())),
                    };
                    out.integer(spec, &s[..n], d);
                }
                b'u' | b'x' | b'X' | b'o' => {
                    let v: u64 = match length {
                        1 => args.next_arg::<c_ulong>() as u64,
                        2 => args.next_arg::<c_ulonglong>(),
                        3 => args.next_arg::<usize>() as u64,
                        -1 => (args.next_arg::<c_uint>() as u16).into(),
                        -2 => (args.next_arg::<c_uint>() as u8).into(),
                        _ => args.next_arg::<c_uint>().into(),
                    };
                    let (prefix, d) = match (c, u32::try_from(v)) {
                        (b'x', _) => ("0x", digits(format_args!("{v:x}"))),
                        (b'X', _) => ("0X", digits(format_args!("{v:X}"))),
                        (b'o', _) => ("0", digits(format_args!("{v:o}"))),
                        (_, Ok(small)) => ("", digits(format_args!("{small}"))),
                        (_, Err(_)) => ("", digits(format_args!("{v}"))),
                    };
                    let prefix = if spec.alternate && v != 0 { prefix } else { "" };
                    out.integer(spec, prefix.as_bytes(), d);
                }
                b'p' => {
                    let v = args.next_arg::<*const u8>() as usize;
                    let d = digits(format_args!("{v:x}"));
                    out.field(spec, b"0x", 0, &d.bytes[..d.len]);
                }
                b'f' | b'F' => {
                    let v = args.next_arg::<f64>();
                    let places = spec.precision.unwrap_or(6).min(30);
                    let (s, n) = sign(spec, v.is_sign_negative());
                    let d = digits(format_args!("{:.places$}", v.abs()));
                    spec.zeros &= v.is_finite();
                    out.field(spec, &s[..n], 0, &d.bytes[..d.len]);
                }
                b'c' => {
                    let b = args.next_arg::<c_int>() as u8;
                    spec.zeros = false;
                    out.field(spec, b"", 0, &[b]);
                }
                b's' => {
                    let mut s = args.next_arg::<*const c_char>().cast::<u8>();
                    if s.is_null() {
                        s = c"(null)".as_ptr().cast();
                    }
                    let most = spec.precision.unwrap_or(usize::MAX);
                    let mut len = 0;
                    while len < most && *s.add(len) != 0 {
                        len += 1;
                    }
                    spec.zeros = false;
                    out.field(spec, b"", 0, core::slice::from_raw_parts(s, len));
                }
                b'%' => out.bytes(b"%"),
                _ => return -1,
            }
        }
    }
}

/// Into a memory of `size` bytes, 0 at the end included.
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn vsnprintf(to: *mut c_char, size: usize, f: *const c_char, args: VaList) -> c_int {
    let mut at = 0;
    let put = |b: &[u8]| {
        let n = b.len().min(size.saturating_sub(1).saturating_sub(at));
        // SAFETY: `at + n` is below `size`
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), to.cast::<u8>().wrapping_add(at), n) };
        at += n;
    };
    // SAFETY: the caller's format and arguments
    let n = unsafe { format(put, f, args) };
    if size > 0 {
        // SAFETY: `at` is below `size`
        unsafe { *to.add(at) = 0 };
    }
    n
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn snprintf(to: *mut c_char, size: usize, f: *const c_char, args: ...) -> c_int {
    // SAFETY: the caller's promises
    unsafe { vsnprintf(to, size, f, args) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn vsprintf(to: *mut c_char, f: *const c_char, args: VaList) -> c_int {
    // SAFETY: the caller's promises
    unsafe { vsnprintf(to, c_int::MAX as usize, f, args) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sprintf(to: *mut c_char, f: *const c_char, args: ...) -> c_int {
    // SAFETY: the caller's promises
    unsafe { vsprintf(to, f, args) }
}

/// To the serial port, in pieces: interrupts wait during each.
fn serial(bytes: &[u8]) {
    for piece in bytes.utf8_chunks() {
        h92::print!("{}", piece.valid());
        if !piece.invalid().is_empty() {
            h92::print!("?");
        }
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn vprintf(f: *const c_char, args: VaList) -> c_int {
    // SAFETY: the caller's promises
    unsafe { format(serial, f, args) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn printf(f: *const c_char, args: ...) -> c_int {
    // SAFETY: the caller's promises
    unsafe { vprintf(f, args) }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn puts(s: *const c_char) -> c_int {
    // SAFETY: the caller's text
    h92::println!("{}", unsafe { crate::text(s) });
    0
}
#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn putchar(c: c_int) -> c_int {
    serial(&[c as u8]);
    (c as u8).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    macro_rules! check {
        ($expected:literal, $format:literal $(, $arg:expr)*) => {{
            let mut b = [1 as c_char; 100];
            // SAFETY: the arguments fit the format
            let n = unsafe { snprintf(b.as_mut_ptr(), b.len(), $format.as_ptr() $(, $arg)*) };
            // SAFETY: written just now
            let s = unsafe { core::ffi::CStr::from_ptr(b.as_ptr()) }.to_str().unwrap();
            assert_eq!((s, n), ($expected, $expected.len() as c_int));
        }};
    }
    #[test]
    fn numbers() {
        check!("-5|   42|42   |00042", c"%d|%5d|%-5d|%05d", -5i32, 42i32, 42i32, 42i32);
        check!("+7 007 [  -07]", c"%+d %.3d [%5.2d]", 7i32, 7i32, -7i32);
        check!("ff 0xFF 0X00AB 17", c"%x 0x%X %#06X %o", 255u32, 255u32, 0xABu32, 15u32);
        check!("-9223372036854775808", c"%lld", i64::MIN);
        check!("18446744073709551615 9", c"%llu %zu", u64::MAX, 9usize);
        check!("-0001 1", c"%05d %hhu", -1i32, 257u32);
        check!("0x1f", c"%p", 0x1f as *const u8);
    }
    #[test]
    fn floats() {
        check!("3.14 -0.500000 0002.5", c"%.2f %f %06.1f", 3.14159f64, -0.5f64, 2.5f64);
    }
    #[test]
    fn texts() {
        check!(
            "a|  bc|bc  |b|100%",
            c"%c|%4s|%-4s|%.1s|%d%%",
            97i32,
            c"bc".as_ptr(),
            c"bc".as_ptr(),
            c"bc".as_ptr(),
            100i32
        );
        check!("(null)  7", c"%s%*d", core::ptr::null::<c_char>(), 3i32, 7i32);
    }
    #[test]
    fn cut_short() {
        let mut b = [1 as c_char; 4];
        // SAFETY: as in the format
        let n = unsafe { snprintf(b.as_mut_ptr(), 4, c"%d".as_ptr(), 123456i32) };
        assert_eq!((n, b.map(|c| c as u8)), (6, *b"123\0"));
        // SAFETY: a size of 0 writes nothing
        assert_eq!(unsafe { snprintf(core::ptr::null_mut(), 0, c"abc".as_ptr()) }, 3);
    }
}
