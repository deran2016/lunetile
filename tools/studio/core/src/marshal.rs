//! Bounded reader/writer for XP script arrays (port of scripts/rxdata.py).
//! Untouched entries keep their exact bytes; only the payload string of a
//! replaced entry is rewritten, and the result is read back and compared.
use crate::error::{invalid, Result};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Decompress, FlushDecompress, Status};
use std::collections::BTreeMap;
use std::io::Write;

pub const SOURCE_LIMIT: usize = 16 * 1024 * 1024;

pub fn integer(value: i64) -> Result<Vec<u8>> {
    if value == 0 {
        return Ok(vec![0]);
    }
    if 0 < value && value < 123 {
        return Ok(vec![(value + 5) as u8]);
    }
    if -124 < value && value < 0 {
        return Ok(vec![((value - 5) & 255) as u8]);
    }
    if !(-0x8000_0000..=0x7fff_ffff).contains(&value) {
        return invalid("Marshal integer exceeds int32");
    }
    if value > 0 {
        let bytes = value.to_le_bytes();
        let size = (64 - value.leading_zeros() as usize).div_ceil(8);
        let mut out = vec![size as u8];
        out.extend_from_slice(&bytes[..size]);
        return Ok(out);
    }
    for size in 1..=4usize {
        if -(1i64 << (8 * size)) <= value {
            let masked = value & ((1i64 << (8 * size)) - 1);
            let mut out = vec![(256 - size) as u8];
            out.extend_from_slice(&masked.to_le_bytes()[..size]);
            return Ok(out);
        }
    }
    invalid("Cannot encode integer")
}

pub fn string(value: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![b'"'];
    out.extend(integer(value.len() as i64)?);
    out.extend_from_slice(value);
    Ok(out)
}

/// zlib.compress(data) with Python's default level.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
    encoder.write_all(data).expect("in-memory write");
    encoder.finish().expect("in-memory write")
}

/// Inflate one complete zlib stream; trailing bytes, truncation and oversize are errors.
pub fn inflate(compressed: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut decoder = Decompress::new(true);
    let mut out: Vec<u8> = Vec::with_capacity(compressed.len().saturating_mul(4).min(limit.saturating_add(1)).max(64));
    loop {
        let consumed = decoder.total_in() as usize;
        let produced = out.len();
        if out.len() == out.capacity() {
            out.reserve(64 * 1024);
        }
        let status = decoder
            .decompress_vec(&compressed[consumed..], &mut out, FlushDecompress::None)
            .map_err(|error| crate::error::Error::new(crate::error::Code::InvalidData, format!("Invalid zlib script: {error}")))?;
        if out.len() > limit {
            return invalid("Invalid or oversized zlib script");
        }
        if status == Status::StreamEnd {
            break;
        }
        if decoder.total_in() as usize == consumed && out.len() == produced && out.len() < out.capacity() {
            return invalid("Invalid or oversized zlib script");
        }
    }
    if decoder.total_in() as usize != compressed.len() {
        return invalid("Invalid or oversized zlib script");
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub name: Vec<u8>,
    pub compressed: Vec<u8>,
    pub raw: Vec<u8>,
    pub payload_span: Option<(usize, usize)>,
}

impl Entry {
    pub fn new(id: i64, name: impl Into<Vec<u8>>, compressed: impl Into<Vec<u8>>) -> Self {
        Entry { id, name: name.into(), compressed: compressed.into(), raw: Vec::new(), payload_span: None }
    }
    pub fn source(&self) -> Result<Vec<u8>> {
        inflate(&self.compressed, SOURCE_LIMIT)
    }
}

#[derive(Debug, Clone)]
enum Value {
    Int(i64),
    Bool,
    Str(Vec<u8>, Option<(usize, usize)>),
    Sym,
    Array(Vec<Value>),
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    objects: Vec<Value>,
    symbols: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        if size > self.data.len() - self.pos {
            return invalid(format!("Truncated Marshal at {}", self.pos));
        }
        let value = &self.data[self.pos..self.pos + size];
        self.pos += size;
        Ok(value)
    }
    fn number(&mut self) -> Result<i64> {
        let prefix = self.take(1)?[0] as i8 as i64;
        if prefix == 0 {
            return Ok(0);
        }
        if prefix > 4 {
            return Ok(prefix - 5);
        }
        if prefix < -4 {
            return Ok(prefix + 5);
        }
        let raw = self.take(prefix.unsigned_abs() as usize)?;
        let mut value: i64 = 0;
        for (index, byte) in raw.iter().enumerate() {
            value |= (*byte as i64) << (8 * index);
        }
        if prefix < 0 {
            value -= 1i64 << (8 * raw.len());
        }
        Ok(value)
    }
    fn length(&mut self) -> Result<usize> {
        let value = self.number()?;
        if value < 0 {
            return invalid(format!("Truncated Marshal at {}", self.pos));
        }
        Ok(value as usize)
    }
    fn object(&mut self, depth: usize) -> Result<Value> {
        if depth > 8 {
            return invalid("Script nesting exceeds schema");
        }
        let start = self.pos;
        let kind = self.take(1)?[0];
        match kind {
            b'i' => Ok(Value::Int(self.number()?)),
            b'T' | b'F' => Ok(Value::Bool),
            b'"' => {
                let size = self.length()?;
                let bytes = self.take(size)?.to_vec();
                let value = Value::Str(bytes, Some((start, self.pos)));
                self.objects.push(value.clone());
                Ok(value)
            }
            b':' => {
                let size = self.length()?;
                self.take(size)?;
                self.symbols += 1;
                Ok(Value::Sym)
            }
            b'@' | b';' => {
                let index = self.number()?;
                let table = if kind == b'@' { self.objects.len() } else { self.symbols };
                if index < 0 || index as usize >= table {
                    return invalid("Invalid Marshal reference");
                }
                if kind == b'@' { Ok(self.objects[index as usize].clone()) } else { Ok(Value::Sym) }
            }
            b'I' => {
                let value = self.object(depth + 1)?;
                let count = self.number()?;
                if !(0..=32).contains(&count) {
                    return invalid("Invalid string metadata count");
                }
                for _ in 0..count {
                    self.object(depth + 1)?;
                    self.object(depth + 1)?;
                }
                Ok(value)
            }
            b'[' => {
                let count = self.number()?;
                if count < 0 || count as usize > self.data.len() - self.pos {
                    return invalid("Invalid array length");
                }
                let slot = self.objects.len();
                self.objects.push(Value::Array(Vec::new()));
                let mut items = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    items.push(self.object(depth + 1)?);
                }
                self.objects[slot] = Value::Array(items.clone());
                Ok(Value::Array(items))
            }
            _ => invalid(format!("Unsupported Scripts.rxdata Marshal tag {} at {}", python_bytes(&[kind]), self.pos - 1)),
        }
    }
}

/// Python bytes repr for messages that mirror the Python tools.
fn python_bytes(bytes: &[u8]) -> String {
    let mut out = String::from("b'");
    for &byte in bytes {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'\'' => out.push_str("\\'"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            0x20..=0x7e => out.push(byte as char),
            _ => out.push_str(&format!("\\x{byte:02x}")),
        }
    }
    out.push('\'');
    out
}

/// A Marshal 4.8 Array of string Arrays (helper reports such as text-changes.rxdata).
pub fn read_string_rows(data: &[u8]) -> Result<Vec<Vec<Vec<u8>>>> {
    let mut reader = Reader { data, pos: 0, objects: Vec::new(), symbols: 0 };
    if reader.take(2).ok() != Some(b"".as_slice()) {
        return invalid("Invalid text conversion report");
    }
    let Value::Array(rows) = reader.object(0)? else { return invalid("Invalid text conversion report") };
    if reader.pos != data.len() {
        return invalid("Trailing text conversion report data");
    }
    rows.into_iter()
        .map(|row| match row {
            Value::Array(items) => items.into_iter().map(|item| match item {
                Value::Str(bytes, _) => Ok(bytes),
                _ => invalid("Invalid text conversion report"),
            }).collect(),
            _ => invalid("Invalid text conversion report"),
        })
        .collect()
}

pub fn read(data: &[u8]) -> Result<Vec<Entry>> {
    let mut reader = Reader { data, pos: 0, objects: Vec::new(), symbols: 0 };
    if reader.take(3)? != b"\x04\x08[" {
        return invalid("Expected Marshal 4.8 script Array");
    }
    let count = reader.number()?;
    // The outer array occupies object-reference slot zero.
    reader.objects.push(Value::Array(Vec::new()));
    if !(0..=10000).contains(&count) {
        return invalid("Invalid script count");
    }
    let mut entries = Vec::with_capacity(count as usize);
    for index in 0..count {
        let start = reader.pos;
        let value = reader.object(0)?;
        let Value::Array(items) = value else { return invalid(format!("Invalid script entry {index}")) };
        let (id, name, payload, span) = match items.as_slice() {
            [Value::Int(id), Value::Str(name, _), Value::Str(payload, span)] => (*id, name.clone(), payload.clone(), *span),
            _ => return invalid(format!("Invalid script entry {index}")),
        };
        let local = span.filter(|(begin, _)| *begin >= start).map(|(begin, end)| (begin - start, end - start));
        let entry = Entry { id, name, compressed: payload, raw: data[start..reader.pos].to_vec(), payload_span: local };
        entry.source()?;
        entries.push(entry);
    }
    if reader.pos != data.len() {
        return invalid("Trailing script archive data");
    }
    Ok(entries)
}

/// Replace whole sources by entry index; every other entry keeps its exact bytes.
pub fn write(entries: &[Entry], replacements: &BTreeMap<usize, Vec<u8>>) -> Result<Vec<u8>> {
    if replacements.keys().any(|index| *index >= entries.len()) {
        return invalid("Invalid replacement index");
    }
    let mut out = b"\x04\x08[".to_vec();
    out.extend(integer(entries.len() as i64)?);
    for (index, entry) in entries.iter().enumerate() {
        match replacements.get(&index) {
            None => out.extend_from_slice(&entry.raw),
            Some(source) => {
                let Some((start, end)) = entry.payload_span else {
                    return invalid("Cannot replace a shared compressed script reference");
                };
                out.extend_from_slice(&entry.raw[..start]);
                out.extend(string(&compress(source))?);
                out.extend_from_slice(&entry.raw[end..]);
            }
        }
    }
    let parsed = read(&out)?;
    if parsed.len() != entries.len() {
        return invalid("Script replacement changes the entry count");
    }
    for (index, (before, after)) in entries.iter().zip(&parsed).enumerate() {
        let expected = match replacements.get(&index) {
            Some(source) => source.clone(),
            None => before.source()?,
        };
        if (before.id, &before.name) != (after.id, &after.name) || after.source()? != expected {
            return invalid("Script replacement changes a shared Marshal reference");
        }
        if !replacements.contains_key(&index) && before.raw != after.raw {
            return invalid("Untouched script bytes changed");
        }
    }
    Ok(out)
}

/// Whether the archive marks its strings as UTF-8, as the VX Ace editor writes them.
pub fn encoded_strings(entries: &[Entry]) -> bool {
    entries.first().is_some_and(|entry| entry.raw.windows(4).any(|bytes| bytes == b":\x06ET"))
}

/// Fresh Marshal 4.8 Array of [Integer, String, String] with no shared references
/// (rxdata.build in the Python tools). `encoded` marks the strings as UTF-8.
pub fn build(entries: &[(i64, Vec<u8>, Vec<u8>)], encoded: bool) -> Result<Vec<u8>> {
    let mut symbol: &[u8] = b"\x06:\x06ET";
    let mut text = |value: &[u8]| -> Result<Vec<u8>> {
        if !encoded {
            return string(value);
        }
        // Only the first use spells out the :E symbol; later ones refer to it.
        let mut out = vec![b'I'];
        out.extend(string(value)?);
        out.extend_from_slice(std::mem::replace(&mut symbol, b"\x06;\0T"));
        Ok(out)
    };
    let mut out = b"\x04\x08[".to_vec();
    out.extend(integer(entries.len() as i64)?);
    for (id, name, compressed) in entries {
        out.push(b'[');
        out.extend(integer(3)?);
        out.push(b'i');
        out.extend(integer(*id)?);
        out.extend(text(name)?);
        out.extend(text(compressed)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(scripts: &[(i64, &[u8], &[u8])]) -> Vec<u8> {
        let items: Vec<_> = scripts.iter().map(|(id, name, body)| (*id, name.to_vec(), compress(body))).collect();
        build(&items, false).unwrap()
    }

    #[test]
    fn signed_integer_boundaries() {
        for value in [-2147483648i64, -65537, -65536, -257, -256, -255, -129, -128, -124, -123, -5, -4, -1, 0, 1, 122, 123, 127, 128, 255, 256, 65535, 2147483647] {
            let data = integer(value).unwrap();
            let mut reader = Reader { data: &data, pos: 0, objects: Vec::new(), symbols: 0 };
            assert_eq!(reader.number().unwrap(), value);
            assert_eq!(reader.pos, data.len());
        }
        assert!(integer(1 << 31).is_err());
    }

    #[test]
    fn preserves_untouched_entry_bytes() {
        let raw = archive(&[(-123, b"first", b"puts 1"), (123, b"second", b"puts 2")]);
        let entries = read(&raw).unwrap();
        assert_eq!(write(&entries, &BTreeMap::new()).unwrap(), raw);
        let rebuilt = write(&entries, &BTreeMap::from([(1, b"puts 3".to_vec())])).unwrap();
        let parsed = read(&rebuilt).unwrap();
        assert_eq!(parsed[0].raw, entries[0].raw);
        assert_eq!(parsed[1].source().unwrap(), b"puts 3");
        assert_eq!(parsed[1].id, 123);
    }

    #[test]
    fn encoded_strings_are_written_as_the_editor_does() {
        let items = [(1, b"A".to_vec(), compress(b"x")), (2, "한글".as_bytes().to_vec(), compress(b"y"))];
        let raw = build(&items, true).unwrap();
        assert!(raw.starts_with(b"\x04\x08[\x07[\x08i\x06I\"\x06A\x06:\x06ETI\""));
        let entries = read(&raw).unwrap();
        assert_eq!((entries[1].id, entries[1].name.as_slice(), entries[1].source().unwrap().as_slice()), (2, "한글".as_bytes(), &b"y"[..]));
        assert!(encoded_strings(&entries) && !encoded_strings(&read(&build(&items, false).unwrap()).unwrap()));
        let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../template-vxa/Data/Scripts.rvdata2");
        if let Ok(original) = std::fs::read(template) {
            let rows: Vec<_> = read(&original).unwrap().into_iter().map(|entry| (entry.id, entry.name, entry.compressed)).collect();
            assert_eq!(build(&rows, true).unwrap(), original);
        }
    }

    #[test]
    fn rejects_truncated_and_unexpected_objects() {
        for raw in [&b""[..], b"\x04\x08[\x06", b"\x04\x08[\xff", b"\x04\x08[\x06@\x00", b"\x04\x08[\x00extra"] {
            assert!(read(raw).is_err(), "{raw:?}");
        }
    }

    #[test]
    fn rejects_zlib_trailer_and_truncation() {
        let good = compress(b"x");
        let mut trailer = good.clone();
        trailer.extend_from_slice(b"extra");
        for payload in [trailer, good[..good.len() - 1].to_vec(), b"raw Ruby".to_vec()] {
            assert!(Entry::new(1, b"name".to_vec(), payload).source().is_err());
        }
        assert_eq!(Entry::new(1, b"n".to_vec(), good).source().unwrap(), b"x");
    }

    #[test]
    fn oversized_sources_are_rejected() {
        let big = vec![b'a'; SOURCE_LIMIT + 1];
        assert!(inflate(&compress(&big), SOURCE_LIMIT).is_err());
        assert_eq!(inflate(&compress(&big[..SOURCE_LIMIT]), SOURCE_LIMIT).unwrap().len(), SOURCE_LIMIT);
    }
}
