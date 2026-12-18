//! Compatibility with partitions written by esp-nvs 0.6.3.
//!
//! `tests/assets/v0.6.3.bin` is what esp-nvs 0.6.3 from crates.io wrote when it ran
//! [`write_sequence`] on an empty [`MemFlash`]. To regenerate it, put
//! `include!("<path to>/tests/compat/sequence.rs");` and a `main` that runs `write_sequence` on
//! `MemFlash::new(PAGES)` and writes out the bytes into a crate depending on
//! `esp-nvs = "=0.6.3"`.

use esp_nvs::mem_flash::MemFlash;
use esp_nvs::{
    FLASH_SECTOR_SIZE,
    Key,
    Nvs,
};

include!("compat/sequence.rs");

const FIXTURE: &str = "tests/assets/v0.6.3.bin";

fn fixture() -> Vec<u8> {
    std::fs::read(FIXTURE).unwrap()
}

/// What the partition holds after [`write_sequence`].
fn assert_holds_the_sequence(nvs: &mut Nvs<MemFlash>) {
    let key = Key::from_str;

    let app = key("app");
    assert_eq!(nvs.get::<u8>(&app, &key("u8")).unwrap(), u8::MAX);
    assert_eq!(nvs.get::<i8>(&app, &key("i8")).unwrap(), i8::MIN);
    assert_eq!(nvs.get::<u16>(&app, &key("u16")).unwrap(), 0xBEEF);
    assert_eq!(nvs.get::<i16>(&app, &key("i16")).unwrap(), -12345);
    assert_eq!(nvs.get::<u32>(&app, &key("u32")).unwrap(), 42);
    assert_eq!(nvs.get::<i32>(&app, &key("i32")).unwrap(), i32::MIN);
    assert_eq!(nvs.get::<u64>(&app, &key("u64")).unwrap(), u64::MAX);
    assert_eq!(nvs.get::<i64>(&app, &key("i64")).unwrap(), -1_234_567_890_123);
    assert!(nvs.get::<bool>(&app, &key("bool")).is_err());

    let config = key("config");
    assert_eq!(nvs.get::<String>(&config, &key("empty")).unwrap(), "");
    assert_eq!(nvs.get::<String>(&config, &key("name")).unwrap(), "esp-nvs, renamed");
    assert_eq!(nvs.get::<String>(&config, &key("long")).unwrap(), long_string());
    assert_eq!(nvs.get::<String>(&config, &key("maxlenkey123456")).unwrap(), "fifteen");

    let data = key("data");
    assert_eq!(nvs.get::<Vec<u8>>(&data, &key("small")).unwrap(), pattern(10, 1));
    assert_eq!(nvs.get::<Vec<u8>>(&data, &key("large")).unwrap(), pattern(5000, 4));
    assert!(nvs.get::<Vec<u8>>(&data, &key("gone")).is_err());

    let churn = key("churn");
    assert_eq!(nvs.get::<u32>(&churn, &key("counter")).unwrap(), CHURN - 1);
    let last = (CHURN - 1) / 100 * 100;
    assert_eq!(nvs.get::<Vec<u8>>(&churn, &key("last")).unwrap(), pattern(64, last as u8));
}

/// A partition 0.6.3 wrote reads back completely.
#[test]
fn reads_what_0_6_3_wrote() {
    let mut nvs = Nvs::new(0, PAGES * FLASH_SECTOR_SIZE, MemFlash::from_bytes(fixture())).unwrap();
    assert_holds_the_sequence(&mut nvs);
}

/// Opening a partition 0.6.3 wrote does not change it: loading only rewrites what it has to repair,
/// and a partition written by an earlier version needs no repair.
#[test]
fn opening_what_0_6_3_wrote_leaves_it_unchanged() {
    let nvs = Nvs::new(0, PAGES * FLASH_SECTOR_SIZE, MemFlash::from_bytes(fixture())).unwrap();
    assert!(nvs.into_inner().into_inner() == fixture(), "loading changed the partition");
}

/// The same writes produce the same bytes as 0.6.3, so 0.6.3 reads whatever this version writes.
///
/// This is stricter than compatibility: a change to how pages are filled or compacted can change
/// the bytes and still be read by both. When that is intended, regenerate the fixture as described
/// at the top of this file, and say in the changelog that partitions written now differ.
#[test]
fn writes_the_same_bytes_as_0_6_3() {
    let mut nvs = Nvs::new(0, PAGES * FLASH_SECTOR_SIZE, MemFlash::new(PAGES)).unwrap();
    write_sequence(&mut nvs);
    assert_holds_the_sequence(&mut nvs);

    let written = nvs.into_inner().into_inner();
    let expected = fixture();
    assert_eq!(written.len(), expected.len());
    if let Some(offset) = written.iter().zip(&expected).position(|(a, b)| a != b) {
        let page = offset / FLASH_SECTOR_SIZE;
        panic!(
            "the partition differs from what 0.6.3 wrote, first at byte {offset:#x} (page {page}, \
             offset {:#x} in it): {:#04x} instead of {:#04x}",
            offset % FLASH_SECTOR_SIZE,
            written[offset],
            expected[offset],
        );
    }
}
