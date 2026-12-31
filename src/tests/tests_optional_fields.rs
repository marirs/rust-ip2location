use crate::{LocationDB, Proxy, ProxyDB, common::Source, error::Error};
use memmap2::MmapMut;
use std::borrow::Cow;

const COUNTRY: &[u8] = b"\x02US\x03USA";
const DASH: &[u8] = b"\x01-";
const NAME: &[u8] = b"\x03A-B";

// DB3 and PX3 both have region and city. PX3 has an extra proxy type column.
fn source(product: u8, fields: &[&[u8]]) -> Result<Source, Error> {
    let mut map = MmapMut::map_anon(128)?;
    map[0] = 3;
    map[1] = 1 + fields.len() as u8;
    map[5] = 1;
    map[9] = 65; // First IPv4 row, one-based.
    map[29] = product;

    // The row starts at byte 64 with 0.0.0.0, followed by string pointers.
    let mut column = 68;
    let mut offset = 96;
    for field in fields {
        map[column..column + 4].copy_from_slice(&(offset as u32).to_le_bytes());
        map[offset..offset + field.len()].copy_from_slice(field);
        offset += field.len();
        column += 4;
    }
    map[column..column + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    Ok(Source::new("fixture.bin".into(), map.make_read_only()?))
}

#[test]
fn location_omits_missing_text_but_preserves_hyphenated_names() -> Result<(), Error> {
    let mut db = LocationDB::new(source(1, &[COUNTRY, DASH, NAME])?);
    db.read_header()?;
    let record = db.ip_lookup("192.0.2.1".parse().unwrap())?;

    assert_eq!(record.region, None);
    assert!(matches!(record.city, Some(Cow::Borrowed("A-B"))));
    let json = serde_json::to_value(&record).unwrap();
    assert!(json.get("region").is_none());
    assert_eq!(json["city"], "A-B");
    Ok(())
}

#[test]
fn missing_proxy_type_does_not_fall_back_to_the_country_code() -> Result<(), Error> {
    let mut db = ProxyDB::new(source(2, &[DASH, COUNTRY, NAME, DASH])?);
    db.read_header()?;
    let record = db.ip_lookup("192.0.2.1".parse().unwrap())?;

    assert_eq!(record.proxy_type, None);
    assert_eq!(record.city, None);
    assert_eq!(record.region.as_deref(), Some("A-B"));
    assert_eq!(record.is_proxy, Some(Proxy::IsAProxy));
    assert_eq!(record.country.unwrap().short_name, "US");
    Ok(())
}
