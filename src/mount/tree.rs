//! The folder tree a mounted archive shows, built once from the manifest.

use std::collections::HashMap;

pub const ROOT: usize = 0;

pub enum Kind {
    Directory {
        children: Vec<usize>,
    },
    /// A file and the index of its archive entry.
    File {
        entry: usize,
        size: u64,
    },
}

pub struct Node {
    pub name: String,
    pub kind: Kind,
}

pub struct Tree {
    nodes: Vec<Node>,
    parents: Vec<usize>,
    /// Absolute volume paths such as "/docs/notes.txt", with "/" for the root.
    paths: HashMap<String, usize>,
    /// The same paths in lowercase, for Windows programs that change the case of a name. When two
    /// names differ only in case, the first one in the archive wins here; both stay reachable by
    /// their exact names.
    folded: HashMap<String, usize>,
    total: u64,
}

impl Tree {
    /// Build the tree from `(entry index, archive path, file size or None for a directory)`.
    ///
    /// Archive paths use "/" separators. Parent directories missing from the manifest are created.
    pub fn new<'a>(entries: impl IntoIterator<Item = (usize, &'a str, Option<u64>)>) -> Self {
        let mut tree = Self {
            nodes: vec![Node {
                name: String::new(),
                kind: Kind::Directory {
                    children: Vec::new(),
                },
            }],
            parents: vec![ROOT],
            paths: HashMap::from([("/".to_string(), ROOT)]),
            folded: HashMap::from([("/".to_string(), ROOT)]),
            total: 0,
        };
        for (entry, path, size) in entries {
            let mut parent = ROOT;
            let mut absolute = String::new();
            let names: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
            for (position, name) in names.iter().enumerate() {
                absolute.push('/');
                absolute.push_str(name);
                let last = position + 1 == names.len();
                if let Some(&existing) = tree.paths.get(&absolute) {
                    parent = existing;
                    continue;
                }
                let kind = match (last, size) {
                    (true, Some(size)) => {
                        tree.total += size;
                        Kind::File { entry, size }
                    }
                    _ => Kind::Directory {
                        children: Vec::new(),
                    },
                };
                let id = tree.nodes.len();
                tree.nodes.push(Node {
                    name: (*name).to_string(),
                    kind,
                });
                tree.parents.push(parent);
                if let Kind::Directory { children } = &mut tree.nodes[parent].kind {
                    children.push(id);
                }
                tree.paths.insert(absolute.clone(), id);
                tree.folded.entry(absolute.to_lowercase()).or_insert(id);
                parent = id;
            }
        }
        tree
    }

    pub fn lookup(&self, path: &str) -> Option<usize> {
        let trimmed = path.trim_end_matches('/');
        let key = if trimmed.is_empty() { "/" } else { trimmed };
        self.paths
            .get(key)
            .or_else(|| self.folded.get(&key.to_lowercase()))
            .copied()
    }

    /// The volume path of a node with the case stored in the archive.
    pub fn path(&self, id: usize) -> String {
        let mut names = Vec::new();
        let mut current = id;
        while current != ROOT {
            names.push(self.nodes[current].name.as_str());
            current = self.parents[current];
        }
        names.reverse();
        format!("/{}", names.join("/"))
    }

    #[cfg(any(target_os = "linux", all(target_os = "macos", feature = "macfuse")))]
    pub(super) fn parent(&self, id: usize) -> usize {
        self.parents[id]
    }

    #[cfg(any(target_os = "linux", all(target_os = "macos", feature = "macfuse")))]
    pub(super) fn exact_child(&self, parent: usize, name: &str) -> Option<usize> {
        let parent = self.path(parent);
        let path = format!("{}/{}", parent.trim_end_matches('/'), name);
        self.paths.get(&path).copied()
    }

    pub fn node(&self, id: usize) -> &Node {
        &self.nodes[id]
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.len() == 1
    }

    /// Sum of all file sizes, for the volume capacity.
    pub fn total(&self) -> u64 {
        self.total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_folders_files_and_missing_parents() {
        let tree = Tree::new([
            (0, "docs", None),
            (1, "docs/a.txt", Some(3)),
            (2, "deep/inner/b.bin", Some(5)),
            (3, "empty", None),
        ]);
        let docs = tree.lookup("/docs").unwrap();
        let Kind::Directory { children } = &tree.node(docs).kind else {
            panic!("docs is a folder");
        };
        assert_eq!(children.len(), 1);
        let a = tree.lookup("/docs/a.txt").unwrap();
        assert!(matches!(
            tree.node(a).kind,
            Kind::File { entry: 1, size: 3 }
        ));
        assert!(matches!(
            tree.node(tree.lookup("/deep/inner").unwrap()).kind,
            Kind::Directory { .. }
        ));
        assert!(tree.lookup("/deep/inner/b.bin").is_some());
        assert_eq!(tree.lookup("/"), Some(ROOT));
        assert_eq!(tree.lookup("/docs/"), Some(docs));
        assert!(tree.lookup("/missing").is_none());
        assert_eq!(tree.total(), 8);
        let Kind::Directory { children } = &tree.node(ROOT).kind else {
            panic!("the root is a folder");
        };
        assert_eq!(children.len(), 3);
    }

    #[test]
    fn names_resolve_in_any_case_and_exact_names_win() {
        let tree = Tree::new([
            (0, "Fotos", None),
            (1, "Fotos/Praia.JPG", Some(1)),
            (2, "Fotos/praia.jpg", Some(2)),
            (3, "Ação.txt", Some(3)),
        ]);
        let upper = tree.lookup("/Fotos/Praia.JPG").unwrap();
        let lower = tree.lookup("/Fotos/praia.jpg").unwrap();
        assert_ne!(upper, lower);
        assert_eq!(tree.lookup("/FOTOS/PRAIA.jpg"), Some(upper));
        assert_eq!(tree.lookup("/AÇÃO.TXT"), tree.lookup("/Ação.txt"));
        assert_eq!(
            tree.path(tree.lookup("/fotos/PRAIA.JPG").unwrap()),
            "/Fotos/Praia.JPG"
        );
        assert_eq!(tree.path(ROOT), "/");
    }

    #[test]
    fn a_single_file_archive_shows_its_file_at_the_root() {
        let tree = Tree::new([(0, "relatório.pdf", Some(10))]);
        assert!(matches!(
            tree.node(tree.lookup("/relatório.pdf").unwrap()).kind,
            Kind::File { entry: 0, .. }
        ));
    }
}
