//! Game.ini handling compatible with the Python tools: configparser parsing rules
//! (option names lowercased, '=' or ':' delimiters, full-line comments, indented
//! continuations) and its writer, saved as BOM-marked UTF-16LE with CRLF lines.
use crate::error::{Code, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Cp949,
    Cp932,
}

impl TextEncoding {
    pub fn parse(name: &str) -> Option<TextEncoding> {
        match name.to_ascii_uppercase().as_str() {
            "UTF-8" => Some(TextEncoding::Utf8),
            "CP949" => Some(TextEncoding::Cp949),
            "CP932" => Some(TextEncoding::Cp932),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Cp949 => "CP949",
            TextEncoding::Cp932 => "CP932",
        }
    }
    fn codec(self) -> &'static encoding_rs::Encoding {
        match self {
            TextEncoding::Utf8 => encoding_rs::UTF_8,
            TextEncoding::Cp949 => encoding_rs::EUC_KR,
            TextEncoding::Cp932 => encoding_rs::SHIFT_JIS,
        }
    }
    /// Strict decode; Err(offset of the first invalid byte).
    pub fn decode(self, bytes: &[u8]) -> std::result::Result<String, usize> {
        if self == TextEncoding::Utf8 {
            return std::str::from_utf8(bytes).map(str::to_string).map_err(|error| error.valid_up_to());
        }
        let mut decoder = self.codec().new_decoder_without_bom_handling();
        let mut out = String::with_capacity(bytes.len() * 2);
        let mut offset = 0;
        while offset < bytes.len() {
            out.reserve(bytes.len() * 2);
            let (result, read) = decoder.decode_to_string_without_replacement(&bytes[offset..], &mut out, true);
            match result {
                encoding_rs::DecoderResult::InputEmpty => break,
                encoding_rs::DecoderResult::OutputFull => offset += read,
                encoding_rs::DecoderResult::Malformed(bad, consumed) => {
                    return Err(offset + read - bad as usize - consumed as usize);
                }
            }
        }
        Ok(out)
    }
    /// Strict encode; Err(the first character the encoding cannot represent).
    pub fn encode(self, text: &str) -> std::result::Result<Vec<u8>, char> {
        if self == TextEncoding::Utf8 {
            return Ok(text.as_bytes().to_vec());
        }
        let mut encoder = self.codec().new_encoder();
        let mut out = Vec::with_capacity(text.len() * 2);
        let mut rest = text;
        loop {
            out.reserve(rest.len() * 2 + 16);
            let (result, read) = encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut out, true);
            match result {
                encoding_rs::EncoderResult::InputEmpty => return Ok(out),
                encoding_rs::EncoderResult::OutputFull => rest = &rest[read..],
                encoding_rs::EncoderResult::Unmappable(character) => return Err(character),
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ini {
    pub defaults: Vec<(String, String)>,
    pub sections: Vec<(String, Vec<(String, String)>)>,
}

fn parse_error(message: impl Into<String>) -> Error {
    Error::new(Code::InvalidData, message)
}

impl Ini {
    pub fn parse(text: &str) -> Result<Ini> {
        let mut ini = Ini::default();
        // (in DEFAULT?, section index, option index, indent of the option line)
        let mut current: Option<(bool, usize)> = None;
        let mut option: Option<(usize, usize)> = None;
        let mut pending_blank = 0usize;
        for (number, raw) in text.split('\n').enumerate() {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let stripped = line.trim();
            let indent = line.len() - line.trim_start().len();
            if stripped.starts_with('#') || stripped.starts_with(';') {
                continue;
            }
            if stripped.is_empty() {
                if option.is_some() {
                    pending_blank += 1;
                }
                continue;
            }
            if let (Some((default, section)), Some((index, option_indent))) = (current, option) {
                if indent > option_indent {
                    let values = if default { &mut ini.defaults } else { &mut ini.sections[section].1 };
                    let value = &mut values[index].1;
                    for _ in 0..pending_blank {
                        value.push('\n');
                    }
                    pending_blank = 0;
                    value.push('\n');
                    value.push_str(stripped);
                    continue;
                }
            }
            pending_blank = 0;
            if stripped.starts_with('[') && stripped.ends_with(']') {
                let name = &stripped[1..stripped.len() - 1];
                option = None;
                if name == "DEFAULT" {
                    current = Some((true, 0));
                    continue;
                }
                if ini.sections.iter().any(|(existing, _)| existing == name) {
                    return Err(parse_error(format!("Game.ini: duplicate section {name:?}")));
                }
                ini.sections.push((name.to_string(), Vec::new()));
                current = Some((false, ini.sections.len() - 1));
                continue;
            }
            let Some((default, section)) = current else {
                return Err(parse_error(format!("Game.ini line {}: missing section header", number + 1)));
            };
            let delimiter = stripped.find(['=', ':']).ok_or_else(|| parse_error(format!("Game.ini line {}: expected key=value", number + 1)))?;
            let key = stripped[..delimiter].trim().to_lowercase();
            let value = stripped[delimiter + 1..].trim().to_string();
            if key.is_empty() {
                return Err(parse_error(format!("Game.ini line {}: empty key", number + 1)));
            }
            let values = if default { &mut ini.defaults } else { &mut ini.sections[section].1 };
            if values.iter().any(|(existing, _)| *existing == key) {
                return Err(parse_error(format!("Game.ini: duplicate option {key:?}")));
            }
            values.push((key, value));
            option = Some((values.len() - 1, indent));
        }
        Ok(ini)
    }

    /// Case-insensitive section lookup, as the Python tools do with casefold().
    pub fn find_section(&self, name: &str) -> Vec<usize> {
        let wanted = name.to_lowercase();
        self.sections.iter().enumerate().filter(|(_, (section, _))| section.to_lowercase() == wanted).map(|(index, _)| index).collect()
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        let key = key.to_lowercase();
        let (_, values) = self.sections.iter().find(|(name, _)| name == section)?;
        values.iter().chain(self.defaults.iter()).find(|(name, _)| *name == key).map(|(_, value)| value.as_str())
    }

    /// First matching section by case-insensitive name.
    pub fn get_ci(&self, section: &str, key: &str) -> Option<&str> {
        let index = *self.find_section(section).first()?;
        self.get(&self.sections[index].0.clone(), key)
    }

    pub fn has_section(&self, name: &str) -> bool {
        self.sections.iter().any(|(section, _)| section == name)
    }

    pub fn add_section(&mut self, name: &str) {
        if !self.has_section(name) {
            self.sections.push((name.to_string(), Vec::new()));
        }
    }

    pub fn remove_section(&mut self, name: &str) -> Vec<(String, String)> {
        match self.sections.iter().position(|(section, _)| section == name) {
            Some(index) => self.sections.remove(index).1,
            None => Vec::new(),
        }
    }

    pub fn has_option(&self, section: &str, key: &str) -> bool {
        self.get(section, key).is_some()
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let key = key.to_lowercase();
        let Some((_, values)) = self.sections.iter_mut().find(|(name, _)| name == section) else { return };
        match values.iter_mut().find(|(name, _)| *name == key) {
            Some(slot) => slot.1 = value.to_string(),
            None => values.push((key, value.to_string())),
        }
    }

    /// ConfigParser.write(space_around_delimiters=False) text with '\n' lines.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let mut write = |name: &str, values: &[(String, String)]| {
            out.push_str(&format!("[{name}]\n"));
            for (key, value) in values {
                out.push_str(&format!("{key}={}\n", value.replace('\n', "\n\t")));
            }
            out.push('\n');
        };
        if !self.defaults.is_empty() {
            write("DEFAULT", &self.defaults);
        }
        for (name, values) in &self.sections {
            write(name, values);
        }
        out
    }

    /// BOM-marked UTF-16LE with CRLF lines, as Python's text-mode utf-16 writer produces on Windows.
    pub fn to_utf16(&self) -> Vec<u8> {
        let text = self.to_text().replace('\n', "\r\n");
        let mut out = vec![0xff, 0xfe];
        for unit in text.encode_utf16() {
            out.extend(unit.to_le_bytes());
        }
        out
    }
}

/// read_project_ini: BOM decides UTF-16/UTF-8; otherwise the explicit encoding or plain ASCII.
/// Returns the parsed INI and the encoding name the Python tools record.
pub fn read_project_ini(raw: &[u8], encoding: Option<TextEncoding>) -> Result<(Ini, &'static str)> {
    let (text, chosen) = if raw.starts_with(&[0xff, 0xfe]) || raw.starts_with(&[0xfe, 0xff]) {
        let little = raw[0] == 0xff;
        let body = &raw[2..];
        if !body.len().is_multiple_of(2) {
            return Err(Error::new(Code::Encoding, format!("Game.ini: invalid UTF-16 bytes at offset {}", body.len() - 1)));
        }
        let units: Vec<u16> = body.chunks(2).map(|pair| if little { u16::from_le_bytes([pair[0], pair[1]]) } else { u16::from_be_bytes([pair[0], pair[1]]) }).collect();
        let text = String::from_utf16(&units).map_err(|_| Error::new(Code::Encoding, "Game.ini: invalid UTF-16 bytes"))?;
        (text, "UTF-16")
    } else if let Some(body) = raw.strip_prefix(b"\xef\xbb\xbf") {
        let text = TextEncoding::Utf8.decode(body).map_err(|offset| Error::new(Code::Encoding, format!("Game.ini: invalid UTF-8-SIG bytes at offset {offset}")))?;
        (text, "UTF-8-SIG")
    } else if let Some(encoding) = encoding {
        let text = encoding.decode(raw).map_err(|offset| Error::new(Code::Encoding, format!("Game.ini: invalid {} bytes at offset {offset}", encoding.name())))?;
        (text, encoding.name())
    } else if raw.is_ascii() {
        (String::from_utf8(raw.to_vec()).expect("ASCII"), "ASCII")
    } else {
        return Err(Error::new(Code::Encoding, "Game.ini: non-ASCII text requires explicit --ini-encoding UTF-8, CP949 or CP932"));
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
    Ok((Ini::parse(&text)?, chosen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_like_configparser() {
        let ini = Ini::parse("; c\r\n[Game]\r\nLibrary=RGSS104E.dll\r\nScripts = Data\\Scripts.rxdata\r\nTitle: My Game\r\n\r\n[Other]\r\nA=1\r\n  continued\r\n").unwrap();
        assert_eq!(ini.get("Game", "library"), Some("RGSS104E.dll"));
        assert_eq!(ini.get("Game", "SCRIPTS"), Some("Data\\Scripts.rxdata"));
        assert_eq!(ini.get("Game", "title"), Some("My Game"));
        assert_eq!(ini.get("Other", "a"), Some("1\ncontinued"));
        assert_eq!(ini.find_section("game"), vec![0]);
        assert!(Ini::parse("[A]\n[A]\n").is_err());
        assert!(Ini::parse("[A]\nx=1\nX=2\n").is_err());
        assert!(Ini::parse("x=1\n").is_err());
    }

    #[test]
    fn writes_utf16_like_python() {
        let mut ini = Ini::parse("[Game]\nLibrary=RGSS104E.dll\nTitle=게임\n").unwrap();
        ini.set("Game", "Library", "Lunetile.dll");
        ini.add_section("RGSSXP");
        ini.set("RGSSXP", "DataEncoding", "UTF-8");
        assert_eq!(ini.to_text(), "[Game]\nlibrary=Lunetile.dll\ntitle=게임\n\n[RGSSXP]\ndataencoding=UTF-8\n\n");
        let bytes = ini.to_utf16();
        assert_eq!(&bytes[..6], &[0xff, 0xfe, b'[', 0, b'G', 0]);
        let (again, chosen) = read_project_ini(&bytes, None).unwrap();
        assert_eq!((again, chosen), (ini, "UTF-16"));
    }

    #[test]
    fn encodings_are_explicit() {
        let cp949 = TextEncoding::Cp949.encode("[Game]\nTitle=게임\n").unwrap();
        assert!(read_project_ini(&cp949, None).is_err());
        assert_eq!(read_project_ini(&cp949, Some(TextEncoding::Cp949)).unwrap().0.get("Game", "title"), Some("게임"));
        assert!(read_project_ini(&cp949, Some(TextEncoding::Utf8)).is_err());
        assert_eq!(TextEncoding::Cp949.decode(b"ok\xff"), Err(2));
        assert_eq!(TextEncoding::Cp949.encode("\u{1F600}"), Err('\u{1F600}'));
    }
}
