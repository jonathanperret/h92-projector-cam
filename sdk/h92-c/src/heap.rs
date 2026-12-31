//! `malloc` and its family, on the heap of the Rust side.
use core::alloc::Layout;
use core::ffi::c_void;
use core::ptr::null_mut;

/// Stands right before each block.
#[repr(C)]
struct Header {
    size: u32,
    /// How far back the memory begins, a power of two; the upper half is [`MARK`] while the block is in use
    before: u32,
}
const MARK: u32 = 0x4892 << 16;
const HEADER: usize = size_of::<Header>();

fn layout(size: usize, before: usize) -> Option<Layout> {
    Layout::from_size_align(size.checked_add(before)?, before).ok()
}

fn allocate(size: usize, align: usize, zeroed: bool) -> *mut c_void {
    let before = align.max(HEADER);
    let Some(layout) = layout(size, before).filter(|_| before < 0x1_0000) else {
        return null_mut();
    };
    // SAFETY: the size is not 0. The header is before the block, in this memory
    unsafe {
        let base = if zeroed {
            alloc::alloc::alloc_zeroed(layout)
        } else {
            alloc::alloc::alloc(layout)
        };
        if base.is_null() {
            return null_mut();
        }
        let p = base.add(before);
        p.sub(HEADER).cast::<Header>().write(Header {
            size: size as u32,
            before: before as u32 | MARK,
        });
        p.cast()
    }
}

/// The header of a block that is in use.
unsafe fn header(p: *mut c_void) -> *mut Header {
    assert!((p as usize).is_multiple_of(HEADER), "free: {p:p} is not from malloc");
    // SAFETY: a block of `allocate`, as the caller promises
    let h = unsafe { p.cast::<u8>().sub(HEADER).cast::<Header>() };
    // SAFETY: as above
    let mark = unsafe { (*h).before } & 0xFFFF_0000;
    assert!(
        mark == MARK,
        "free: {p:p} is not from malloc, was freed before, or was written over"
    );
    h
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn malloc(size: usize) -> *mut c_void {
    allocate(size, HEADER, false)
}
#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn calloc(count: usize, size: usize) -> *mut c_void {
    count
        .checked_mul(size)
        .map_or(null_mut(), |s| allocate(s, HEADER, true))
}
#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn aligned_alloc(align: usize, size: usize) -> *mut c_void {
    if align.is_power_of_two() {
        allocate(size, align, false)
    } else {
        null_mut()
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn free(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    // SAFETY: a block of `allocate`, checked as far as can be
    unsafe {
        let h = header(p);
        let before = (*h).before & 0xFFFF;
        (*h).before = 0;
        let layout = layout((*h).size as usize, before as usize).expect("free: written over");
        alloc::alloc::dealloc(p.cast::<u8>().sub(before as usize), layout)
    }
}
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn realloc(p: *mut c_void, size: usize) -> *mut c_void {
    if p.is_null() {
        return malloc(size);
    }
    // SAFETY: as for `free`; both blocks have the bytes that are copied
    unsafe {
        let old = (*header(p)).size as usize;
        let new = malloc(size);
        if !new.is_null() {
            core::ptr::copy_nonoverlapping(p.cast::<u8>(), new.cast::<u8>(), old.min(size));
            free(p);
        }
        new
    }
}
#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn h92_heap_free() -> usize {
    h92::heap_free()
}
#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn h92_heap_take_homes() -> usize {
    h92::exec::take_homes_memory(&crate::board::camera().flash)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks() {
        // SAFETY: blocks of these functions, used within their sizes
        unsafe {
            let p = malloc(10).cast::<u8>();
            p.write_bytes(7, 10);
            let q = realloc(p.cast(), 5000).cast::<u8>();
            assert!((0..10).all(|i| *q.add(i) == 7));
            free(q.cast());
            let a = aligned_alloc(64, 100);
            assert_eq!(a as usize % 64, 0);
            free(a);
            let z = calloc(100, 3).cast::<u8>();
            assert!((0..300).all(|i| *z.add(i) == 0));
            free(z.cast());
            free(malloc(0));
            free(null_mut());
        }
    }
    #[test]
    fn too_much() {
        assert!(malloc(usize::MAX).is_null());
        assert!(calloc(usize::MAX, 2).is_null());
        assert!(aligned_alloc(3, 8).is_null());
    }
}
