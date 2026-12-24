//! Offline city lookup. scripts/atlas_format.py describes the files, which Android reads too.
use flate2::read::ZlibDecoder;
use serde_json::{json, Value};
use std::{io::Read, net::IpAddr};

const RANGES: &[u8] = include_bytes!("../../app/src/main/assets/cities.idx");
const DATA: &[u8] = include_bytes!("../../app/src/main/assets/cities.bin");
const PLACES: &[u8] = include_bytes!("../../app/src/main/assets/places.idx");
const NAMES: &[u8] = include_bytes!("../../app/src/main/assets/places.bin");
const PLACES_PER_PAGE: usize = 1024;

/// Reads one page front to back. Every read returns None past the end.
struct Page {
    raw: Vec<u8>,
    at: usize,
}

impl Page {
    fn open(data: &[u8], offset: &[u8]) -> Option<Self> {
        let offset = u32::from_be_bytes(offset.try_into().ok()?) as usize;
        let mut raw = Vec::new();
        ZlibDecoder::new(data.get(offset..)?)
            .read_to_end(&mut raw)
            .ok()?;
        Some(Self { raw, at: 0 })
    }
    fn byte(&mut self) -> Option<u8> {
        self.at += 1;
        self.raw.get(self.at - 1).copied()
    }
    fn count(&mut self) -> Option<usize> {
        Some(u16::from_be_bytes([self.byte()?, self.byte()?]) as usize)
    }
    fn varint(&mut self) -> Option<u128> {
        let (mut value, mut shift) = (0u128, 0);
        loop {
            let byte = self.byte()?;
            value |= u128::from(byte & 127).checked_shl(shift)?;
            if byte < 128 {
                return Some(value);
            }
            shift += 7;
        }
    }
    /// Reads one value of a table stored as all high bytes, then all low bytes.
    fn split(&mut self, count: usize, row: usize) -> Option<u16> {
        let high = *self.raw.get(self.at + row)?;
        let low = *self.raw.get(self.at + count + row)?;
        self.at += count * 2;
        Some(u16::from_be_bytes([high, low]))
    }
}

/// The row and place id of the last range that starts at or before the address.
fn place_id(family: u8, address: u128) -> Option<usize> {
    let mut key = [family; 17];
    key[1..].copy_from_slice(&address.to_be_bytes());
    let entry = RANGES
        .chunks_exact(21)
        .take_while(|row| row[..17] <= key[..])
        .last()?;
    if entry[0] != family {
        return None;
    }
    let mut start = u128::from_be_bytes(entry[1..17].try_into().ok()?);
    let mut page = Page::open(DATA, &entry[17..])?;
    let count = page.count()?;
    let zeros = page.at;
    page.at += count.checked_sub(1)?;
    let mut row = 0;
    for gap in 0..count - 1 {
        let distance = page.varint()? << *page.raw.get(zeros + gap)?;
        start = start.checked_add(distance)?;
        if start <= address {
            row = gap + 1;
        }
    }
    let places = page.count()?;
    let mut ids = Vec::with_capacity(places);
    let mut id = 0;
    for _ in 0..places {
        id += page.varint()? as usize;
        ids.push(id);
    }
    ids.get(page.split(count, row)? as usize).copied()
}

pub fn lookup(ip: IpAddr) -> Option<Value> {
    let id = match ip {
        IpAddr::V4(v) => place_id(4, u32::from(v).into()),
        IpAddr::V6(v) => place_id(6, v.into()),
    }?;
    let (index, row) = (id / PLACES_PER_PAGE * 4, id % PLACES_PER_PAGE);
    let mut page = Page::open(NAMES, PLACES.get(index..index + 4)?)?;
    let count = page.count()?;
    let x = (f64::from(page.split(count, row)?) - 18000.0) / 100.0;
    let y = (f64::from(page.split(count, row)?) - 9000.0) / 100.0;
    let names = std::str::from_utf8(page.raw.get(page.at..)?).ok()?;
    let (code, city) = names.split('\n').nth(row)?.split_at_checked(2)?;
    (code != "ZZ").then(|| json!({"code":code, "coords":[x,y], "city":city}))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Taken from the uncompressed DB-IP rows: the last address of one range and the first of the next.
    const CITIES: &[(&str, &str)] = &[
        ("2600:3aa:d2ff:ffff:ffff:ffff:ffff:ffff", "US [-77.49,39.04] Ashburn"),
        ("2600:3aa:d300::", "US [-74.17,40.74] Newark"),
        ("83.219.114.255", "CH [7.31,47.07] Lyss"),
        ("83.219.115.0", "CH [7.45,46.95] Bern"),
        ("2001:8000:b2f3:ffff:ffff:ffff:ffff:ffff", "AU [151.19,-33.82] St Leonards"),
        ("2001:8000:b2f4::", "AU [151.21,-33.87] Sydney"),
        ("195.37.219.255", "DE [8.87,49.3] Waibstadt (Daisbach)"),
        ("195.37.220.0", "DE [13.41,52.52] Berlin (Bezirk Mitte)"),
        ("2602:304:849:ffff:ffff:ffff:ffff:ffff", "US [-74.01,40.71] New York"),
        ("2602:304:84a::", "US [-77.49,39.04] Ashburn"),
        ("114.142.230.255", "GU [144.75,13.48] Hagåtña"),
        ("114.142.231.0", "GU [144.89,13.54] Yigo Village"),
        ("127.0.0.1", "none"),
    ];
    #[test]
    fn resolves_both_families() {
        assert_eq!(lookup("1.0.0.1".parse().unwrap()).unwrap()["code"], "AU");
        assert!(lookup("2606:4700:4700::1111".parse().unwrap()).is_some());
        assert!(lookup("127.0.0.1".parse().unwrap()).is_none());
    }
    #[test]
    fn reads_every_page_and_place() {
        for entry in RANGES.chunks_exact(21) {
            let first = u128::from_be_bytes(entry[1..17].try_into().unwrap());
            for address in [first, first + 255] {
                assert!(place_id(entry[0], address).is_some());
            }
        }
        for page in PLACES.chunks_exact(4) {
            let mut page = Page::open(NAMES, page).unwrap();
            let count = page.count().unwrap();
            let names = std::str::from_utf8(&page.raw[2 + count * 4..]).unwrap();
            assert_eq!(names.lines().count(), count);
        }
    }
    #[test]
    fn keeps_exact_cities_and_range_edges() {
        for (ip, expected) in CITIES {
            let found = lookup(ip.parse().unwrap())
                .map(|v| format!("{} {} {}", v["code"].as_str().unwrap(), v["coords"], v["city"].as_str().unwrap()));
            assert_eq!(found.as_deref().unwrap_or("none"), *expected, "{ip}");
        }
    }
}
