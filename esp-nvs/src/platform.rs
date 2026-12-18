//! Platform abstraction traits for NVS.
//!
//! [`crate::Nvs`] is generic over the flash it runs on, any
//! [`embedded_storage::nor_flash::NorFlash`], and over the [`Crc`] it checksums entries with.
//! [`SoftwareCrc`] works everywhere; with a chip feature enabled, [`RomCrc`] uses the CRC32
//! routine in the chip's ROM.

use core::marker::PhantomData;

use embedded_storage::nor_flash::{
    ErrorType,
    NorFlash,
    ReadNorFlash,
};

pub type FnCrc32 = fn(init: u32, data: &[u8]) -> u32;

/// A CRC32 implementation, selected by type: [`crate::Nvs`] never holds a value of it.
///
/// It has to compute the same CRC32 as the ESP-IDF ROM function `crc32_le`, which is what
/// [`software_crc32`] computes.
pub trait Crc {
    fn crc32(init: u32, data: &[u8]) -> u32;
}

/// CRC32 in software, see [`software_crc32`]. The default for [`crate::Nvs`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SoftwareCrc;

impl Crc for SoftwareCrc {
    fn crc32(init: u32, data: &[u8]) -> u32 {
        software_crc32(init, data)
    }
}

/// CRC32 through the chip's ROM routine, from `esp-rom-sys`. Chips whose ROM lacks the routine
/// get a table-driven implementation from `esp-rom-sys` instead.
#[cfg(any(
    feature = "esp32",
    feature = "esp32s2",
    feature = "esp32s3",
    feature = "esp32c2",
    feature = "esp32c3",
    feature = "esp32c6",
    feature = "esp32h2",
))]
#[derive(Debug, Clone, Copy, Default)]
pub struct RomCrc;

#[cfg(any(
    feature = "esp32",
    feature = "esp32s2",
    feature = "esp32s3",
    feature = "esp32c2",
    feature = "esp32c3",
    feature = "esp32c6",
    feature = "esp32h2",
))]
impl Crc for RomCrc {
    fn crc32(init: u32, data: &[u8]) -> u32 {
        esp_rom_sys::rom::crc::crc32_le(init, data)
    }
}

/// What the page level code works on: flash and CRC in one type.
pub(crate) trait Platform: Crc + NorFlash {}

impl<T: Crc + NorFlash> Platform for T {}

/// Pairs a flash with a [`Crc`] into a [`Platform`].
pub(crate) struct Hal<F, C> {
    pub(crate) flash: F,
    // `fn() -> C` keeps `Hal` `Send` and `Sync` whatever `C` is; no `C` is ever stored.
    _crc: PhantomData<fn() -> C>,
}

impl<F, C> Hal<F, C> {
    pub(crate) fn new(flash: F) -> Self {
        Self {
            flash,
            _crc: PhantomData,
        }
    }
}

impl<F, C: Crc> Crc for Hal<F, C> {
    fn crc32(init: u32, data: &[u8]) -> u32 {
        C::crc32(init, data)
    }
}

impl<F: ErrorType, C> ErrorType for Hal<F, C> {
    type Error = F::Error;
}

impl<F: ReadNorFlash, C> ReadNorFlash for Hal<F, C> {
    const READ_SIZE: usize = F::READ_SIZE;

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
        self.flash.read(offset, bytes)
    }

    fn capacity(&self) -> usize {
        self.flash.capacity()
    }
}

impl<F: NorFlash, C> NorFlash for Hal<F, C> {
    const WRITE_SIZE: usize = F::WRITE_SIZE;
    const ERASE_SIZE: usize = F::ERASE_SIZE;

    fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
        self.flash.erase(from, to)
    }

    fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
        self.flash.write(offset, bytes)
    }
}

/// Software CRC32 using the IEEE 802.3 polynomial (0xEDB88320).
///
/// This follows the zlib convention: the internal state is obtained by XOR-ing
/// `init` with `0xFFFFFFFF` before processing, and the returned value is the
/// internal state XOR-ed with `0xFFFFFFFF` after processing.
///
/// For a standard one-shot CRC32, pass `init = 0`.
///
/// For incremental/streaming use, pass the previous return value as `init`.
///
/// This function is compatible with `libz_sys::crc32` and the ESP-IDF ROM
/// `crc32_le` function, and can be used to implement the [`Crc`] trait on
/// host platforms without a C library dependency.
pub fn software_crc32(init: u32, data: &[u8]) -> u32 {
    let mut crc = init ^ 0xFFFFFFFF;

    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB88320;
            } else {
                crc >>= 1;
            }
        }
    }

    crc ^ 0xFFFFFFFF
}

pub(crate) trait AlignedOps: Platform {
    fn align_read(size: usize) -> usize {
        align_ceil(size, Self::READ_SIZE)
    }

    fn align_write_ceil(size: usize) -> usize {
        align_ceil(size, Self::WRITE_SIZE)
    }

    fn align_write_floor(size: usize) -> usize {
        align_floor(size, Self::WRITE_SIZE)
    }
}

#[inline(always)]
const fn align_ceil(size: usize, alignment: usize) -> usize {
    // The mask only works for an alignment that is a power of two, whatever `size` is.
    if alignment.is_power_of_two() {
        size.saturating_add(alignment - 1) & !(alignment - 1)
    } else {
        size.saturating_add(alignment - 1) / alignment * alignment
    }
}

#[inline(always)]
const fn align_floor(size: usize, alignment: usize) -> usize {
    if alignment.is_power_of_two() {
        size & !(alignment - 1)
    } else {
        size / alignment * alignment
    }
}

impl<T: Platform> AlignedOps for T {}

#[cfg(test)]
mod tests {
    use super::{
        align_ceil,
        align_floor,
    };

    /// The power of two shortcut was taken by looking at `size` instead of `alignment`, which
    /// masks with `alignment - 1` and is wrong for any other alignment: 8 aligned up to 3 came
    /// out as 8 and down to 3 as 8.
    #[test]
    fn aligns_to_an_alignment_that_is_not_a_power_of_two() {
        assert_eq!(align_ceil(8, 3), 9);
        assert_eq!(align_floor(8, 3), 6);
        assert_eq!(align_ceil(7, 3), 9);
        assert_eq!(align_floor(7, 3), 6);
    }

    #[test]
    fn aligns_to_a_power_of_two() {
        assert_eq!(align_ceil(5, 4), 8);
        assert_eq!(align_floor(5, 4), 4);
        assert_eq!(align_ceil(8, 4), 8);
        assert_eq!(align_floor(8, 4), 8);
    }
}
