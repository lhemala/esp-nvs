//! The `Get<T>` trait and its implementation in this module allows providing a single generic,
//! overloaded function `get<T>()` for all supported types of the driver.

use alloc::string::String;
use alloc::vec::Vec;

use embedded_storage::nor_flash::NorFlash;

use crate::error::Error;
use crate::platform::Crc;
use crate::{
    Key,
    Nvs,
    raw,
};

pub trait Get<T> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<T, Error>;
}

impl<T, G: Get<T>> Get<T> for &mut G {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<T, Error> {
        (*self).get(namespace, key)
    }
}

impl<F: NorFlash, C: Crc> Get<bool> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<bool, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::U8)?;
        Ok(value as u8 != 0)
    }
}

impl<F: NorFlash, C: Crc> Get<u8> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<u8, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::U8)?;
        Ok(value as u8)
    }
}

impl<F: NorFlash, C: Crc> Get<u16> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<u16, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::U16)?;
        Ok(value as u16)
    }
}

impl<F: NorFlash, C: Crc> Get<u32> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<u32, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::U32)?;
        Ok(value as u32)
    }
}

impl<F: NorFlash, C: Crc> Get<u64> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<u64, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::U64)?;
        Ok(value)
    }
}

impl<F: NorFlash, C: Crc> Get<i8> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<i8, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::I8)?;
        Ok(value.cast_signed() as i8)
    }
}

impl<F: NorFlash, C: Crc> Get<i16> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<i16, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::I16)?;
        Ok(value.cast_signed() as i16)
    }
}

impl<F: NorFlash, C: Crc> Get<i32> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<i32, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::I32)?;
        Ok(value.cast_signed() as i32)
    }
}

impl<F: NorFlash, C: Crc> Get<i64> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<i64, Error> {
        let value = self.get_primitive(namespace, key, raw::ItemType::I64)?;
        Ok(value.cast_signed())
    }
}

impl<F: NorFlash, C: Crc> Get<String> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<String, Error> {
        self.get_string(namespace, key)
    }
}

impl<F: NorFlash, C: Crc> Get<Vec<u8>> for Nvs<F, C> {
    fn get(&mut self, namespace: &Key, key: &Key) -> Result<Vec<u8>, Error> {
        self.get_blob(namespace, key)
    }
}
