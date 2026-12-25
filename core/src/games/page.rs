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
pub(super) const SHM_MEM_DIR: &str = "/dev/shm/";

pub const KELVIN: f64 = 273.15;
pub const G: f32 = 9.806_65;
pub const PSI_PER_KPA: f64 = 0.145_038;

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

    /// What a counter that reads `counts` one after another costs, in looks at
    /// it, with the last one for ever after: two a copy, or one where the first
    /// already says a write is under way.
    fn looks_at(counts: &[Option<u32>]) -> usize {
        let looks = std::cell::Cell::new(0);
        settled(&[7, 8], |_| {
            let n = looks.replace(looks.get() + 1);
            counts[n.min(counts.len() - 1)]
        });
        looks.get()
    }

    #[test]
    fn a_copy_is_taken_again_until_the_counter_holds_still() {
        assert_eq!(looks_at(&[Some(4)]), 2, "still at once, and copied once");
        assert_eq!(looks_at(&[Some(4), Some(5), Some(5)]), 4, "moved once");
        // "Being written" before and after is not a page that held still.
        assert_eq!(looks_at(&[None, None, Some(6)]), 4);
        assert_eq!(looks_at(&[None]), TEAR_RETRIES, "and not for ever");
    }

    #[test]
    fn numbers_are_little_endian_and_where_they_were_asked_for() {
        let bytes = [9u8, 0xfe, 0xff, 0xff, 0xff, 0, 0, 0xc0, 0x3f, 0, 0, 0, 0xc0];
        assert_eq!(u8_at(&bytes, 1), 0xfe);
        assert_eq!(i32_at(&bytes, 1), -2);
        assert_eq!(u32_at(&bytes, 1), u32::MAX - 1);
        assert_eq!(f32s_at(&bytes, 5), [1.5, -2.0]);
        let mut double = [0u8; 9];
        double[1..].copy_from_slice(&(-0.125f64).to_le_bytes());
        assert_eq!(f64_at(&double, 1), -0.125);
        assert_eq!(f64_at(&f64::INFINITY.to_le_bytes(), 0), 0.0);
    }

    #[test]
    fn a_name_ends_at_its_zero_or_at_its_field() {
        let field = b"..Spa \0old";
        assert_eq!(text_at(field, 2, 8), "Spa", "what was there before is not");
        assert_eq!(text_at(field, 2, 2), "Sp", "a name that fills its field");
    }

    #[test]
    fn seconds_are_rounded_milliseconds_and_none_yet_is_zero() {
        assert_eq!([61.5, 0.0004, 0.0006, -1.0].map(ms_of), [61_500, 0, 1, 0]);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_page_is_read_in_place_until_it_is_made_afresh() {
        use crate::games::drafts::testing::TempPage;

        let made = TempPage::new("page", &[1, 2, 3, 4]);
        assert!(is_published(made.name()));
        let mut page = Page::<3>::connect(made.name()).expect("the page maps");
        assert_eq!(page.live(), Some(&[1u8, 2, 3][..]), "no more than its size");
        made.write(1, &[7]);
        assert_eq!(page.live(), Some(&[1u8, 7, 3][..]), "not a copy");

        // Asked at once and then once a second, so a connection that has not
        // asked yet is the one to find it out without waiting.
        let mut page = Page::<3>::connect(made.name()).expect("the page maps");
        let name = made.name().to_string();
        drop(made);
        assert!(!is_published(&name));
        assert_eq!(page.live(), None, "nobody writes to the old one");
        assert!(Page::<3>::connect(&name).is_err());
    }
}
