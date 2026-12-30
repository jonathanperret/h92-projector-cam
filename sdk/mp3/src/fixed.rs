//! Fixed-point numbers (pv_mp3dec_fxd_op_c_equivalent.h). Sums that overflow wrap around, as in the original.

pub type Q = core::num::Wrapping<i32>;
pub const ZERO: Q = core::num::Wrapping(0);

pub fn q(v: i32) -> Q {
    core::num::Wrapping(v)
}

macro_rules! products {
    ($($name:ident $shift:literal)*) => {$(
        #[doc = concat!("a x b >> ", $shift)]
        #[inline(always)]
        pub fn $name(a: Q, b: i32) -> Q {
            q(((a.0 as i64 * b as i64) >> $shift) as i32)
        }
    )*};
}
products! { mul27 27 mul28 28 mul29 29 mul30 30 mul32 32 }

/// a x b >> 31, without the last bit
#[inline(always)]
pub fn mul31(a: Q, b: i32) -> Q {
    mul32(a << 1, b)
}

/// A constant with `2^bits` for 1, in the original's single precision
pub const fn fix(v: f32, bits: u32) -> i32 {
    (v * (1u32 << bits) as f32) as i32
}
/// The same, rounded
pub const fn round(v: f32, bits: u32) -> i32 {
    let v = v * (1u32 << bits) as f32;
    (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i32
}
/// A constant with 0x7FFFFFFF for 1, in double precision
pub const fn unit(v: f64) -> i32 {
    (v * 0x7FFF_FFFF as f64) as i32
}
