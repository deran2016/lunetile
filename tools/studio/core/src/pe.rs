//! PE32 launcher-contract checks without loading the DLL (port of scripts/inspect_runtime.py).
use crate::error::{invalid, Code, Error, Result};

pub struct Pe<'a> {
    data: &'a [u8],
    pub machine: u16,
    directories: usize,
    sections: Vec<(u32, u32, u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub ordinal: u32,
    pub forwarded: bool,
}

impl<'a> Pe<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Pe<'a>> {
        if data.get(..2) != Some(b"MZ") {
            return invalid("Not a PE image");
        }
        let mut pe = Pe { data, machine: 0, directories: 0, sections: Vec::new() };
        let header = pe.u32(0x3c)? as usize;
        if data.get(header..header + 4) != Some(b"PE\0\0") {
            return invalid("Invalid PE signature");
        }
        pe.machine = pe.u16(header + 4)?;
        let count = pe.u16(header + 6)? as usize;
        let size = pe.u16(header + 20)? as usize;
        let optional = header + 24;
        if pe.u16(optional)? != 0x10b {
            return invalid("Expected PE32 optional header");
        }
        pe.directories = optional + 96;
        for index in 0..count {
            let offset = optional + size + 40 * index;
            let virtual_size = pe.u32(offset + 8)?;
            let rva = pe.u32(offset + 12)?;
            let raw_size = pe.u32(offset + 16)?;
            let raw = pe.u32(offset + 20)?;
            pe.sections.push((rva, virtual_size.max(raw_size), raw, raw_size));
        }
        Ok(pe)
    }
    fn u16(&self, offset: usize) -> Result<u16> {
        match self.data.get(offset..offset + 2) {
            Some(bytes) => Ok(u16::from_le_bytes([bytes[0], bytes[1]])),
            None => invalid("Truncated PE image"),
        }
    }
    fn u32(&self, offset: usize) -> Result<u32> {
        match self.data.get(offset..offset + 4) {
            Some(bytes) => Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
            None => invalid("Truncated PE image"),
        }
    }
    fn offset(&self, rva: u32) -> Result<usize> {
        for &(base, size, raw, raw_size) in &self.sections {
            if base <= rva && (rva as u64) < base as u64 + size as u64 {
                if rva - base >= raw_size {
                    return invalid("RVA has no file bytes");
                }
                return Ok(raw as usize + (rva - base) as usize);
            }
        }
        invalid(format!("Unmapped RVA {rva:x}"))
    }
    fn text(&self, rva: u32) -> Result<String> {
        let start = self.offset(rva)?;
        let Some(end) = self.data.get(start..).and_then(|rest| rest.iter().position(|&byte| byte == 0)) else { return invalid("Unterminated PE string") };
        match std::str::from_utf8(&self.data[start..start + end]) {
            Ok(text) if text.is_ascii() => Ok(text.to_string()),
            _ => invalid("Non-ASCII PE name"),
        }
    }
    fn directory(&self, index: usize) -> Result<(u32, u32)> {
        Ok((self.u32(self.directories + 8 * index)?, self.u32(self.directories + 8 * index + 4)?))
    }
    pub fn exports(&self) -> Result<Vec<Export>> {
        let (base, size) = self.directory(0)?;
        if base == 0 {
            return Ok(Vec::new());
        }
        let offset = self.offset(base)?;
        let ordinal = self.u32(offset + 16)?;
        let functions = self.u32(offset + 20)?;
        let names = self.u32(offset + 24)?;
        let functions_rva = self.u32(offset + 28)?;
        let names_rva = self.u32(offset + 32)?;
        let ordinals_rva = self.u32(offset + 36)?;
        let mut result = Vec::new();
        for index in 0..names {
            let name = self.text(self.u32(self.offset(names_rva)? + 4 * index as usize)?)?;
            let slot = self.u16(self.offset(ordinals_rva)? + 2 * index as usize)? as u32;
            if slot >= functions {
                return invalid("Invalid export ordinal");
            }
            let address = self.u32(self.offset(functions_rva)? + 4 * slot as usize)?;
            result.push(Export { name, ordinal: ordinal.wrapping_add(slot), forwarded: base <= address && (address as u64) < base as u64 + size as u64 });
        }
        result.sort_by_key(|export| export.ordinal);
        Ok(result)
    }
    pub fn imports(&self) -> Result<Vec<String>> {
        let (rva, size) = self.directory(1)?;
        if rva == 0 {
            return Ok(Vec::new());
        }
        let offset = self.offset(rva)?;
        let mut result = Vec::new();
        for index in 0..(size / 20) as usize {
            let at = offset + 20 * index;
            let descriptor: Vec<u32> = (0..5).map(|field| self.u32(at + 4 * field)).collect::<Result<_>>()?;
            if descriptor.iter().all(|value| *value == 0) {
                return Ok(result);
            }
            result.push(self.text(descriptor[3])?);
        }
        invalid("Unterminated import table")
    }
}

/// Verify an x86 runtime DLL against an ABI description (src/runtime/abi.json).
pub fn inspect(data: &[u8], abi_json: &str) -> Result<()> {
    let runtime = |message: &str| Err(Error::new(Code::Runtime, message.to_string()));
    let abi: serde_json::Value = serde_json::from_str(abi_json).map_err(|error| Error::new(Code::InvalidData, error.to_string()))?;
    let pe = Pe::parse(data).map_err(|error| Error::new(Code::Runtime, error.message))?;
    if pe.machine != 0x14c {
        return runtime("DLL must be x86");
    }
    let exports = pe.exports().map_err(|error| Error::new(Code::Runtime, error.message))?;
    let imports = pe.imports().map_err(|error| Error::new(Code::Runtime, error.message))?;
    let expected = abi["exports"].as_array().cloned().unwrap_or_default();
    for item in expected {
        let name = item["name"].as_str().unwrap_or_default();
        let ordinal = item["ordinal"].as_u64().unwrap_or(u64::MAX);
        if !exports.iter().any(|export| export.name == name && export.ordinal as u64 == ordinal) {
            return runtime("Missing launcher export or incorrect ordinal");
        }
    }
    if exports.iter().any(|export| export.forwarded) {
        return runtime("Runtime cannot forward exports");
    }
    if imports.iter().any(|name| {
        let lower = name.to_ascii_lowercase();
        lower.contains("rgss") || lower.contains("ruby") || lower.contains("mkxp")
    }) {
        return runtime("Unexpected engine/Ruby DLL dependency");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_runtime_matches_abi() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let Ok(dll) = std::fs::read(root.join("build/runtime-native/bin/Release/Lunetile.dll")) else { return };
        let abi = std::fs::read_to_string(root.join("src/runtime/abi.json")).unwrap();
        inspect(&dll, &abi).unwrap();
        assert!(inspect(b"MZ not a pe", &abi).is_err());
        // Cut-off files are refused; none may read past its end.
        for length in (0..dll.len()).step_by(dll.len() / 400) {
            let _ = inspect(&dll[..length], &abi);
        }
        assert!(inspect(&dll[..dll.len() / 2], &abi).is_err());
        let exe = std::fs::read(root.join("template-xp/Game.exe")).unwrap();
        assert!(inspect(&exe, &abi).is_err());
    }
}
