use serde::{Deserialize, Serialize};

use super::{Manifest, invalid};

/// Classification is part of the format. Add rules only under a new policy ID.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(in crate::archive::split) enum Layer {
    Light,
    Standard,
    Critical,
}

impl Layer {
    pub const ALL: [Self; 3] = [Self::Light, Self::Standard, Self::Critical];

    pub fn repairs(self, source: usize) -> usize {
        let percent = match self {
            Self::Light => 3,
            Self::Standard => 10,
            Self::Critical => 20,
        };
        (source * percent).div_ceil(100) + 2
    }

    fn classify(path: &str) -> Self {
        let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
        if name.ends_with("-journal") || name.ends_with("-wal") {
            return Self::Critical;
        }
        match name.rsplit_once('.').map(|(_, extension)| extension) {
            Some(
                "db" | "db3" | "sqlite" | "sqlite3" | "sql" | "mdb" | "accdb" | "save" | "sav"
                | "srm" | "state" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt"
                | "ods" | "odp" | "pdf" | "txt" | "rtf" | "md" | "csv" | "tsv",
            ) => Self::Critical,
            Some(
                "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "mpg" | "mpeg" | "wmv" | "exe"
                | "msi" | "msix" | "apk" | "appx" | "dmg" | "iso",
            ) => Self::Light,
            _ => Self::Standard,
        }
    }
}

/// A shared chunk and every delta base inherit the strongest consumer's requirement.
pub(super) fn requirements(manifest: &Manifest) -> std::io::Result<Vec<Layer>> {
    let mut layers = vec![Layer::Light; manifest.chunks.len()];
    for entry in &manifest.entries {
        let Some(file) = &entry.file else { continue };
        let layer = Layer::classify(&entry.path);
        for &id in &file.chunks {
            let needed = layers
                .get_mut(id)
                .ok_or_else(|| invalid("unknown adaptive chunk"))?;
            *needed = (*needed).max(layer);
        }
    }
    for (id, chunk) in manifest.chunks.iter().enumerate().rev() {
        if let Some(base) = chunk.base {
            if base >= id {
                return Err(invalid("invalid adaptive delta base"));
            }
            layers[base] = layers[base].max(layers[id]);
        }
    }
    Ok(layers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::codec::Codec;
    use crate::archive::manifest::{ArchivedFile, Chunk, Entry};

    #[test]
    fn critical_requirement_reaches_every_delta_ancestor() -> std::io::Result<()> {
        let chunk = |base| Chunk {
            offset: 0,
            stored: 1,
            size: 1,
            codec: Codec::Id(0),
            hash: String::new(),
            base,
            payload_hash: None,
        };
        let file = |path: &str, id| Entry {
            path: path.to_owned(),
            file: Some(ArchivedFile {
                size: 1,
                hash: String::new(),
                chunks: vec![id],
            }),
        };
        let manifest = Manifest {
            folder: true,
            entries: vec![file("a.mp4", 0), file("b.pdf", 2), file("c.bin", 3)],
            chunks: vec![chunk(None), chunk(Some(0)), chunk(Some(1)), chunk(None)],
            dictionary: None,
            protection_groups: None,
            index: None,
        };
        assert_eq!(
            requirements(&manifest)?,
            [
                Layer::Critical,
                Layer::Critical,
                Layer::Critical,
                Layer::Standard,
            ]
        );
        Ok(())
    }
}
