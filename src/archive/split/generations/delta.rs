use super::*;

const MAX_EDITS: usize = 4096;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Delta {
    pub previous_end: usize,
    folder: bool,
    dictionary: Option<String>,
    chunks: Table<Chunk>,
    groups: Table<Group>,
    locations: Table<(usize, usize)>,
    entries: Table<EntryEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    snapshots: Vec<Snapshot>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table<T> {
    len: usize,
    edits: Vec<(usize, T)>,
}

impl<T> Table<T> {
    fn between<S>(
        old: &[S],
        new: &[S],
        mut value: impl FnMut(Option<&S>, &S) -> Option<T>,
    ) -> Option<Self>
    where
        S: PartialEq,
    {
        let mut edits = Vec::new();
        for (id, entry) in new.iter().enumerate() {
            let prior = old.get(id);
            if prior != Some(entry) {
                if edits.len() == MAX_EDITS {
                    return None;
                }
                edits.push((id, value(prior, entry)?));
            }
        }
        Some(Self {
            len: new.len(),
            edits,
        })
    }

    fn apply<S>(
        self,
        table: &mut Vec<S>,
        max: usize,
        mut value: impl FnMut(Option<&S>, T) -> io::Result<S>,
    ) -> io::Result<()> {
        if self.len > max || self.edits.len() > MAX_EDITS {
            return Err(invalid("generation patch exceeds a table limit"));
        }
        table.truncate(self.len);
        let mut previous = None;
        for (id, edit) in self.edits {
            if id >= self.len || previous.is_some_and(|prior| prior >= id) || id > table.len() {
                return Err(invalid("invalid table patch index"));
            }
            previous = Some(id);
            let result = value(table.get(id), edit)?;
            if id == table.len() {
                table.push(result);
            } else {
                table[id] = result;
            }
        }
        if table.len() != self.len {
            return Err(invalid("incomplete table patch"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum EntryEdit {
    Replace(Entry),
    File {
        size: u64,
        hash: String,
        chunks: Table<usize>,
    },
}

impl EntryEdit {
    fn between(old: Option<&Entry>, new: &Entry) -> Option<Self> {
        if let Some(old) = old.filter(|old| old.path == new.path)
            && let (Some(old), Some(new)) = (&old.file, &new.file)
        {
            return Some(Self::File {
                size: new.size,
                hash: new.hash.clone(),
                chunks: Table::between(&old.chunks, &new.chunks, |_, chunk| Some(*chunk))?,
            });
        }
        Some(Self::Replace(new.clone()))
    }

    fn apply(self, old: Option<&Entry>) -> io::Result<Entry> {
        match self {
            Self::Replace(entry) => Ok(entry),
            Self::File { size, hash, chunks } => {
                let mut entry = old
                    .cloned()
                    .ok_or_else(|| invalid("generation file patch has no base"))?;
                let file = entry
                    .file
                    .as_mut()
                    .ok_or_else(|| invalid("generation file patch targets a directory"))?;
                chunks.apply(&mut file.chunks, MAX_REFS, |_, chunk| Ok(chunk))?;
                file.size = size;
                file.hash = hash;
                Ok(entry)
            }
        }
    }
}

impl Delta {
    pub(super) fn between(
        previous_end: usize,
        old: &Manifest,
        layout: &super::super::Layout,
        new: &Metadata,
    ) -> Option<Self> {
        let groups = &layout.generation.as_ref()?.groups;
        Some(Self {
            previous_end,
            folder: new.manifest.folder,
            dictionary: new.manifest.dictionary.clone(),
            chunks: Table::between(&old.chunks, &new.manifest.chunks, |_, chunk| {
                Some(chunk.clone())
            })?,
            groups: Table::between(groups, &new.groups, |_, group| Some(*group))?,
            locations: Table::between(&layout.location, &new.locations, |_, location| {
                Some(*location)
            })?,
            entries: Table::between(&old.entries, &new.manifest.entries, EntryEdit::between)?,
            snapshots: new.snapshots.clone(),
        })
    }

    pub(super) fn apply(self, metadata: &mut Metadata) -> io::Result<()> {
        metadata.snapshots = self.snapshots;
        metadata.manifest.folder = self.folder;
        metadata.manifest.dictionary = self.dictionary;
        self.chunks
            .apply(&mut metadata.manifest.chunks, MAX_CHUNKS, |_, chunk| {
                Ok(chunk)
            })?;
        self.groups
            .apply(&mut metadata.groups, MAX_CHUNKS, |_, group| Ok(group))?;
        self.locations
            .apply(&mut metadata.locations, MAX_CHUNKS, |_, location| {
                Ok(location)
            })?;
        self.entries
            .apply(&mut metadata.manifest.entries, MAX_ENTRIES, |old, edit| {
                edit.apply(old)
            })
    }
}
