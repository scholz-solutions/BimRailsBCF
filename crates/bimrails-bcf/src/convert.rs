//! Conversion to another version of BCF.
//!
//! [`fit`] leaves out what the version does not have, and gives texts the form that it asks for, by
//! the annotations of the model. The only values with another meaning in each version are those of
//! the cameras and the default of the visibility.

use std::any::Any;

use crate::Number;
use crate::model::{Camera, Document, OrthogonalCamera, PerspectiveCamera, Version};
use crate::node::{Node, Path, filled, present};
use crate::notices::{Notice, NoticeKind};
use crate::rules::{Cx, holds, value};

/// The aspect ratio of a camera from BCF 2.1, by the documentation of BCF 3.0.
const ASPECT_RATIO: f64 = 1.0;

impl Document {
    /// Converts the document to another version and returns what this changed.
    ///
    /// - Values that BCF 2.1 does not have are left out: the numbers that a server gave the
    ///   topics, the descriptions of documents and the aspect ratios of cameras.
    /// - The angle of a camera is the vertical one in BCF 3.0 and the horizontal one in BCF 2.1.
    ///   It is calculated from the aspect ratio.
    /// - A camera from BCF 2.1 gets the aspect ratio 1.0, as the documentation of BCF 3.0
    ///   prescribes.
    /// - The name of a document loses the white space around it in BCF 2.1, where it is the name
    ///   of a file in the archive.
    ///
    /// Some content is only written differently in the other version. This is not reported. It
    /// includes a missing `default_visibility`, which means `false` in BCF 3.0 and nothing in BCF
    /// 2.1, so `false` is added there.
    ///
    /// No other values are made up. If the version requires more, e.g. the type and the status of
    /// a topic in BCF 3.0, or allows less, e.g. only angles from 45 to 60 degrees in BCF 2.1,
    /// [`notices`](Self::notices) says so, and the caller has to change the document.
    ///
    /// The paths of the returned notices are the same in the old and the new document.
    ///
    /// # Examples
    ///
    /// ```
    /// use bimrails_bcf::Document;
    /// use bimrails_bcf::model::{DocumentFile, Version};
    ///
    /// let mut document = Document::new(Version::V3_0);
    /// document.documents.push(DocumentFile {
    ///     description: Some("Ground floor".to_owned()),
    ///     ..DocumentFile::default()
    /// });
    /// let changes = document.convert(Version::V2_1);
    /// assert_eq!(
    ///     changes[0].to_string(),
    ///     "documents[0].description: left out, because BCF 2.1 does not have it",
    /// );
    /// assert_eq!(document.version, Version::V2_1);
    /// ```
    pub fn convert(&mut self, version: Version) -> Vec<Notice> {
        let mut changes = Vec::new();
        let old = self.version;
        let is_new = old != version;
        for (number, topic) in self.topics.iter_mut().enumerate() {
            let path = &Path::Field(&Path::Document, "topics");
            let path = &Path::Number(path, number);
            let path = &Path::Field(path, "viewpoints");
            for (number, viewpoint) in topic.viewpoints.iter_mut().enumerate() {
                let path = &Path::Number(path, number);
                let path = &Path::Field(path, "camera");
                match (version, &mut viewpoint.camera) {
                    (Version::V3_0, Some(camera)) if is_new => {
                        add_ratio(camera, path, &mut changes);
                    }
                    // A camera with an aspect ratio follows BCF 3.0, whatever version the document
                    // has.
                    (Version::V2_1, Some(Camera::Perspective(camera))) => {
                        widen(camera, path, &mut changes);
                    }
                    _ => {}
                }
                // BCF 2.1 does not say what applies without a value.
                if let Some(visibility) = &mut viewpoint.visibility
                    && !visibility.is_blank()
                    && is_new
                    && version == Version::V2_1
                {
                    visibility.default_visibility.get_or_insert(false);
                }
            }
        }
        self.version = version;
        fit(self, &Path::Document, (old, version), &mut changes);
        changes
    }
}

/// Adds the aspect ratio to a camera from BCF 2.1.
fn add_ratio(camera: &mut Camera, path: &Path<'_>, changes: &mut Vec<Notice>) {
    let (Camera::Perspective(PerspectiveCamera { aspect_ratio, .. })
    | Camera::Orthogonal(OrthogonalCamera { aspect_ratio, .. })) = camera;
    if aspect_ratio.is_none() {
        *aspect_ratio = Some(ASPECT_RATIO.into());
        let text = "1, which BCF 3.0 prescribes for cameras from older versions";
        let path = &Path::Field(path, "aspect_ratio");
        changes.push(change(path, NoticeKind::Added, text.to_owned()));
    }
}

/// Replaces the vertical angle of a camera from BCF 3.0 by the horizontal one.
fn widen(camera: &mut PerspectiveCamera, path: &Path<'_>, changes: &mut Vec<Notice>) {
    if let Some((old, new)) = horizontal(camera) {
        camera.field_of_view = Some(new);
        let path = &Path::Field(path, "field_of_view");
        let text = format!("{new} instead of {old}, because BCF 2.1 has the horizontal angle");
        changes.push(change(path, NoticeKind::Replaced, text));
    }
}

/// The vertical angle of a camera and the horizontal one, if they are different.
fn horizontal(camera: &PerspectiveCamera) -> Option<(Number, Number)> {
    let old = camera.field_of_view?;
    let vertical = old.get();
    let aspect_ratio = camera.aspect_ratio?.get();
    let is_right = vertical > 0.0 && vertical < 180.0 && aspect_ratio > 0.0;
    if !is_right || aspect_ratio.to_bits() == ASPECT_RATIO.to_bits() {
        return None;
    }
    let half = (vertical / 2.0).to_radians().tan() * aspect_ratio;
    Some((old, (half.atan().to_degrees() * 2.0).into()))
}

/// Leaves out the values that the new one of two versions does not have, and gives texts the form
/// that it asks for.
fn fit(
    node: &mut dyn Node,
    path: &Path<'_>,
    versions: (Version, Version),
    changes: &mut Vec<Notice>,
) {
    let (old, version) = versions;
    let fields = present(node);
    let cx = &Cx {
        version,
        fields: &fields,
    };
    let members = node.parts().into_iter();
    let members = members.map(|(member, slot)| (member, !filled(slot).is_empty()));
    let members: Vec<_> = members.collect();
    for ((member, is_filled), slot) in members.into_iter().zip(node.parts_mut()) {
        let path = &path.of_member(member);
        // Fields that exclude each other in every version stay.
        let is_missing = holds(member.forbidden, cx).is_some_and(|it| it.version.is_some());
        if is_missing {
            slot.clear();
            if is_filled {
                let text = format!("left out, because BCF {version} does not have it");
                changes.push(change(path, NoticeKind::LeftOut, text));
            }
            continue;
        }
        let before = value(
            member.format,
            &Cx {
                version: old,
                ..*cx
            },
        );
        let format = value(member.format, cx);
        for (number, value) in slot.values_mut().into_iter().enumerate() {
            let path = &path.of_value(member, number);
            fit(value, path, versions, changes);
            let value: &mut dyn Any = value;
            if let (Some(format), Some(text)) = (format, value.downcast_mut::<String>()) {
                // What the old version writes in another form too is no change.
                let own = before.map_or_else(|| text.clone(), |it| it.tidy(text));
                let new = format.tidy(&own);
                if new != own {
                    let reason = format!("the form that BCF {version} asks for");
                    let reason = format!("`{new}` instead of `{own}`, {reason}");
                    changes.push(change(path, NoticeKind::Replaced, reason));
                    *text = new;
                }
            }
        }
    }
}

fn change(path: &Path<'_>, kind: NoticeKind, text: String) -> Notice {
    Notice {
        path: path.to_string(),
        kind,
        prevents_writing: false,
        text,
    }
}
