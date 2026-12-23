//! Reading one mapped page as bytes, for the games whose layouts are offsets.
//!
//! Assetto Corsa's pages are `#[repr(C)]` structs; a game whose page is packed,
//! or carries fields this program has no use for, is read by offset instead.
//! These are the reads, and the one connection they share.
//!
//! **Every read answers zero past the end of the slice** rather than
//! panicking: a page can be shorter than the newest layout — Automobilista 2
//! grows its own with each version — and a panic here takes the driver's
//! session down with it.

use crate::memory::{Recheck, SharedMemory};

#[cfg(target_os = "windows")]
const SHM_MEM_DIR: &str = "Local\\";
#[cfg(not(target_os = "windows"))]
const SHM_MEM_DIR: &str = "/dev/shm/";

pub const KELVIN: f64 = 273.15;
pub const G: f32 = 9.806_65;

fn array<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes
        .get(at..at + N)
        .and_then(|slice| slice.try_into().ok())
        .unwrap_or([0; N])
}

pub fn u8_at(bytes: &[u8], at: usize) -> u8 {
    bytes.get(at).copied().unwrap_or_default()
}

pub fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(array(bytes, at))
}

pub fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(array(bytes, at))
}

/// Zero for anything that is not a number: one NaN in a lap's accumulators
/// makes every average after it a NaN.
pub fn f32_at(bytes: &[u8], at: usize) -> f32 {
    let value = f32::from_le_bytes(array(bytes, at));
    if value.is_finite() { value } else { 0.0 }
}

/// As [`f32_at`].
pub fn f64_at(bytes: &[u8], at: usize) -> f64 {
    let value = f64::from_le_bytes(array(bytes, at));
    if value.is_finite() { value } else { 0.0 }
}

pub fn f32s_at<const N: usize>(bytes: &[u8], at: usize) -> [f32; N] {
    std::array::from_fn(|i| f32_at(bytes, at + i * 4))
}

/// A fixed-size C string, up to its first zero.
pub fn text_at(bytes: &[u8], at: usize, len: usize) -> String {
    let field = bytes.get(at..at + len).unwrap_or_default();
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).trim().to_string()
}

/// Seconds into milliseconds, with a negative "none yet" as zero.
pub fn ms_of(seconds: f64) -> i32 {
    if seconds > 0.0 {
        (seconds * 1000.0).round() as i32
    } else {
        0
    }
}

/// One mapping, and whether it is still the one being written.
pub struct Page<const N: usize> {
    mapping: SharedMemory<[u8; N]>,
    recheck: Recheck,
}

impl<const N: usize> Page<N> {
    pub fn connect(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            mapping: SharedMemory::connect(&format!("{SHM_MEM_DIR}{name}"))?,
            recheck: Recheck::default(),
        })
    }

    /// The page in place, or `None` once the bridge has made it afresh and
    /// this mapping is of the old one — see [`SharedMemory::replaced`].
    pub fn live(&mut self) -> Option<&[u8]> {
        if self.recheck.due() && self.mapping.replaced() {
            return None;
        }
        Some(self.mapping.bytes())
    }
}

/// Whether a mapping of this name is there to be read.
pub fn is_published(name: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let _ = name;
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::path::Path::new(SHM_MEM_DIR).join(name).exists()
    }
}

/// How many times a copy caught mid-write is taken again.
const TEAR_RETRIES: usize = 4;

/// Copy a page while `stamp` holds still.
///
/// `stamp` is the page's own write counter, or `None` where it says a write is
/// under way. The last copy is used when it never settles: a slightly torn
/// frame beats no frame from a game writing faster than this reads.
pub fn settled(page: &[u8], stamp: impl Fn(&[u8]) -> Option<u32>) -> Vec<u8> {
    let mut copy = page.to_vec();
    for _ in 0..TEAR_RETRIES {
        let before = stamp(page);
        copy.copy_from_slice(page);
        if before.is_some() && before == stamp(page) {
            break;
        }
        std::hint::spin_loop();
    }
    copy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_the_end_is_zero_and_not_a_panic() {
        let bytes = [1u8, 2];
        assert_eq!(i32_at(&bytes, 0), 0);
        assert_eq!(f64_at(&bytes, 900), 0.0);
        assert_eq!(text_at(&bytes, 1, 64), "");
        assert_eq!(f32_at(&f32::NAN.to_le_bytes(), 0), 0.0);
    }

    #[test]
    fn a_page_that_never_settles_is_still_handed_over() {
        assert_eq!(settled(&[7, 8], |_| None), [7, 8]);
    }
}
