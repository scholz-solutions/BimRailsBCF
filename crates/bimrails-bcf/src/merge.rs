//! Putting two documents together.
//!
//! Topics, comments, the project and the extensions are merged field by field, by the tables of the
//! model. Of everything else, one of the two values counts as a whole.

use std::any::Any;

use crate::compare::{Difference, Place, compare, partners};
use crate::model::{Comment, Document, Extensions, Project, Topic, Viewpoint};
use crate::node::{Node, Path, guid};
use crate::rules::Holds;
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
    pub fn merge(&mut self, mut other: Self) -> Result<Vec<Difference>, Error> {
        if self.version != other.version {
            let reason = format!(
                "BCF {} instead of BCF {}, so one of the documents has to be converted first",
                other.version, self.version,
            );
            return Err(Error::new("version", reason));
        }
        let mut conflicts = Vec::new();
        let pair = Pair {
            path: &Path::Document,
            guid: None,
            is_other_newer: false,
        };
        merge_fields(self, &mut other, &pair, &mut conflicts);
        Ok(conflicts)
    }
}

/// Two parts that belong together, and where the result is.
#[derive(Clone, Copy)]
struct Pair<'a> {
    path: &'a Path<'a>,
    guid: Option<&'a str>,
    /// The other part was changed later, so its values count.
    is_other_newer: bool,
}

/// Merges two parts field by field. The result is in `ours`.
fn merge_fields(
    ours: &mut dyn Node,
    theirs: &mut dyn Node,
    pair: &Pair<'_>,
    conflicts: &mut Vec<Difference>,
) {
    let fields = ours.parts_mut().into_iter().zip(theirs.parts_mut());
    for ((member, ours), (_, theirs)) in fields {
        let partners = match member.holds {
            Holds::Many => partners(ours.values().into_iter(), theirs.values().into_iter()),
            _ => Vec::new(),
        };
        let path = &pair.path.of_member(member);
        ours.join(theirs, &partners, &mut |number, ours, theirs| {
            let path = &path.of_value(member, number);
            is_replaced(ours, theirs, &Pair { path, ..*pair }, conflicts)
        });
    }
}

/// Merges two values, or says whether the other one counts as a whole.
fn is_replaced(
    ours: &mut dyn Node,
    theirs: &mut dyn Node,
    pair: &Pair<'_>,
    conflicts: &mut Vec<Difference>,
) -> bool {
    if let Some(is_other_newer) = align(ours, theirs) {
        let guid = guid(ours).map(str::to_owned);
        let pair = &Pair {
            guid: guid.as_deref(),
            is_other_newer,
            ..*pair
        };
        merge_fields(ours, theirs, pair, conflicts);
        return false;
    }
    // Nobody may change a viewpoint that others have.
    let is_other_newer = pair.is_other_newer && !(ours as &dyn Any).is::<Viewpoint>();
    let (old, new) = if is_other_newer {
        (ours, theirs)
    } else {
        (theirs, ours)
    };
    let place = Place {
        old: pair.path,
        new: pair.path,
        guid: pair.guid,
    };
    compare(old, new, &place, conflicts);
    is_other_newer
}

/// Prepares two parts that are merged field by field: what does not follow the rule for the fields
/// becomes the same in both. Returns whether the other one was changed later, or nothing for parts
/// that count as a whole.
fn align(ours: &mut dyn Node, theirs: &mut dyn Node) -> Option<bool> {
    let (ours, theirs): (&mut dyn Any, &mut dyn Any) = (ours, theirs);
    if let Some(ours) = ours.downcast_mut::<Topic>() {
        let theirs = theirs.downcast_mut::<Topic>()?;
        theirs.guid.clone_from(&ours.guid);
        Some(align_changes(
            Change::of_topic(ours),
            Change::of_topic(theirs),
        ))
    } else if let Some(ours) = ours.downcast_mut::<Comment>() {
        let theirs = theirs.downcast_mut::<Comment>()?;
        theirs.guid.clone_from(&ours.guid);
        Some(align_changes(
            Change::of_comment(ours),
            Change::of_comment(theirs),
        ))
    } else if let Some(ours) = ours.downcast_ref::<Project>() {
        let ids = [ours, theirs.downcast_ref()?].map(|it| it.project_id.as_ref());
        let [own, other] = ids.map(|id| id.filter(|it| !it.is_blank()));
        // Two projects must not be mixed.
        (own.is_none() || other.is_none() || own == other).then_some(false)
    } else {
        ours.is::<Extensions>().then_some(false)
    }
}

/// The last change of a part.
struct Change<'a> {
    date: &'a mut Option<DateTime>,
    author: &'a mut Option<String>,
    created: Option<DateTime>,
}

impl<'a> Change<'a> {
    fn of_topic(topic: &'a mut Topic) -> Self {
        Self {
            date: &mut topic.modified_date,
            author: &mut topic.modified_author,
            created: topic.creation_date,
        }
    }

    fn of_comment(comment: &'a mut Comment) -> Self {
        Self {
            date: &mut comment.modified_date,
            author: &mut comment.modified_author,
            created: comment.date,
        }
    }
}

/// Gives both parts the date and author of the later change, which belong together. Returns whether
/// that is the one of `theirs`.
fn align_changes(ours: Change<'_>, theirs: Change<'_>) -> bool {
    let last = |it: &Change<'_>| it.date.or(it.created).map(DateTime::timestamp_nanos);
    let is_other_newer = last(&theirs) > last(&ours);
    let (mut later, mut earlier) = if is_other_newer {
        (theirs, ours)
    } else {
        (ours, theirs)
    };
    let is_told = |it: &Change<'_>| {
        it.date.is_some() || it.author.as_ref().is_some_and(|author| !author.is_blank())
    };
    if !is_told(&later) {
        (later, earlier) = (earlier, later);
    }
    if is_told(&later) {
        *earlier.date = *later.date;
        earlier.author.clone_from(later.author);
    }
    is_other_newer
}
