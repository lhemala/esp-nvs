# esp-nvs

This is an ESP-IDF compatible, bare metal, non-volatile storage (NVS) library.

## Motivation

The motivation to write this library was
1. to have a backwards compatible NVS driver in case someone is upgrading existing systems from ESP-IDF.
2. to take advantage of the many people working at espressif, who probably spent a minute or two when designing
   the underlying, flash-friendly data structure.

Therefore, the code is based on the [NVS documentation from espressif](https://docs.espressif.com/projects/esp-idf/en/latest/esp32/api-reference/storage/nvs_flash.html)
and inspired by the [actual C++ implementation](https://github.com/espressif/esp-idf/tree/master/components/nvs_flash).

## Compatibility

Blobs are written in the multi-page format ESP-IDF uses since v4.0. Blobs in the older single-page format, as found on
partitions written by earlier ESP-IDF versions, are migrated to the multi-page format when the partition is opened. A
blob there is no room for yet stays in the old format until there is, and is read, listed and kept all the same.

## Safety

Since the data structure on the flash is based on C structs, some `unsafe` blocks are used to transmute the read memory
to `#[repr(C,packed)]` structs and unions. Nevertheless, all data structures include CRC32 checksums which are checked and handled.
The use of unions requires unsafe as well.

## Status

This library is used in production, but nevertheless, there might be some kinks here and there.

## Example

esp-nvs runs on any flash implementing `embedded_storage::nor_flash::NorFlash`. On host,
`esp_nvs::mem_flash::MemFlash` keeps the partition in memory.

Entries are checksummed with CRC32. `Nvs::new` computes it in software (`esp_nvs::platform::SoftwareCrc`). Enabling a
chip feature adds `esp_nvs::platform::RomCrc`, which uses the CRC32 routine in the chip's ROM through `esp-rom-sys`;
pass it to `Nvs::with_crc`. Any other `esp_nvs::platform::Crc` implementation works the same way.

### With `esp-bootloader-esp-idf`

`FlashRegion` from `esp-bootloader-esp-idf` gives access to a single partition found in the partition table. Its
addresses start at the beginning of the partition, so the partition offset passed to esp-nvs is 0. The partition APIs
need its `unstable-hal` feature and `esp-hal/unstable`, and its `embedded-storage` feature for `FlashRegion` to
implement `NorFlash`.

```toml
[dependencies]
esp-hal                = { version = "1.3", features = ["esp32c6", "unstable"] }
esp-bootloader-esp-idf = { version = "0.7", features = ["esp32c6", "unstable-hal", "embedded-storage"] }
esp-nvs                = { version = "0.7", features = ["esp32c6"] }
```

```rust,ignore
use esp_bootloader_esp_idf::partitions::{
    DataPartitionSubType,
    PARTITION_TABLE_MAX_LEN,
    PartitionType,
    read_partition_table,
};
use esp_hal::flash::{
    Config,
    Flash,
};

let mut flash = Flash::new(peripherals.FLASH, Config::default()).unwrap();

let mut buffer = [0u8; PARTITION_TABLE_MAX_LEN];
let partition_table = read_partition_table(&mut flash, &mut buffer).expect("failed to read the partition table");
let partition = partition_table
    .find_partition(PartitionType::Data(DataPartitionSubType::Nvs))
    .expect("failed to read the partition table")
    .expect("no nvs partition");
let region = partition.as_flash_region(&mut flash).expect("encrypted nvs partition");
let partition_size = region.partition_size();

let mut nvs = esp_nvs::Nvs::with_crc(0, partition_size, region, esp_nvs::platform::RomCrc)
    .expect("failed to create nvs");
```

### With `esp-storage` (deprecated)

`esp-storage` is deprecated in favor of the above, but its `FlashStorage` still works. It covers the whole flash, so
esp-nvs needs the partition's offset. From 0.10 on, `FlashStorage` implements `NorFlash` only with the
`embedded-storage` feature.

```toml
[dependencies]
esp-storage = { version = "0.11", features = ["esp32c6", "embedded-storage"] }
esp-nvs     = { version = "0.7", features = ["esp32c6"] }
```

```rust,ignore
// TODO: Update the offsets according to your partition table definition.
let partition_offset = 0x390000;
let partition_size = 0x32000;

let storage = esp_storage::FlashStorage::new(peripherals.FLASH);

let mut nvs = esp_nvs::Nvs::with_crc(partition_offset, partition_size, storage, esp_nvs::platform::RomCrc)
    .expect("failed to create nvs");
```
