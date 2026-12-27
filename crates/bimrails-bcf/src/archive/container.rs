//! The files in a ZIP archive.

use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::{Data, Error};

/// How many bytes the files of an archive may have together. Real files stay far below this. A
/// small archive can contain so many that they would fill the memory.
const MAX_SIZE: u64 = 1 << 30;

/// The files of an archive that is read. Upper and lower case do not matter in their paths.
pub(super) struct Files {
    files: Vec<File>,
    /// The index of a file by its path in lower case.
    paths: BTreeMap<String, usize>,
}

struct File {
    path: String,
    data: Data,
    is_used: bool,
}

impl Files {
    pub(super) fn open(archive: &[u8]) -> Result<Self, Error> {
        let error = |reason: String| Error::new("BCF", reason);
        let mut archive = ZipArchive::new(Cursor::new(archive))
            .map_err(|it| error(format!("not a ZIP archive: {it}")))?;
        let mut own = Self {
            files: Vec::new(),
            paths: BTreeMap::new(),
        };
        let mut left = MAX_SIZE;
        for index in 0..archive.len() {
            let file = archive
                .by_index(index)
                .map_err(|it| error(it.to_string()))?;
            let name = file.name().map_err(|it| error(it.to_string()))?;
            let path = resolve("", &name);
            if file.is_dir() || path.is_empty() {
                continue;
            }
            let mut data = Vec::new();
            // The size that the archive states can be wrong.
            let read = file.take(left + 1).read_to_end(&mut data);
            read.map_err(|it| Error::new(&path, it.to_string()))?;
            let size = data.len() as u64;
            left = left
                .checked_sub(size)
                .ok_or_else(|| error("the files are too large".to_owned()))?;
            own.add(path, data.into());
        }
        Ok(own)
    }

    /// Adds a file. Of several whose paths only differ in upper and lower case, the first one
    /// counts. Of those with the same path, the `zip` crate only returns the last one.
    fn add(&mut self, path: String, data: Data) {
        let index = self.files.len();
        let own = *self.paths.entry(path.to_lowercase()).or_insert(index);
        if own == index {
            self.files.push(File {
                path,
                data,
                is_used: false,
            });
        }
    }

    /// The paths of all files, in the order of the archive.
    pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|file| file.path.as_str())
    }

    /// The files that nobody has asked for yet, with their paths.
    pub(super) fn rest(&self) -> impl Iterator<Item = (&str, &Data)> {
        let files = self.files.iter().filter(|file| !file.is_used);
        files.map(|file| (file.path.as_str(), &file.data))
    }

    /// The paths of those that are in a folder, at any depth.
    pub(super) fn rest_in(&self, folder: &str) -> Vec<String> {
        let mut folder = folder.to_lowercase();
        if !folder.is_empty() {
            folder.push('/');
        }
        // The paths are sorted, so those with the same start are next to each other.
        let paths = self.paths.range(folder.clone()..);
        let paths = paths.take_while(|(path, _)| path.starts_with(&folder));
        let mut own: Vec<_> = paths.map(|(_, index)| *index).collect();
        own.sort_unstable();
        let files = own.iter().filter_map(|index| self.files.get(*index));
        let files = files.filter(|file| !file.is_used);
        files.map(|file| file.path.clone()).collect()
    }

    /// Lets [`rest`](Self::rest) return a file although somebody has asked for it.
    pub(super) fn keep(&mut self, path: &str) {
        let index = self.paths.get(&path.to_lowercase());
        if let Some(file) = index.and_then(|index| self.files.get_mut(*index)) {
            file.is_used = false;
        }
    }

    /// Whether there is such a file and nobody has asked for it yet.
    pub(super) fn is_unused(&self, path: &str) -> bool {
        let index = self.paths.get(&path.to_lowercase());
        let file = index.and_then(|index| self.files.get(*index));
        file.is_some_and(|file| !file.is_used)
    }

    pub(super) fn contain(&self, path: &str) -> bool {
        self.paths.contains_key(&path.to_lowercase())
    }

    /// The content of a file.
    pub(super) fn get(&mut self, path: &str) -> Option<Data> {
        let index = *self.paths.get(&path.to_lowercase())?;
        let file = self.files.get_mut(index)?;
        file.is_used = true;
        Some(file.data.clone())
    }
}

/// The path that a reference in a file of `folder` leads to, e.g. `a.pdf` for `../a.pdf`. Some
/// programs write `\` instead of `/`.
pub(super) fn resolve(folder: &str, reference: &str) -> String {
    let mut names: Vec<_> = folder.split('/').filter(|name| !name.is_empty()).collect();
    for name in reference.trim().split(['/', '\\']) {
        match name {
            "" | "." => {}
            ".." => _ = names.pop(),
            name => names.push(name),
        }
    }
    names.join("/")
}

/// The path as it is called in `folder`. Returns none if it is not in the folder.
pub(super) fn inside<'p>(folder: &str, path: &'p str) -> Option<&'p str> {
    let names = folder.split('/').filter(|name| !name.is_empty());
    // The length of a name can be another one in lower case, so each name is compared.
    let mut own = path;
    for name in names {
        let (first, rest) = own.split_once('/')?;
        if first.to_lowercase() != name.to_lowercase() {
            return None;
        }
        own = rest;
    }
    Some(own)
}

/// The path without the last name.
pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// An archive that is written.
pub(super) struct Archive {
    archive: ZipWriter<Cursor<Vec<u8>>>,
    folders: HashSet<String>,
}

impl Archive {
    pub(super) fn new() -> Self {
        Self {
            archive: ZipWriter::new(Cursor::default()),
            folders: HashSet::new(),
        }
    }

    /// Adds a file, and before it the folders that it is in, as the documentation of BCF asks for.
    pub(super) fn add(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        // Always the same time, so that the same document results in the same bytes.
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);
        let error = |reason: String| Error::new(path, reason);
        for (end, _) in path.match_indices('/') {
            if self.folders.insert(path[..end].to_owned()) {
                let folder = self.archive.add_directory(&path[..end], options);
                folder.map_err(|it| error(it.to_string()))?;
            }
        }
        let file = self.archive.start_file(path, options);
        file.map_err(|it| error(it.to_string()))?;
        let written = self.archive.write_all(data);
        written.map_err(|it| error(it.to_string()))
    }

    pub(super) fn finish(self) -> Result<Vec<u8>, Error> {
        let archive = self.archive.finish();
        let archive = archive.map_err(|it| Error::new("BCF", it.to_string()))?;
        Ok(archive.into_inner())
    }
}
