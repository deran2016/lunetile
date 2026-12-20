//! Deterministic ZIP writer laid out exactly like Python's zipfile (ZIP_DEFLATED, level 6,
//! create_system 0, no attributes, seekable output), plus a read-back check.
use crate::error::{Code, Error, Result};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const ZIP64_LIMIT: u64 = (1 << 31) - 1;

pub enum Source {
    File(PathBuf),
    Bytes(Vec<u8>),
}

impl Source {
    fn size(&self) -> Result<u64> {
        Ok(match self {
            Source::File(path) => std::fs::metadata(path)?.len(),
            Source::Bytes(data) => data.len() as u64,
        })
    }
}

fn zip_error(message: impl Into<String>) -> Error {
    Error::new(Code::InvalidData, message)
}

/// (year, month, day, hour, minute, second) of a Unix time in UTC (time.gmtime).
pub fn gmtime(seconds: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400) as u32;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rest / 3600, rest / 60 % 60, rest % 60)
}

/// SOURCE_DATE_EPOCH (not before 1980) or 1980-01-01 00:00:00.
pub fn zip_time() -> Result<(i64, u32, u32, u32, u32, u32)> {
    match std::env::var("SOURCE_DATE_EPOCH") {
        Ok(value) => {
            let seconds: i64 = value.trim().parse().map_err(|_| Error::new(Code::Usage, format!("invalid SOURCE_DATE_EPOCH: {value}")))?;
            Ok(gmtime(seconds.max(315_532_800)))
        }
        Err(_) => Ok((1980, 1, 1, 0, 0, 0)),
    }
}

struct Record {
    name: Vec<u8>,
    flags: u16,
    crc: u32,
    compressed: u64,
    size: u64,
    offset: u64,
    zip64: bool,
}

fn local_header(record: &Record, dostime: u16, dosdate: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(b"PK\x03\x04");
    let (version, sizes, extra) = if record.zip64 {
        let mut extra = Vec::new();
        extra.extend(1u16.to_le_bytes());
        extra.extend(16u16.to_le_bytes());
        extra.extend(record.size.to_le_bytes());
        extra.extend(record.compressed.to_le_bytes());
        (45u8, (0xffff_ffffu32, 0xffff_ffffu32), extra)
    } else {
        (20u8, (record.compressed as u32, record.size as u32), Vec::new())
    };
    out.extend([version, 0]);
    out.extend(record.flags.to_le_bytes());
    out.extend(8u16.to_le_bytes());
    out.extend(dostime.to_le_bytes());
    out.extend(dosdate.to_le_bytes());
    out.extend(record.crc.to_le_bytes());
    out.extend(sizes.0.to_le_bytes());
    out.extend(sizes.1.to_le_bytes());
    out.extend((record.name.len() as u16).to_le_bytes());
    out.extend((extra.len() as u16).to_le_bytes());
    out.extend(&record.name);
    out.extend(extra);
    out
}

/// Write entries in the given order; returns the sha256 of every entry's content.
pub fn write(path: &Path, entries: &[(String, Source)], time: (i64, u32, u32, u32, u32, u32)) -> Result<Vec<String>> {
    let (year, month, day, hour, minute, second) = time;
    if !(1980..=2107).contains(&year) {
        return Err(zip_error("ZIP does not support timestamps outside 1980-2107"));
    }
    let dosdate = ((((year - 1980) as u32) << 9) | (month << 5) | day) as u16;
    let dostime = ((hour << 11) | (minute << 5) | (second / 2)) as u16;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let mut records = Vec::new();
    let mut hashes = Vec::new();
    let mut position = 0u64;
    for (name, source) in entries {
        let zip64 = source.size()? >= 1 << 31;
        let flags = if name.is_ascii() { 0 } else { 0x800 };
        let mut record = Record { name: name.as_bytes().to_vec(), flags, crc: 0, compressed: 0, size: 0, offset: position, zip64 };
        let header = local_header(&record, dostime, dosdate);
        file.write_all(&header)?;
        let mut crc = Crc::new();
        let mut digest = Sha256::new();
        let mut size = 0u64;
        let mut encoder = DeflateEncoder::new(CountingWriter { inner: &mut file, count: 0 }, Compression::new(6));
        let mut feed = |chunk: &[u8], encoder: &mut DeflateEncoder<CountingWriter<&mut std::fs::File>>| -> Result<()> {
            crc.update(chunk);
            digest.update(chunk);
            size += chunk.len() as u64;
            encoder.write_all(chunk)?;
            Ok(())
        };
        match source {
            Source::Bytes(data) => feed(data, &mut encoder)?,
            Source::File(path) => {
                let mut reader = std::fs::File::open(path)?;
                let mut buffer = vec![0; 1 << 20];
                loop {
                    let count = reader.read(&mut buffer)?;
                    if count == 0 {
                        break;
                    }
                    feed(&buffer[..count], &mut encoder)?;
                }
            }
        }
        let compressed = encoder.finish()?.count;
        record.crc = crc.sum();
        record.size = size;
        record.compressed = compressed;
        if !zip64 && (size > ZIP64_LIMIT || compressed > ZIP64_LIMIT) {
            return Err(zip_error(format!("{name}: file size too large for ZIP")));
        }
        let end = position + header.len() as u64 + compressed;
        file.seek(SeekFrom::Start(position))?;
        file.write_all(&local_header(&record, dostime, dosdate))?;
        file.seek(SeekFrom::Start(end))?;
        position = end;
        hashes.push(digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect());
        records.push(record);
    }
    let mut central = Vec::new();
    for record in &records {
        let mut extra_values = Vec::new();
        let (mut size, mut compressed, mut offset) = (record.size as u32, record.compressed as u32, record.offset as u32);
        if record.size > ZIP64_LIMIT || record.compressed > ZIP64_LIMIT {
            extra_values.extend([record.size, record.compressed]);
            size = 0xffff_ffff;
            compressed = 0xffff_ffff;
        }
        if record.offset > ZIP64_LIMIT {
            extra_values.push(record.offset);
            offset = 0xffff_ffff;
        }
        let mut extra = Vec::new();
        let mut version = if record.zip64 { 45u8 } else { 20u8 };
        if !extra_values.is_empty() {
            extra.extend(1u16.to_le_bytes());
            extra.extend((8 * extra_values.len() as u16).to_le_bytes());
            for value in extra_values {
                extra.extend(value.to_le_bytes());
            }
            version = 45;
        }
        central.extend(b"PK\x01\x02");
        central.extend([version, 0, version, 0]);
        central.extend(record.flags.to_le_bytes());
        central.extend(8u16.to_le_bytes());
        central.extend(dostime.to_le_bytes());
        central.extend(dosdate.to_le_bytes());
        central.extend(record.crc.to_le_bytes());
        central.extend(compressed.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend((record.name.len() as u16).to_le_bytes());
        central.extend((extra.len() as u16).to_le_bytes());
        central.extend([0u8; 6]);
        // zipfile.open(info, "w") turns external_attr 0 into 0o600 << 16.
        central.extend((0o600u32 << 16).to_le_bytes());
        central.extend(offset.to_le_bytes());
        central.extend(&record.name);
        central.extend(extra);
    }
    let count = records.len() as u64;
    let (size, offset) = (central.len() as u64, position);
    file.write_all(&central)?;
    let mut end = Vec::new();
    if count > 0xffff || offset > ZIP64_LIMIT || size > ZIP64_LIMIT {
        end.extend(b"PK\x06\x06");
        end.extend(44u64.to_le_bytes());
        end.extend(45u16.to_le_bytes());
        end.extend(45u16.to_le_bytes());
        end.extend([0u8; 8]);
        for value in [count, count, size, offset] {
            end.extend(value.to_le_bytes());
        }
        end.extend(b"PK\x06\x07");
        end.extend(0u32.to_le_bytes());
        end.extend((offset + size).to_le_bytes());
        end.extend(1u32.to_le_bytes());
    }
    end.extend(b"PK\x05\x06");
    end.extend([0u8; 4]);
    let short = count.min(0xffff) as u16;
    end.extend(short.to_le_bytes());
    end.extend(short.to_le_bytes());
    end.extend((size.min(0xffff_ffff) as u32).to_le_bytes());
    end.extend((offset.min(0xffff_ffff) as u32).to_le_bytes());
    end.extend(0u16.to_le_bytes());
    file.write_all(&end)?;
    file.sync_all()?;
    Ok(hashes)
}

struct CountingWriter<W> {
    inner: W,
    count: u64,
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(data)?;
        self.count += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn u16_at(data: &[u8], at: usize) -> Result<u16> {
    data.get(at..at + 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]])).ok_or_else(|| zip_error("Truncated ZIP"))
}

fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    data.get(at..at + 4).map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap())).ok_or_else(|| zip_error("Truncated ZIP"))
}

fn u64_at(data: &[u8], at: usize) -> Result<u64> {
    data.get(at..at + 8).map(|bytes| u64::from_le_bytes(bytes.try_into().unwrap())).ok_or_else(|| zip_error("Truncated ZIP"))
}

/// (name, sha256) of every entry, after checking each CRC; for archives this writer made.
pub fn verify(path: &Path) -> Result<Vec<(String, String)>> {
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    let tail_size = length.min(1024);
    file.seek(SeekFrom::Start(length - tail_size))?;
    let mut tail = vec![0; tail_size as usize];
    file.read_exact(&mut tail)?;
    let at = tail.windows(4).rposition(|window| window == b"PK\x05\x06").ok_or_else(|| zip_error("ZIP end record missing"))?;
    let (mut count, mut size, mut offset) = (u16_at(&tail, at + 10)? as u64, u32_at(&tail, at + 12)? as u64, u32_at(&tail, at + 16)? as u64);
    if at >= 20 && &tail[at - 20..at - 16] == b"PK\x06\x07" {
        let record = u64_at(&tail, at - 12)?;
        let mut zip64 = vec![0; 56];
        file.seek(SeekFrom::Start(record))?;
        file.read_exact(&mut zip64)?;
        count = u64_at(&zip64, 32)?;
        size = u64_at(&zip64, 40)?;
        offset = u64_at(&zip64, 48)?;
    }
    let mut central = vec![0; size as usize];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut central)?;
    let mut results = Vec::new();
    let mut at = 0;
    for _ in 0..count {
        if central.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(zip_error("ZIP central directory damaged"));
        }
        let crc = u32_at(&central, at + 16)?;
        let mut compressed = u32_at(&central, at + 20)? as u64;
        let mut uncompressed = u32_at(&central, at + 24)? as u64;
        let name_length = u16_at(&central, at + 28)? as usize;
        let extra_length = u16_at(&central, at + 30)? as usize;
        let comment_length = u16_at(&central, at + 32)? as usize;
        let mut header = u32_at(&central, at + 42)? as u64;
        let name = String::from_utf8_lossy(central.get(at + 46..at + 46 + name_length).ok_or_else(|| zip_error("Truncated ZIP"))?).to_string();
        let extra = central.get(at + 46 + name_length..at + 46 + name_length + extra_length).ok_or_else(|| zip_error("Truncated ZIP"))?;
        if extra.len() >= 4 && u16_at(extra, 0)? == 1 {
            let mut field = 4;
            for value in [&mut uncompressed, &mut compressed, &mut header] {
                if *value == 0xffff_ffff {
                    *value = u64_at(extra, field)?;
                    field += 8;
                }
            }
        }
        at += 46 + name_length + extra_length + comment_length;
        let mut local = [0u8; 30];
        file.seek(SeekFrom::Start(header))?;
        file.read_exact(&mut local)?;
        let skip = 30 + u16_at(&local, 26)? as u64 + u16_at(&local, 28)? as u64;
        file.seek(SeekFrom::Start(header + skip))?;
        let mut decoder = flate2::read::DeflateDecoder::new((&mut file).take(compressed));
        let mut checksum = Crc::new();
        let mut digest = Sha256::new();
        let mut buffer = vec![0; 1 << 20];
        let mut total = 0u64;
        loop {
            let read = decoder.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            checksum.update(&buffer[..read]);
            digest.update(&buffer[..read]);
            total += read as u64;
        }
        if checksum.sum() != crc || total != uncompressed {
            return Err(zip_error(format!("ZIP checksum validation failed: {name}")));
        }
        results.push((name, digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect()));
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gmtime_matches_python() {
        assert_eq!(gmtime(315_532_800), (1980, 1, 1, 0, 0, 0));
        assert_eq!(gmtime(1_700_000_000), (2023, 11, 14, 22, 13, 20));
        assert_eq!(gmtime(951_782_400), (2000, 2, 29, 0, 0, 0));
    }

    #[test]
    fn round_trip() {
        let directory = crate::project::TempDir::new("lunetile-zip-test-").unwrap();
        let path = directory.path.join("a.zip");
        let entries = vec![("Top/a.txt".to_string(), Source::Bytes(b"hello hello hello".to_vec())), ("Top/한글.txt".to_string(), Source::Bytes(Vec::new()))];
        let hashes = write(&path, &entries, (1980, 1, 1, 0, 0, 0)).unwrap();
        let read = verify(&path).unwrap();
        assert_eq!(read.iter().map(|(_, hash)| hash.clone()).collect::<Vec<_>>(), hashes);
        assert_eq!(read[1].0, "Top/한글.txt");
    }
}
