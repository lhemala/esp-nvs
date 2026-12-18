//! The `Set<T>` trait and its implementations allow providing a single generic,
//! overloaded function `set<T>()` for all supported types of the driver.

use embedded_storage::nor_flash::NorFlash;

use crate::error::Error;
use crate::platform::Crc;
use crate::{
    Key,
    Nvs,
    raw,
};

pub trait Set<T> {
    fn set(&mut self, namespace: &Key, key: &Key, value: T) -> Result<(), Error>;
}

impl<T, S: Set<T>> Set<T> for &mut S {
    fn set(&mut self, namespace: &Key, key: &Key, value: T) -> Result<(), Error> {
        (*self).set(namespace, key, value)
    }
}

impl<F: NorFlash, C: Crc> Set<bool> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: bool) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::U8, value as u64)
    }
}

impl<F: NorFlash, C: Crc> Set<u8> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: u8) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::U8, value as u64)
    }
}

impl<F: NorFlash, C: Crc> Set<u16> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: u16) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::U16, value as u64)
    }
}

impl<F: NorFlash, C: Crc> Set<u32> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: u32) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::U32, value as u64)
    }
}

impl<F: NorFlash, C: Crc> Set<u64> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: u64) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::U64, value)
    }
}

impl<F: NorFlash, C: Crc> Set<i8> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: i8) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::I8, value.cast_unsigned() as _)
    }
}

impl<F: NorFlash, C: Crc> Set<i16> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: i16) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::I16, value.cast_unsigned() as _)
    }
}

impl<F: NorFlash, C: Crc> Set<i32> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: i32) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::I32, value.cast_unsigned() as _)
    }
}

impl<F: NorFlash, C: Crc> Set<i64> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: i64) -> Result<(), Error> {
        self.set_primitive(namespace, *key, raw::ItemType::I64, value.cast_unsigned() as _)
    }
}

impl<F: NorFlash, C: Crc> Set<&str> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: &str) -> Result<(), Error> {
        self.set_str(namespace, *key, value)
    }
}

impl<F: NorFlash, C: Crc> Set<&[u8]> for Nvs<F, C> {
    fn set(&mut self, namespace: &Key, key: &Key, value: &[u8]) -> Result<(), Error> {
        self.set_blob(namespace, *key, value)
    }
}
