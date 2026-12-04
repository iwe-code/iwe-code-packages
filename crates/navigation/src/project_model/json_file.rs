use serde_json::{Value, json, value::RawValue};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(super) fn text(path: &Path) -> io::Result<String> {
    let mut input = String::new();
    File::open(path)?
        .take(32 * 1024 * 1024 + 1)
        .read_to_string(&mut input)?;
    if input.len() > 32 * 1024 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(input)
}

pub(super) fn read(path: &Path) -> io::Result<Value> {
    Ok(serde_json::from_str(&text(path)?)?)
}

/// Each raw value borrows the original file. Keep offsets for minified and Unicode lockfiles.
pub(super) struct Lock<'a> {
    pub fields: BTreeMap<&'a str, &'a RawValue>,
    path: PathBuf,
    text: &'a str,
    lines: Vec<usize>,
}
impl<'a> Lock<'a> {
    pub(super) fn new(path: PathBuf, text: &'a str) -> io::Result<Self> {
        let fields = serde_json::from_str(text)?;
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Ok(Self {
            fields,
            path,
            text,
            lines,
        })
    }
    pub(super) fn target(&self, value: &RawValue) -> Value {
        let offset = value.get().as_ptr() as usize - self.text.as_ptr() as usize;
        let line = self.lines.partition_point(|start| *start <= offset) - 1;
        let character = self.text[self.lines[line]..offset].encode_utf16().count();
        json!({"path":self.path,"line":line,"character":character})
    }
}
