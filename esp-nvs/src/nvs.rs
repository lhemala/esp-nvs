//! The main NVS storage type and public API.
//!
//! This module contains the [`Nvs`] struct which provides the high-level
//! interface for reading and writing values to NVS flash storage.

use alloc::collections::{
    BTreeMap,
    BinaryHeap,
};
use alloc::vec::Vec;

use embedded_storage::nor_flash::NorFlash;

use crate::error::Error;
use crate::get::Get;
use crate::page::{
    IterPageItems,
    ThinPage,
    ThinPageState,
};
use crate::platform::{
    Crc,
    Hal,
    Platform,
    SoftwareCrc,
};
use crate::raw::{
    ENTRIES_PER_PAGE,
    FLASH_SECTOR_SIZE,
    Item,
    ItemType,
};
use crate::set::Set;
use crate::types::ChunkIndex;
use crate::{
    EntryStatistics,
    Key,
    MAX_KEY_LENGTH,
    NvsStatistics,
    PageStatistics,
};

/// The Nvs struct keeps information about all pages in memory. Increases in size with
/// the numer of pages in the partition.
///
/// `F` is the flash the partition lives on and `C` the [`Crc`] entries are checksummed with,
/// [`SoftwareCrc`] unless picked with [`Nvs::with_crc`].
pub struct Nvs<F: NorFlash, C: Crc = SoftwareCrc> {
    pub(crate) hal: Hal<F, C>,
    pub(crate) base_address: usize,
    pub(crate) sectors: u16,
    pub(crate) faulted: bool,
    pub(crate) purge: bool,

    // set after calling self.load_sectors
    pub(crate) namespaces: BTreeMap<Key, u8>,
    pub(crate) free_pages: BinaryHeap<ThinPage>,
    pub(crate) pages: Vec<ThinPage>,
    /// Legacy single-page blobs the scan came across, as (namespace index, key), for
    /// `migrate_legacy_blobs`.
    pub(crate) legacy_blobs: Vec<(u8, Key)>,
}

impl<F: NorFlash> Nvs<F> {
    /// Mimics the original C++ driver behavior and reads all sectors of the given partition to
    /// 1. Resolve all existing namespaces
    /// 2. Create a hashed key cache per page for quicker lookups
    /// 3. Cleanup duplicate entries
    /// 4. Cleanup of duplicated blobs or orphaned blob data
    ///
    /// Pages or entries with invalid CRC32 values are marked as corrupt and are erased when
    /// necessary.
    ///
    /// Checksums with [`SoftwareCrc`]; [`Nvs::with_crc`] takes another [`Crc`].
    pub fn new(partition_offset: usize, partition_size: usize, flash: F) -> Result<Nvs<F>, Error> {
        Nvs::with_crc(partition_offset, partition_size, flash, SoftwareCrc)
    }
}

impl<F: NorFlash, C: Crc> Nvs<F, C> {
    /// [`Nvs::new`], checksumming with `C` instead of [`SoftwareCrc`], e.g.
    /// `Nvs::with_crc(offset, size, flash, esp_nvs::platform::RomCrc)`. Only the type of `_crc`
    /// matters.
    pub fn with_crc(partition_offset: usize, partition_size: usize, flash: F, _crc: C) -> Result<Nvs<F, C>, Error> {
        if !partition_offset.is_multiple_of(FLASH_SECTOR_SIZE) {
            return Err(Error::InvalidPartitionOffset);
        }

        if !partition_size.is_multiple_of(FLASH_SECTOR_SIZE) {
            return Err(Error::InvalidPartitionSize);
        }

        // A single page still makes sense for reading a read-only image, but an empty partition
        // does not. Writing needs two, one to write to and one in reserve for
        // defragmentation; with fewer `set` reports `FlashFull`.
        let sectors = partition_size / FLASH_SECTOR_SIZE;
        if !(1..=u16::MAX as usize).contains(&sectors) {
            return Err(Error::InvalidPartitionSize);
        }

        // Flash addresses are u32, and the partition has to lie inside the flash it is read from:
        // past either, reads and writes would wrap or run into whatever `hal` does out of range.
        // The last byte is compared rather than the end, which is 2^32 at most and does not fit a
        // 32-bit usize. `end` is at least one sector here.
        match partition_offset.checked_add(partition_size) {
            Some(end) if end <= flash.capacity() && end - 1 <= u32::MAX as usize => {}
            _ => return Err(Error::InvalidPartitionSize),
        }

        let mut nvs: Nvs<F, C> = Self {
            hal: Hal::new(flash),
            base_address: partition_offset,
            sectors: sectors as u16,
            namespaces: BTreeMap::new(),
            free_pages: Default::default(),
            pages: Default::default(),
            legacy_blobs: Default::default(),
            faulted: false,
            purge: false,
        };

        match nvs.load_sectors() {
            Ok(()) => Ok(nvs),
            Err(Error::FlashError) => {
                nvs.faulted = true;
                Err(Error::FlashError)
            }
            Err(e) => Err(e),
        }
    }

    /// Get a value from the flash.
    ///
    /// Supported types are bool, singed and unsigned integers up to 64-bit width, String and Vec.
    ///
    /// Both namespace and may have up to 15 characters.
    pub fn get<R>(&mut self, namespace: &Key, key: &Key) -> Result<R, Error>
    where
        Nvs<F, C>: Get<R>,
    {
        match Get::get(self, namespace, key) {
            Ok(val) => Ok(val),
            Err(Error::FlashError) => {
                self.faulted = true;
                Err(Error::FlashError)
            }
            Err(e) => Err(e),
        }
    }

    /// Set a value and write it to the flash
    ///
    /// Type support:
    ///  * bool, singed and unsigned integers up to 64-bit width: saved as primitive value with 32
    ///    bytes
    ///  * &str: Saved on a single page with a max size of 4000 bytes
    ///  * &[u8]: May span multiple pages, max size ~500kB
    pub fn set<R>(&mut self, namespace: &Key, key: &Key, value: R) -> Result<(), Error>
    where
        Nvs<F, C>: Set<R>,
    {
        if self.faulted {
            return Err(Error::FlashError);
        }

        match Set::set(self, namespace, key, value) {
            Ok(()) => Ok(()),
            Err(Error::FlashError) => {
                self.faulted = true;
                Err(Error::FlashError)
            }
            Err(e) => Err(e),
        }
    }

    /// Returns an iterator over all known namespaces.
    pub fn namespaces(&self) -> impl Iterator<Item = &Key> {
        self.namespaces.keys()
    }

    /// Returns an iterator over all keys in all namespaces.
    ///
    /// # Errors
    ///
    /// The iterator yields an error if there is a flash read error.
    pub fn keys(&mut self) -> impl Iterator<Item = Result<(Key, Key), Error>> {
        IterKeys::new(&self.pages, &mut self.hal, &self.namespaces)
    }

    /// Returns an iterator over all data entries with their types.
    ///
    /// Each item yields `(namespace_key, entry_key, item_type)`. Namespace
    /// definition entries are skipped. For multi-chunk blobs, only a single
    /// representative entry is returned (with type [`ItemType::BlobIndex`]).
    /// Legacy single-page blobs are returned with type [`ItemType::Blob`].
    ///
    /// # Errors
    ///
    /// The iterator yields an error if there is a flash read error.
    pub fn typed_entries(&mut self) -> impl Iterator<Item = Result<(Key, Key, ItemType), Error>> {
        IterTypedEntries::new(&self.pages, &mut self.hal, &self.namespaces)
    }

    /// Delete a key
    ///
    /// Ignores missing keys or the namespaces
    pub fn delete(&mut self, namespace: &Key, key: &Key) -> Result<(), Error> {
        if self.faulted {
            return Err(Error::FlashError);
        }

        if key.0[MAX_KEY_LENGTH] != b'\0' {
            return Err(Error::KeyMalformed);
        }
        if namespace.0[MAX_KEY_LENGTH] != b'\0' {
            return Err(Error::NamespaceMalformed);
        }

        let namespace_index = match self.namespaces.get(namespace) {
            Some(&idx) => idx,
            None => return Ok(()), // Namespace doesn't exist, that's fine
        };
        let result = self.delete_key(namespace_index, key, ChunkIndex::Any);
        match result {
            Err(Error::KeyNotFound) => Ok(()),
            Err(Error::FlashError) => {
                self.faulted = true;
                Err(Error::FlashError)
            }
            other => other,
        }
    }

    /// Enable or disable continuous purge mode.
    ///
    /// When enabled, every subsequent delete or overwrite physically zeroes the old value's bytes
    /// in flash in addition to marking the entry erased, mirroring the ESP-IDF
    /// `NVS_READWRITE_PURGE` open mode. It is disabled by default, preserving the standard
    /// mark-as-erased behavior and its flash-write economy.
    ///
    /// Enabling this does not purge data that is already marked erased, call [`Self::purge_all()`]
    /// once for that.
    pub fn set_purge_mode(&mut self, enabled: bool) {
        self.purge = enabled;
    }

    /// Returns whether continuous purge mode is enabled.
    pub fn purge_mode(&self) -> bool {
        self.purge
    }

    /// Physically overwrite with zeros every value in `namespace` that is marked erased (by an
    /// earlier delete or overwrite) but whose bytes still remain in flash.
    ///
    /// Purging performs additional flash writes but does not change which keys are readable. A
    /// missing namespace is a no-op.
    ///
    /// Scrubbing relies on each erased item's header still being intact to determine how many
    /// entries the item spans. This holds for values erased in the standard mark-as-erased mode. A
    /// multi-entry item whose header is corrupt, or was already partially zeroed, *may* have its
    /// trailing data entries left unscrubbed.
    pub fn purge_all(&mut self, namespace: &Key) -> Result<(), Error> {
        if self.faulted {
            return Err(Error::FlashError);
        }

        if namespace.0[MAX_KEY_LENGTH] != b'\0' {
            return Err(Error::NamespaceMalformed);
        }

        let Some(namespace_index) = self.namespaces.get(namespace) else {
            // Namespace doesn't exist, nothing to purge.
            return Ok(());
        };

        for index in 0..self.pages.len() {
            let page = self.pages.get_mut(index).unwrap();
            if let Err(Error::FlashError) = page.purge_erased_for_namespace(&mut self.hal, *namespace_index) {
                self.faulted = true;
                return Err(Error::FlashError);
            }
        }

        Ok(())
    }

    /// Consume the NVS instance and return the underlying flash.
    ///
    /// This is useful for extracting the flash data after writing entries
    /// (e.g. with [`crate::mem_flash::MemFlash`]).
    pub fn into_inner(self) -> F {
        self.hal.flash
    }

    /// Returns detailed statistics about the NVS partition usage
    pub fn statistics(&mut self) -> Result<NvsStatistics, Error> {
        if self.faulted {
            return Err(Error::FlashError);
        }

        let mut page_stats = PageStatistics {
            empty: 0,
            active: 0,
            full: 0,
            erasing: 0,
            corrupted: 0,
        };

        let mut all_pages: Vec<&ThinPage> = Vec::with_capacity(self.sectors as _);
        all_pages.extend(self.pages.iter());
        all_pages.extend(self.free_pages.iter());
        // sorted for stable output as this is also used in tests
        all_pages.sort_by_key(|page| page.address);

        let entries_per_page = all_pages
            .into_iter()
            .map(|page| {
                match page.get_state() {
                    ThinPageState::Active => page_stats.active += 1,
                    ThinPageState::Full => page_stats.full += 1,
                    ThinPageState::Freeing => page_stats.erasing += 1,
                    ThinPageState::Corrupt => page_stats.corrupted += 1,
                    ThinPageState::Invalid => page_stats.corrupted += 1,
                    ThinPageState::Uninitialized => page_stats.empty += 1,
                }

                if *page.get_state() == ThinPageState::Corrupt {
                    EntryStatistics {
                        empty: 0,
                        written: 0,
                        erased: 0,
                        illegal: ENTRIES_PER_PAGE as _,
                    }
                } else {
                    let (empty, written, erased, illegal) = page.get_entry_statistics();
                    EntryStatistics {
                        empty,
                        written,
                        erased,
                        illegal,
                    }
                }
            })
            .collect::<Vec<_>>();

        let entries_overall = entries_per_page.iter().fold(
            EntryStatistics {
                empty: 0,
                written: 0,
                erased: 0,
                illegal: 0,
            },
            |acc, x| EntryStatistics {
                empty: acc.empty + x.empty,
                written: acc.written + x.written,
                erased: acc.erased + x.erased,
                illegal: acc.illegal + x.illegal,
            },
        );

        Ok(NvsStatistics {
            pages: page_stats,
            entries_per_page,
            entries_overall,
        })
    }
}

/// Iterator over items across all loaded pages.
struct IterLoadedItems<'a, T: Platform> {
    pages: &'a [ThinPage],
    current: Option<IterPageItems<'a, T>>,
}

impl<'a, T: Platform> IterLoadedItems<'a, T> {
    fn new(mut pages: &'a [ThinPage], hal: &'a mut T) -> Self {
        let first = pages.split_off_first();

        Self {
            pages,
            current: first.map(|page| page.items(hal)),
        }
    }
}

impl<'a, T: Platform> Iterator for IterLoadedItems<'a, T> {
    type Item = Result<Item, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        // self.current is only None if there are no pages at all
        let current = self.current.as_mut()?;

        // if the current page is exhausted, move to next page that has items (or until we run out
        // of pages)
        while current.is_empty() {
            let next_page = self.pages.split_off_first()?;

            current.switch_to_page(next_page);
        }

        current.next()
    }
}

/// Iterator over keys in all namespaces.
struct IterKeys<'a, T: Platform> {
    items: IterLoadedItems<'a, T>,
    namespaces: &'a BTreeMap<Key, u8>,
}

impl<'a, T: Platform> IterKeys<'a, T> {
    fn new(pages: &'a [ThinPage], hal: &'a mut T, namespaces: &'a BTreeMap<Key, u8>) -> Self {
        Self {
            items: IterLoadedItems::new(pages, hal),
            namespaces,
        }
    }

    /// `None` for an item whose namespace is unknown. That is not supposed to exist, but it does
    /// once the namespace's own entry is lost to corruption: the scan drops that entry and keeps
    /// the items, which no `get` can reach any more.
    fn item_to_keys(&self, item: Item) -> Option<(Key, Key)> {
        let (namespace_key, _) = self.namespaces.iter().find(|(_, idx)| **idx == item.namespace_index)?;

        Some((*namespace_key, item.key))
    }
}

impl<'a, T: Platform> Iterator for IterKeys<'a, T> {
    type Item = Result<(Key, Key), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            return match self.items.next()? {
                Ok(item) => {
                    // Skip namespace entries (namespace_index == 0) and blob chunks. A blob is
                    // represented by its index, as in `typed_entries`: going by its first chunk
                    // instead left out empty blobs, which have none, and legacy blobs, which are a
                    // single item.
                    if item.namespace_index == 0 || item.type_ == ItemType::BlobData {
                        continue;
                    }

                    match self.item_to_keys(item) {
                        Some(keys) => Some(Ok(keys)),
                        None => continue,
                    }
                }
                Err(err) => Some(Err(err)),
            };
        }
    }
}

/// Iterator over typed entries with their types.
struct IterTypedEntries<'a, T: Platform> {
    items: IterLoadedItems<'a, T>,
    namespaces: &'a BTreeMap<Key, u8>,
}

impl<'a, T: Platform> IterTypedEntries<'a, T> {
    fn new(pages: &'a [ThinPage], hal: &'a mut T, namespaces: &'a BTreeMap<Key, u8>) -> Self {
        Self {
            items: IterLoadedItems::new(pages, hal),
            namespaces,
        }
    }

    /// `None` for an item whose namespace is unknown, see [`IterKeys::item_to_keys`].
    fn item_to_entry(&self, item: Item) -> Option<(Key, Key, ItemType)> {
        let (namespace_key, _) = self.namespaces.iter().find(|(_, idx)| **idx == item.namespace_index)?;

        Some((*namespace_key, item.key, item.type_))
    }
}

impl<'a, T: Platform> Iterator for IterTypedEntries<'a, T> {
    type Item = Result<(Key, Key, ItemType), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            return match self.items.next()? {
                Ok(item) => {
                    // Skip namespace entries
                    if item.namespace_index == 0 {
                        continue;
                    }

                    // Skip BlobData — blobs are represented by their BlobIndex
                    if item.type_ == ItemType::BlobData {
                        continue;
                    }

                    // Include BlobIndex, legacy Blob (0x41), primitives, and Sized
                    match self.item_to_entry(item) {
                        Some(entry) => Some(Ok(entry)),
                        None => continue,
                    }
                }
                Err(err) => Some(Err(err)),
            };
        }
    }
}
