//! Putting two documents together.
//!
//! Every type that is merged field by field has a function here. The compiler complains if one of
//! them lacks a field.

use std::mem;

use crate::compare::{Difference, Place, compare, partners};
use crate::model::{Comment, Document, Extensions, Project, Topic};
use crate::node::{Node, Path, Slot};
use crate::{DateTime, Error};

impl Document {
    /// Adds what another document has, and returns the conflicts.
    ///
    /// Use it if several people have worked on their own copy of a file. Topics, comments and
    /// other parts belong together if they have the same GUID, and files if they have the same
    /// path.
    ///
    /// - Parts, labels and other values that only one of the documents has are kept.
    /// - If a field has different values, that of the topic or comment which was changed last
    ///   counts. Otherwise, and for everything outside of topics, that of this document counts.
    /// - Viewpoints, BIM snippets, documents and files are not mixed: one of them counts as a
    ///   whole. For viewpoints, it is always that of this document, because nobody may change
    ///   one that others have.
    ///
    /// A conflict is a difference from the value that was left out to the one that counts. Its
    /// path is that in the merged document, except for the index of a value that was left out of
    /// a list. The new values of `modified_date` and `modified_author` are no conflicts.
    ///
    /// Nobody can tell from two documents whether a person has deleted something or never had
    /// it. It is therefore kept. Two files can both stay although an archive cannot contain both,
    /// e.g. `plans` and `plans/a.pdf`. [`notices`](Self::notices) reports this.
    ///
    /// # Errors
    ///
    /// If the documents have different versions. [`convert`](Self::convert) one of them first.
    ///
    /// # Examples
    ///
    /// ```
    /// use bimrails_bcf::{Document, Error};
    ///
    /// fn add_answer(document: &mut Document, answer: &[u8]) -> Result<(), Error> {
    ///     let mut answer = Document::from_bcf(answer)?;
    ///     answer.convert(document.version);
    ///     for conflict in document.merge(answer)? {
    ///         println!("{conflict}");
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub fn merge(&mut self, other: Self) -> Result<Vec<Difference>, Error> {
        if self.version != other.version {
            let reason = format!(
                "BCF {} instead of BCF {}, so one of the documents has to be converted first",
                other.version, self.version
            );
            return Err(Error::new("version", reason));
        }
        let mut merger = Merger::default();
        let ours = mem::replace(self, Self::new(other.version));
        *self = merger.document(ours, other);
        Ok(merger.conflicts)
    }
}

#[derive(Default)]
struct Merger {
    conflicts: Vec<Difference>,
}

/// Two parts that belong together, and where the result is.
struct Pair<'a> {
    path: &'a Path<'a>,
    guid: Option<&'a str>,
    /// The other part was changed later.
    is_other_newer: bool,
}

/// Merges the named fields of two parts: lists with `all`, and others with `one`.
macro_rules! merged {
    ($merger:ident.$merge:ident($ours:ident, $theirs:ident, $pair:ident).$field:ident) => {
        $merger.$merge(
            $ours.$field,
            $theirs.$field,
            &Pair {
                path: &Path::Field($pair.path, stringify!($field)),
                ..$pair
            },
        )
    };
}

impl Merger {
    fn document(&mut self, ours: Document, theirs: Document) -> Document {
        let pair = Pair {
            path: &Path::Document,
            guid: None,
            is_other_newer: false,
        };
        Document {
            version: ours.version,
            project: match (ours.project, theirs.project) {
                (Some(ours), Some(theirs)) => Some(self.project(ours, theirs)),
                (ours, theirs) => ours.or(theirs),
            },
            extensions: self.extensions(ours.extensions, theirs.extensions),
            topics: self.each(
                ours.topics,
                theirs.topics,
                &Path::Field(&Path::Document, "topics"),
                Self::topic,
            ),
            documents: merged!(self.all(ours, theirs, pair).documents),
            files: merged!(self.all(ours, theirs, pair).files),
        }
    }

    fn project(&mut self, ours: Project, theirs: Project) -> Project {
        let pair = Pair {
            path: &Path::Field(&Path::Document, "project"),
            guid: None,
            is_other_newer: false,
        };
        let ids = [&ours.project_id, &theirs.project_id];
        let [own, other] = ids.map(|id| id.as_ref().filter(|it| !it.is_blank()));
        if own.is_some() && other.is_some() && own != other {
            // These are two projects, whose fields must not be mixed.
            return self.better(ours, theirs, &pair);
        }
        Project {
            project_id: merged!(self.one(ours, theirs, pair).project_id),
            name: merged!(self.one(ours, theirs, pair).name),
        }
    }

    fn extensions(&mut self, ours: Extensions, theirs: Extensions) -> Extensions {
        let pair = Pair {
            path: &Path::Field(&Path::Document, "extensions"),
            guid: None,
            is_other_newer: false,
        };
        Extensions {
            topic_types: merged!(self.all(ours, theirs, pair).topic_types),
            topic_statuses: merged!(self.all(ours, theirs, pair).topic_statuses),
            priorities: merged!(self.all(ours, theirs, pair).priorities),
            topic_labels: merged!(self.all(ours, theirs, pair).topic_labels),
            users: merged!(self.all(ours, theirs, pair).users),
            snippet_types: merged!(self.all(ours, theirs, pair).snippet_types),
            stages: merged!(self.all(ours, theirs, pair).stages),
        }
    }

    fn topic(&mut self, ours: Topic, theirs: Topic, path: &Path<'_>) -> Topic {
        let last = |it: &Topic| changed(it.modified_date, it.creation_date);
        let is_other_newer = last(&theirs) > last(&ours);
        let guid = ours.guid.clone();
        let pair = Pair {
            path,
            guid: guid.as_deref(),
            is_other_newer,
        };
        let (modified_date, modified_author) = last_change(
            (ours.modified_date, ours.modified_author),
            (theirs.modified_date, theirs.modified_author),
            is_other_newer,
        );
        Topic {
            guid: ours.guid,
            server_assigned_id: merged!(self.one(ours, theirs, pair).server_assigned_id),
            topic_type: merged!(self.one(ours, theirs, pair).topic_type),
            topic_status: merged!(self.one(ours, theirs, pair).topic_status),
            reference_links: merged!(self.all(ours, theirs, pair).reference_links),
            title: merged!(self.one(ours, theirs, pair).title),
            priority: merged!(self.one(ours, theirs, pair).priority),
            index: merged!(self.one(ours, theirs, pair).index),
            labels: merged!(self.all(ours, theirs, pair).labels),
            creation_date: merged!(self.one(ours, theirs, pair).creation_date),
            creation_author: merged!(self.one(ours, theirs, pair).creation_author),
            modified_date,
            modified_author,
            due_date: merged!(self.one(ours, theirs, pair).due_date),
            assigned_to: merged!(self.one(ours, theirs, pair).assigned_to),
            stage: merged!(self.one(ours, theirs, pair).stage),
            description: merged!(self.one(ours, theirs, pair).description),
            bim_snippet: merged!(self.one(ours, theirs, pair).bim_snippet),
            model_files: merged!(self.all(ours, theirs, pair).model_files),
            document_references: merged!(self.all(ours, theirs, pair).document_references),
            related_topics: merged!(self.all(ours, theirs, pair).related_topics),
            comments: self.each(
                ours.comments,
                theirs.comments,
                &Path::Field(path, "comments"),
                Self::comment,
            ),
            viewpoints: self.all(
                ours.viewpoints,
                theirs.viewpoints,
                &Pair {
                    path: &Path::Field(path, "viewpoints"),
                    is_other_newer: false,
                    ..pair
                },
            ),
            files: merged!(self.all(ours, theirs, pair).files),
        }
    }

    fn comment(&mut self, ours: Comment, theirs: Comment, path: &Path<'_>) -> Comment {
        let last = |it: &Comment| changed(it.modified_date, it.date);
        let is_other_newer = last(&theirs) > last(&ours);
        let guid = ours.guid.clone();
        let pair = Pair {
            path,
            guid: guid.as_deref(),
            is_other_newer,
        };
        let (modified_date, modified_author) = last_change(
            (ours.modified_date, ours.modified_author),
            (theirs.modified_date, theirs.modified_author),
            is_other_newer,
        );
        Comment {
            guid: ours.guid,
            date: merged!(self.one(ours, theirs, pair).date),
            author: merged!(self.one(ours, theirs, pair).author),
            comment: merged!(self.one(ours, theirs, pair).comment),
            viewpoint_guid: merged!(self.one(ours, theirs, pair).viewpoint_guid),
            modified_date,
            modified_author,
        }
    }

    /// Takes one of two values, and reports what is different in the other one.
    fn one<T: Node>(&mut self, ours: Option<T>, theirs: Option<T>, pair: &Pair<'_>) -> Option<T> {
        let is_filled = |it: &T| !it.is_blank();
        match (ours.filter(is_filled), theirs.filter(is_filled)) {
            (Some(ours), Some(theirs)) => Some(self.better(ours, theirs, pair)),
            (ours, theirs) => ours.or(theirs),
        }
    }

    fn better<T: Node>(&mut self, ours: T, theirs: T, pair: &Pair<'_>) -> T {
        let (old, new) = if pair.is_other_newer {
            (ours, theirs)
        } else {
            (theirs, ours)
        };
        let place = Place {
            old: pair.path,
            new: pair.path,
            guid: pair.guid,
        };
        compare(&old, &new, &place, &mut self.conflicts);
        new
    }

    /// Joins two lists without mixing the fields of their values.
    fn all<T: Node>(&mut self, ours: Vec<T>, theirs: Vec<T>, pair: &Pair<'_>) -> Vec<T> {
        self.each(ours, theirs, pair.path, |merger, ours, theirs, path| {
            merger.better(ours, theirs, &Pair { path, ..*pair })
        })
    }

    /// Joins two lists. `merge` puts two values together that belong to each other.
    fn each<T: Node>(
        &mut self,
        ours: Vec<T>,
        theirs: Vec<T>,
        path: &Path<'_>,
        merge: impl Fn(&mut Self, T, T, &Path<'_>) -> T,
    ) -> Vec<T> {
        let partners = partners(ours.values().into_iter(), theirs.values().into_iter());
        let mut found: Vec<Option<T>> = ours.iter().map(|_| None).collect();
        let mut added = Vec::new();
        for (value, partner) in theirs.into_iter().zip(partners) {
            match partner {
                Some(at) => found[at] = Some(value),
                None => added.push(value),
            }
        }
        let pairs = ours.into_iter().zip(found).enumerate();
        let mut merged: Vec<T> = pairs
            .map(|(number, (ours, theirs))| match theirs {
                Some(theirs) => merge(self, ours, theirs, &Path::Number(path, number)),
                None => ours,
            })
            .collect();
        merged.append(&mut added);
        merged
    }
}

/// When a part was changed for the last time.
fn changed(modified: Option<DateTime>, created: Option<DateTime>) -> Option<i128> {
    modified.or(created).map(DateTime::timestamp_nanos)
}

type Change = (Option<DateTime>, Option<String>);

/// The date and author of the last change, which belong together.
fn last_change(ours: Change, theirs: Change, is_other_newer: bool) -> Change {
    let (first, second) = if is_other_newer {
        (theirs, ours)
    } else {
        (ours, theirs)
    };
    let (date, author) = &first;
    if date.is_none() && author.as_ref().is_none_or(Node::is_blank) {
        second
    } else {
        first
    }
}
