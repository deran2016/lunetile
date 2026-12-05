//! Read-only RGSSAD v1/v3 index (port of scripts/rgssad.py).
use crate::error::{invalid, Result};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const ENTRY_LIMIT: usize = 100_000;
const READ_LIMIT: u32 = 128 * 1024 * 1024;

pub struct Archive {
    pub path: PathBuf,
    size: u64,
    /// Normalized (lowercase, '/') name -> (offset, length, key).
    pub entries: BTreeMap<Vec<u8>, (u64, u32, u32)>,
}

fn step(key: u32) -> u32 {
    key.wrapping_mul(7).wrapping_add(3)
}

fn word(stream: &mut File) -> Result<u32> {
    let mut raw = [0u8; 4];
    if stream.read(&mut raw)? != 4 {
        return invalid("Truncated archive word");
    }
    Ok(u32::from_le_bytes(raw))
}

fn read_exact_or(stream: &mut File, size: usize, message: &str) -> Result<Vec<u8>> {
    let mut buffer = vec![0u8; size];
    let mut filled = 0;
    while filled < size {
        let count = stream.read(&mut buffer[filled..])?;
        if count == 0 {
            return invalid(message.to_string());
        }
        filled += count;
    }
    Ok(buffer)
}

pub fn normalize(name: &[u8]) -> Vec<u8> {
    name.iter().map(|&byte| if byte == b'\\' { b'/' } else { byte.to_ascii_lowercase() }).collect()
}

fn valid_name(name: &[u8]) -> bool {
    !name.contains(&0) && !name.contains(&b':') && name.split(|&byte| byte == b'/').all(|part| !part.is_empty() && part != b"." && part != b"..")
}

impl Archive {
    pub fn open(path: &Path) -> Result<Archive> {
        let mut stream = File::open(path)?;
        let size = stream.metadata()?.len();
        let header = read_exact_or(&mut stream, 8, "Only RGSSAD v1 and v3 are supported").unwrap_or_default();
        let mut archive = Archive { path: path.to_path_buf(), size, entries: BTreeMap::new() };
        if header == b"RGSSAD\x00\x03" {
            archive.index_v3(&mut stream)?;
            return Ok(archive);
        }
        if header != b"RGSSAD\x00\x01" {
            return invalid("Only RGSSAD v1 and v3 are supported");
        }
        let mut key: u32 = 0xdeadcafe;
        while stream.stream_position()? < size {
            let length = word(&mut stream)? ^ key;
            key = step(key);
            if !(1..=4096).contains(&length) {
                return invalid("Invalid archive filename length");
            }
            let encrypted = read_exact_or(&mut stream, length as usize, "Truncated archive filename")?;
            let mut name = Vec::with_capacity(encrypted.len());
            for byte in encrypted {
                name.push(byte ^ (key & 255) as u8);
                key = step(key);
            }
            let name = normalize(&name);
            if !valid_name(&name) {
                return invalid("Invalid archive path");
            }
            let length = word(&mut stream)? ^ key;
            key = step(key);
            let position = stream.stream_position()?;
            if length as u64 > size - position {
                return invalid("Archive entry exceeds file bounds");
            }
            if archive.entries.contains_key(&name) {
                return invalid("Duplicate archive path");
            }
            if archive.entries.len() >= ENTRY_LIMIT {
                return invalid("Too many archive entries");
            }
            archive.entries.insert(name, (position, length, key));
            stream.seek(SeekFrom::Current(length as i64))?;
        }
        Ok(archive)
    }

    fn index_v3(&mut self, stream: &mut File) -> Result<()> {
        let key = word(stream)?.wrapping_mul(9).wrapping_add(3);
        let mut ranges = Vec::new();
        loop {
            let offset = word(stream)? ^ key;
            if offset == 0 {
                break;
            }
            let length = word(stream)? ^ key;
            let entry_key = word(stream)? ^ key;
            let name_size = word(stream)? ^ key;
            if !(1..=4096).contains(&name_size) {
                return invalid("Invalid archive filename length");
            }
            let encrypted = read_exact_or(stream, name_size as usize, "Truncated archive filename")?;
            let name: Vec<u8> = encrypted.iter().enumerate().map(|(index, byte)| byte ^ ((key >> ((index % 4) * 8)) & 255) as u8).collect();
            let name = normalize(&name);
            if !valid_name(&name) {
                return invalid("Invalid archive path");
            }
            if offset as u64 > self.size || length as u64 > self.size - offset as u64 {
                return invalid("Archive entry exceeds file bounds");
            }
            if self.entries.contains_key(&name) {
                return invalid("Duplicate archive path");
            }
            if self.entries.len() >= ENTRY_LIMIT {
                return invalid("Too many archive entries");
            }
            self.entries.insert(name, (offset as u64, length, entry_key));
            ranges.push((offset as u64, offset as u64 + length as u64));
        }
        let mut end = stream.stream_position()?;
        ranges.sort();
        for (start, stop) in ranges {
            if start < end {
                return invalid("Overlapping archive entry or index");
            }
            end = stop;
        }
        Ok(())
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.entries.contains_key(&normalize(name))
    }

    pub fn read(&self, name: &[u8]) -> Result<Vec<u8>> {
        let Some(&(offset, length, mut key)) = self.entries.get(&normalize(name)) else {
            return invalid(format!("Archive entry not found: {}", String::from_utf8_lossy(name)));
        };
        if length > READ_LIMIT {
            return invalid("Archive entry exceeds 128 MiB");
        }
        let mut stream = File::open(&self.path)?;
        if stream.metadata()?.len() != self.size {
            return invalid("Archive changed after indexing");
        }
        stream.seek(SeekFrom::Start(offset))?;
        let mut data = read_exact_or(&mut stream, length as usize, "Truncated archive data")?;
        for (index, byte) in data.iter_mut().enumerate() {
            *byte ^= ((key >> ((index % 4) * 8)) & 255) as u8;
            if index % 4 == 3 {
                key = step(key);
            }
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RGSSAD v1 writer for tests only (mirrors tests/rgssad_fixture.py).
    pub fn write_v1(path: &Path, files: &[(&str, &[u8])]) {
        let mut out = b"RGSSAD\x00\x01".to_vec();
        let mut key: u32 = 0xdeadcafe;
        for (name, data) in files {
            out.extend((name.len() as u32 ^ key).to_le_bytes());
            key = step(key);
            for byte in name.bytes() {
                out.push(byte ^ (key & 255) as u8);
                key = step(key);
            }
            out.extend((data.len() as u32 ^ key).to_le_bytes());
            key = step(key);
            let mut data_key = key;
            for (index, byte) in data.iter().enumerate() {
                out.push(byte ^ ((data_key >> ((index % 4) * 8)) & 255) as u8);
                if index % 4 == 3 {
                    data_key = step(data_key);
                }
            }
        }
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn v1_round_trip_and_case_insensitive_lookup() {
        let dir = std::env::temp_dir().join(format!("lunetile-rgssad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Game.rgssad");
        write_v1(&path, &[("Data\\System.rxdata", b"system bytes"), ("Graphics\\Titles\\t.png", b"png")]);
        let archive = Archive::open(&path).unwrap();
        assert!(archive.contains(b"data/system.rxdata"));
        assert_eq!(archive.read(b"DATA\\SYSTEM.RXDATA").unwrap(), b"system bytes");
        assert_eq!(archive.read(b"graphics/titles/t.png").unwrap(), b"png");
        assert!(archive.read(b"missing").is_err());
        write_v1(&path, &[("..\\evil", b"x")]);
        assert!(Archive::open(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
