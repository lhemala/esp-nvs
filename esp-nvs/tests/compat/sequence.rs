// The write sequence behind `tests/assets/v0.6.3.bin`.
//
// It is `include!`d both by `tests/compat.rs` and by the program that wrote the fixture with
// esp-nvs 0.6.3 from crates.io, so it may only use API that both versions share, and changing it
// means regenerating the fixture. It uses no `use` declarations so that it can be included
// anywhere.

/// Pages of the partition the sequence writes to.
pub const PAGES: usize = 8;

/// Iterations of the counter churn at the end, enough to fill every page several times over and
/// make the driver compact pages.
pub const CHURN: u32 = 2000;

/// Deterministic bytes, so that blobs are not runs of one value.
pub fn pattern(len: usize, seed: u8) -> std::vec::Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

/// A string that spans several entries.
pub fn long_string() -> std::string::String {
    (0..1500).map(|i| (b'a' + (i % 26) as u8) as char).collect()
}

pub fn write_sequence(nvs: &mut esp_nvs::Nvs<esp_nvs::mem_flash::MemFlash>) {
    let key = esp_nvs::Key::from_str;

    let app = key("app");
    nvs.set(&app, &key("u8"), u8::MAX).unwrap();
    nvs.set(&app, &key("i8"), i8::MIN).unwrap();
    nvs.set(&app, &key("u16"), 0xBEEFu16).unwrap();
    nvs.set(&app, &key("i16"), -12345i16).unwrap();
    nvs.set(&app, &key("u32"), 0xDEAD_BEEFu32).unwrap();
    nvs.set(&app, &key("i32"), i32::MIN).unwrap();
    nvs.set(&app, &key("u64"), u64::MAX).unwrap();
    nvs.set(&app, &key("i64"), -1_234_567_890_123i64).unwrap();
    nvs.set(&app, &key("bool"), true).unwrap();

    let config = key("config");
    nvs.set(&config, &key("empty"), "").unwrap();
    nvs.set(&config, &key("name"), "esp-nvs").unwrap();
    nvs.set(&config, &key("long"), long_string().as_str()).unwrap();
    nvs.set(&config, &key("maxlenkey123456"), "fifteen").unwrap();

    let data = key("data");
    nvs.set(&data, &key("small"), pattern(10, 1).as_slice()).unwrap();
    // More than one page holds, so it is split into chunks with a blob index.
    nvs.set(&data, &key("large"), pattern(6000, 2).as_slice()).unwrap();
    nvs.set(&data, &key("gone"), pattern(100, 3).as_slice()).unwrap();

    // Overwrites, with values of other sizes, and deletes.
    nvs.set(&app, &key("u32"), 42u32).unwrap();
    nvs.set(&config, &key("name"), "esp-nvs, renamed").unwrap();
    nvs.set(&data, &key("large"), pattern(5000, 4).as_slice()).unwrap();
    nvs.delete(&data, &key("gone")).unwrap();
    nvs.delete(&app, &key("bool")).unwrap();

    let churn = key("churn");
    for i in 0..CHURN {
        nvs.set(&churn, &key("counter"), i).unwrap();
        if i % 100 == 0 {
            nvs.set(&churn, &key("last"), pattern(64, i as u8).as_slice()).unwrap();
        }
    }
}
