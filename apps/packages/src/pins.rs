use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const FORMAT_HEADER: &str = "packages-pins-v1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VersionPin {
    pub source: String,
    pub package_id: String,
    pub version: String,
    pub reason: Option<String>,
}

#[derive(Debug)]
pub enum PinError {
    Io(io::Error),
    InvalidInput(String),
    InvalidData(String),
}

impl fmt::Display for PinError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::InvalidInput(message) => write!(formatter, "invalid pin: {message}"),
            Self::InvalidData(message) => write!(formatter, "invalid pin store: {message}"),
        }
    }
}

impl std::error::Error for PinError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PinError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Debug)]
pub struct PinStore {
    path: PathBuf,
    pins: BTreeMap<String, VersionPin>,
}

impl PinStore {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, PinError> {
        let path = path.into();
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    pins: BTreeMap::new(),
                });
            }
            Err(error) => return Err(PinError::Io(error)),
        };
        Self::parse(path, &contents)
    }

    fn parse(path: PathBuf, contents: &str) -> Result<Self, PinError> {
        let mut lines = contents.lines();
        if lines.next() != Some(FORMAT_HEADER) {
            return Err(PinError::InvalidData(
                "missing or unsupported format header".to_owned(),
            ));
        }
        let mut pins = BTreeMap::new();
        for (index, line) in lines.enumerate() {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() != 4 {
                return Err(PinError::InvalidData(format!(
                    "line {} has {} fields instead of 4",
                    index + 2,
                    fields.len()
                )));
            }
            let pin = VersionPin {
                source: decode(fields[0])?,
                package_id: decode(fields[1])?,
                version: decode(fields[2])?,
                reason: decode_reason(fields[3])?,
            };
            validate_pin(&pin)?;
            let key = key(&pin.source, &pin.package_id);
            if pins.insert(key, pin).is_some() {
                return Err(PinError::InvalidData(format!(
                    "duplicate pin on line {}",
                    index + 2
                )));
            }
        }
        Ok(Self { path, pins })
    }

    pub fn pin(
        &mut self,
        source: &str,
        package_id: &str,
        version: &str,
        reason: Option<String>,
    ) -> Result<(), PinError> {
        let pin = VersionPin {
            source: source.to_owned(),
            package_id: package_id.to_owned(),
            version: version.to_owned(),
            reason,
        };
        validate_pin(&pin)?;
        let key = key(source, package_id);
        let previous = self.pins.insert(key.clone(), pin);
        if let Err(error) = self.save() {
            match previous {
                Some(previous) => {
                    self.pins.insert(key, previous);
                }
                None => {
                    self.pins.remove(&key);
                }
            }
            return Err(error);
        }
        Ok(())
    }

    pub fn unpin(&mut self, source: &str, package_id: &str) -> Result<bool, PinError> {
        let key = key(source, package_id);
        let Some(previous) = self.pins.remove(&key) else {
            return Ok(false);
        };
        if let Err(error) = self.save() {
            self.pins.insert(key, previous);
            return Err(error);
        }
        Ok(true)
    }

    pub fn get(&self, source: &str, package_id: &str) -> Option<&VersionPin> {
        self.pins.get(&key(source, package_id))
    }

    pub fn is_pinned(&self, source: &str, package_id: &str) -> bool {
        self.get(source, package_id).is_some()
    }

    pub fn update_allowed(
        &self,
        source: &str,
        package_id: &str,
        current_version: &str,
        candidate_version: &str,
    ) -> bool {
        self.get(source, package_id)
            .is_none_or(|pin| pin.version != current_version || pin.version == candidate_version)
    }

    pub fn len(&self) -> usize {
        self.pins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
    }

    pub fn save(&self) -> Result<(), PinError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut contents = String::from(FORMAT_HEADER);
        for pin in self.pins.values() {
            contents.push('\n');
            contents.push_str(&encode(&pin.source));
            contents.push('\t');
            contents.push_str(&encode(&pin.package_id));
            contents.push('\t');
            contents.push_str(&encode(&pin.version));
            contents.push('\t');
            match &pin.reason {
                Some(reason) => {
                    contents.push('+');
                    contents.push_str(&encode(reason));
                }
                None => contents.push('-'),
            }
        }
        contents.push('\n');
        // Write aside, then rename over: a crash mid-write must not leave a
        // shortened pin list, since a lost pin lets an upgrade through.
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".tmp");
        let temp = self.path.with_file_name(name);
        let result = fs::File::create(&temp)
            .and_then(|mut file| {
                file.write_all(contents.as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&temp, &self.path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn key(source: &str, package_id: &str) -> String {
    format!("{source}\0{package_id}")
}

fn validate_pin(pin: &VersionPin) -> Result<(), PinError> {
    for (name, value) in [
        ("source", &pin.source),
        ("package ID", &pin.package_id),
        ("version", &pin.version),
    ] {
        if value.trim().is_empty() {
            return Err(PinError::InvalidInput(format!("{name} is required")));
        }
        if value.contains('\0') {
            return Err(PinError::InvalidInput(format!(
                "{name} contains a null character"
            )));
        }
    }
    Ok(())
}

fn encode(value: &str) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(value.len() * 2);
    for byte in value.as_bytes() {
        encoded.push(DIGITS[(byte >> 4) as usize] as char);
        encoded.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn decode(value: &str) -> Result<String, PinError> {
    if !value.len().is_multiple_of(2) {
        return Err(PinError::InvalidData(
            "hex field has an odd length".to_owned(),
        ));
    }
    let mut bytes = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().as_chunks::<2>().0 {
        let high = nibble(pair[0])?;
        let low = nibble(pair[1])?;
        bytes.push((high << 4) | low);
    }
    String::from_utf8(bytes).map_err(|_| PinError::InvalidData("hex field is not UTF-8".to_owned()))
}

fn nibble(value: u8) -> Result<u8, PinError> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        b'A'..=b'F' => Ok(value - b'A' + 10),
        _ => Err(PinError::InvalidData(
            "hex field contains a non-hex character".to_owned(),
        )),
    }
}

fn decode_reason(value: &str) -> Result<Option<String>, PinError> {
    match value.as_bytes() {
        b"-" => Ok(None),
        [b'+', rest @ ..] => {
            let rest = std::str::from_utf8(rest)
                .map_err(|_| PinError::InvalidData("reason is not UTF-8".to_owned()))?;
            decode(rest).map(Some)
        }
        _ => Err(PinError::InvalidData(
            "reason must be '-' or '+' followed by hex".to_owned(),
        )),
    }
}
