//! An app of ours: the ELF file that cargo makes, 32 bits, little endian, ARM, linked at the address where it runs.
//! ../../tools/run_app.py has the same rules.
use crate::bus::SDRAM_SIZE;

/// Where the bytes sent must end: the loader for the camera puts them in a gap of the stock firmware's memory first.
pub const MAX_END: usize = 0x50_0000;

#[derive(Debug)]
pub struct App<'a> {
    pub entry: u32,
    /// Address and contents of each part that the file holds. What the file does not hold, .bss, the app clears.
    pub segments: Vec<(u32, &'a [u8])>,
}

impl<'a> App<'a> {
    pub fn new(file: &'a [u8]) -> Result<Self, String> {
        Self::parse(file).map_err(|e| format!("not an app: {e}"))
    }
    fn parse(file: &'a [u8]) -> Result<Self, String> {
        let half = |at: usize| -> Result<usize, String> {
            let b = file.get(at..at + 2).ok_or("the file is cut short")?;
            Ok(b[0] as usize | (b[1] as usize) << 8)
        };
        let word = |at: usize| Ok::<_, String>(half(at)? | half(at + 2)? << 16);
        if !file.starts_with(b"\x7fELF") {
            return Err("this is no ELF file".into());
        }
        if file.get(4..6) != Some(&[1, 1]) || half(16)? != 2 || half(18)? != 40 {
            return Err("not a 32-bit little-endian ARM executable".into());
        }
        let (entry, table, size, count) = (word(24)?, word(28)?, half(42)?, half(44)?);
        if size != 32 {
            return Err(format!("program headers of {size} bytes, not 32"));
        }
        let mut segments: Vec<(u32, &[u8])> = vec![];
        for i in 0..count {
            let h = table + i * size;
            if word(h)? != 1 {
                continue; // not PT_LOAD
            }
            let (from, at, load_at) = (word(h + 4)?, word(h + 8)?, word(h + 12)?);
            let (len, in_memory) = (word(h + 16)?, word(h + 20)?);
            if at != load_at {
                return Err(format!(
                    "a segment runs at {at:#x} but loads at {load_at:#x}"
                ));
            }
            if in_memory < len || at + in_memory > SDRAM_SIZE || (len > 0 && at + len > MAX_END) {
                return Err(format!(
                    "a segment at {at:#x}, {len:#x} bytes and {in_memory:#x} in memory, does not fit: \
                     the bytes must end by {MAX_END:#x}, the memory is {SDRAM_SIZE:#x}"
                ));
            }
            if len > 0 {
                let data = file.get(from..from + len).ok_or("the file is cut short")?;
                segments.push((at as u32, data));
            }
        }
        segments.sort_by_key(|s| s.0);
        if segments
            .windows(2)
            .any(|s| s[0].0 as usize + s[0].1.len() > s[1].0 as usize)
        {
            return Err("two segments overlap".into());
        }
        let inside =
            |(at, d): &(u32, &[u8])| (*at as usize..*at as usize + d.len()).contains(&entry);
        if entry % 4 != 0 || !segments.iter().any(inside) {
            return Err(format!(
                "the entry point {entry:#x} is not ARM code in the file"
            ));
        }
        Ok(App {
            entry: entry as u32,
            segments,
        })
    }
}

/// Makes such a file, for tests: segments as (address, contents, size in memory).
pub fn make(entry: u32, segments: &[(u32, &[u8], u32)]) -> Vec<u8> {
    let mut out = b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
    let words = |out: &mut Vec<u8>, w: &[u32]| out.extend(w.iter().flat_map(|w| w.to_le_bytes()));
    words(&mut out, &[2 | 40 << 16, 1, entry, 52, 0, 0x0500_0000]);
    words(&mut out, &[52 | 32 << 16, segments.len() as u32, 0]);
    let mut from = 52 + 32 * segments.len() as u32;
    for (at, d, in_memory) in segments {
        let len = d.len() as u32;
        words(&mut out, &[1, from, *at, *at, len, *in_memory, 7, 4]);
        from += len;
    }
    for (_, d, _) in segments {
        out.extend(*d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_of_a_file() {
        let good = make(0, &[(0x100, b"data", 0x100), (0, b"codecode", 8)]);
        let app = App::new(&good).unwrap();
        assert_eq!(app.entry, 0);
        assert_eq!(app.segments, [(0, &b"codecode"[..]), (0x100, b"data")]);
        assert!(App::new(&good[..good.len() - 1]).is_err());
    }
    #[test]
    fn refused() {
        let error = |f: &[u8]| App::new(f).unwrap_err();
        assert!(error(b"flat").contains("no ELF"));
        assert!(error(b"").contains("no ELF"));
        let mut other = make(0, &[(0, b"code", 4)]);
        other[18] = 3; // x86
        assert!(error(&other).contains("ARM"));
        assert!(error(&make(0, &[(0, b"codecode", 8), (4, b"code", 4)])).contains("overlap"));
        assert!(error(&make(8, &[(0, b"code", 16)])).contains("entry"));
        assert!(error(&make(1, &[(0, b"code", 4)])).contains("entry"));
        let end = MAX_END as u32;
        assert!(error(&make(0, &[(0, b"code", 4), (end, b"code", 4)])).contains("fit"));
        assert!(error(&make(0, &[(0, b"code", 0x80_0001)])).contains("fit"));
        assert!(App::new(&make(0, &[(0, b"code", 0x80_0000)])).is_ok());
    }
}
