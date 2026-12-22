//! Each index entry has a family byte, a padded network-order IP, and a block offset.
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::{io::Read, net::IpAddr};

const INDEX: &[u8] = include_bytes!("../../app/src/main/assets/cities.idx");
const PLACES: &[u8] = include_bytes!("../../app/src/main/assets/places.bin");
const DATA: &[u8] = include_bytes!("../../app/src/main/assets/cities.bin");

pub fn lookup(ip: IpAddr) -> Option<Value> {
    let mut key = [0u8; 17];
    match ip {
        IpAddr::V4(v) => {
            key[0] = 4;
            key[13..].copy_from_slice(&v.octets());
        }
        IpAddr::V6(v) => {
            key[0] = 6;
            key[1..].copy_from_slice(&v.octets());
        }
    }
    let entry = INDEX
        .chunks_exact(21)
        .take_while(|row| row[..17] <= key[..])
        .last()?;
    let offset = u32::from_be_bytes(entry[17..].try_into().ok()?) as usize;
    let mut block = Vec::new();
    GzDecoder::new(DATA.get(offset..)?)
        .read_to_end(&mut block)
        .ok()?;
    let count = u16::from_be_bytes(block.get(..2)?.try_into().ok()?) as usize;
    let keys = block.get(2..2 + count * 17)?;
    let row = keys.chunks_exact(17).rposition(|v| v <= key.as_slice())?;
    let at = 2 + count * 17 + row * 4;
    let place = u32::from_be_bytes(block.get(at..at + 4)?.try_into().ok()?) as usize;
    let len = u16::from_be_bytes(PLACES.get(place..place + 2)?.try_into().ok()?) as usize;
    let line = std::str::from_utf8(PLACES.get(place + 2..place + 2 + len)?).ok()?;
    let mut fields = line.split('\t');
    let code = fields.next()?;
    if code == "ZZ" {
        return None;
    }
    let x = fields.next()?.parse::<f64>().ok()?;
    let y = fields.next()?.parse::<f64>().ok()?;
    Some(json!({"code":code, "coords":[x,y], "city":fields.next()?}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_both_families() {
        assert_eq!(lookup("1.0.0.1".parse().unwrap()).unwrap()["code"], "AU");
        assert!(lookup("2606:4700:4700::1111".parse().unwrap()).is_some());
        assert!(lookup("127.0.0.1".parse().unwrap()).is_none());
    }
}
