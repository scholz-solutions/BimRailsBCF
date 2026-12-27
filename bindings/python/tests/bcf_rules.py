"""What is wrong in a document, found without the library.

`Rules` writes the document as XML in the simplest way, also if it is wrong, and lets the
official schemas decide. The other rules are only in the documentation of BCF
(<https://github.com/buildingSMART/BCF-XML/tree/release_3_0/Documentation> and the same
folder of the branch `release_2_1`), or follow from it, e.g. that two files of an archive
cannot have the same path.
"""

import inspect
import math
import re
import unicodedata
from collections.abc import Iterator
from datetime import UTC, datetime
from typing import Any

from bcf_schema import Schemas
from bcf_xml import EXTENSIONS, NUMBERS, XS, Files, is_blank, tidy
from bimrails_bcf import (
    BimSnippet,
    Bitmap,
    Camera,
    ClippingPlane,
    Coloring,
    Comment,
    Component,
    Direction,
    Document,
    DocumentFile,
    DocumentReference,
    Extensions,
    Line,
    ModelFile,
    OrthogonalCamera,
    PerspectiveCamera,
    Point,
    Project,
    Topic,
    Viewpoint,
    Visibility,
)
from lxml import etree

# The fields of each class in the order of the schemas, with `@` before attributes. The
# elements and attributes have the same names in another form.
CAMERA = "camera_view_point camera_direction camera_up_vector"
FIELDS: dict[type, str] = {
    Project: "@project_id name",
    Extensions: "topic_types topic_statuses priorities topic_labels users "
    "snippet_types stages",
    DocumentFile: "@guid filename description",
    Topic: "@guid @server_assigned_id @topic_type @topic_status reference_links title "
    "priority index labels creation_date creation_author modified_date modified_author "
    "due_date assigned_to stage description bim_snippet document_references "
    "related_topics",
    BimSnippet: "@snippet_type @is_external reference reference_schema",
    ModelFile: "@ifc_project @ifc_spatial_structure_element @is_external filename date "
    "reference",
    DocumentReference: "@guid document_guid url description",
    Comment: "@guid date author comment viewpoint_guid modified_date modified_author",
    Component: "@ifc_guid originating_system authoring_tool_id",
    Coloring: "@color components",
    OrthogonalCamera: f"{CAMERA} view_to_world_scale aspect_ratio",
    PerspectiveCamera: f"{CAMERA} field_of_view aspect_ratio",
    Point: "x y z",
    Direction: "x y z",
    Line: "start_point end_point",
    ClippingPlane: "location direction",
    Bitmap: "location normal up height",
}
# The elements of the lists in BCF 2.1 and 3.0.
LISTS = {
    "bitmaps": ("Bitmap", "Bitmaps/Bitmap"),
    "clipping_planes": ("ClippingPlanes/ClippingPlane",) * 2,
    "coloring": ("Coloring/Color",) * 2,
    "comments": ("Comment", "Topic/Comments/Comment"),
    "components": ("Component", "Components/Component"),
    "document_references": (
        "DocumentReference",
        "DocumentReferences/DocumentReference",
    ),
    "exceptions": ("Exceptions/Component",) * 2,
    "labels": ("Labels", "Labels/Label"),
    "lines": ("Lines/Line",) * 2,
    "model_files": ("Header/File", "Header/Files/File"),
    "reference_links": ("ReferenceLink", "ReferenceLinks/ReferenceLink"),
    "related_topics": ("RelatedTopic", "RelatedTopics/RelatedTopic"),
    "selection": ("Selection/Component",) * 2,
    "viewpoints": ("Viewpoints", "Topic/Viewpoints/ViewPoint"),
}
LISTS |= {
    field: (f"{above}/{below}",) * 2
    for field, (above, below) in zip(
        FIELDS[Extensions].split(), EXTENSIONS.values(), strict=True
    )
}
# The texts that BCF 2.1 requires, but that can be empty there.
EMPTY = {
    BimSnippet: {"snippet_type", "reference", "reference_schema"},
    Comment: {"author", "comment"},
    Project: {"project_id"},
    Topic: {"title", "creation_author"},
}
# These lead to another part of the document with the attribute `Guid` of an element.
LINKS = {"related_topics", "viewpoint_guid"}
# The fields with a name of its own.
NAMES = {"viewpoint_guid": "Viewpoint"}
HINTS = ["spaces_visible", "space_boundaries_visible", "openings_visible"]

# In these, the schemas of BCF 2.1 allow a comma by mistake.
CODES = {"@Color", "@IfcGuid", "@IfcProject", "@IfcSpatialStructureElement"}
GUID = r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}"
# The paths in an archive that BCF defines, besides the folders of the topics.
RESERVED = r"bcf\.version|project\.bcfp|extensions\.xml|documents\.xml|"
RESERVED += rf"documents/{GUID}(/.*)?|(.*/)?markup\.bcf"


def fields(kind: type) -> list[str]:
    """The names of the fields of a class of the model, in their order."""
    return [*inspect.signature(kind).parameters]


# The types of the values that are no parts of the model.
VALUES = str | bytes | bool | int | float | datetime


def is_empty(value: Any) -> bool:
    """Whether a value says nothing, so that it is missing in a file."""
    if value is None or isinstance(value, bool | int | float | datetime):
        return value is None
    if isinstance(value, str):
        return is_blank(value)
    if isinstance(value, bytes):
        return not value
    if isinstance(value, tuple):
        return all(map(is_empty, value))
    if isinstance(value, Camera):
        return is_empty(value.value)
    return all(is_empty(getattr(value, it)) for it in fields(type(value)))


def walk(value: Any, path: str = "") -> Iterator[tuple[str, Any, str, Any]]:
    """The parts in a part of a document, each with its path, field and value."""
    for field in fields(type(value)):
        own = getattr(value, field)
        inner = f"{path}.{field}".removeprefix(".")
        if isinstance(own, Camera):
            own = own.value
        is_list = isinstance(own, tuple)
        for number, it in enumerate(own if is_list else (own,)):
            place = f"{inner}[{number}]" if is_list else inner
            yield place, value, field, it
            if not isinstance(it, VALUES | None):
                yield from walk(it, place)


def image_type(data: bytes) -> str | None:
    """The type of an image by its first bytes. BCF only allows these two."""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    return "jpg" if data.startswith(b"\xff\xd8\xff") else None


def text_of(value: str | bool | float | datetime) -> str:
    """The text of a value in XML."""
    if isinstance(value, str):
        return value
    if isinstance(value, datetime):
        offset = value.utcoffset()
        # XML has no seconds in the difference to UTC.
        is_whole = offset is None or offset.total_seconds() % 60 == 0
        text = (value if is_whole else value.astimezone(UTC)).isoformat()
        text = re.sub(r"(\.\d+?)0+(?=[+-]|$)", r"\1", text)
        return text.replace("+00:00", "Z")
    if isinstance(value, float) and not math.isfinite(value):
        return str(value).upper().replace("NAN", "NaN")
    return str(value).lower()


def place_of(path: str) -> str:
    """The path of the object with a field."""
    return path.rpartition(".")[0]


def _name(field: str) -> str:
    """The name of the element or attribute of a field, e.g. `CreationDate`."""
    return NAMES.get(field, "".join(it.capitalize() for it in field.split("_")))


def _is_file_name(text: str) -> bool:
    is_wrong = any(it in "/\\:" or unicodedata.category(it) == "Cc" for it in text)
    return not is_wrong and bool(text.strip()) and text not in {".", ".."}


class Rules:
    """What is wrong in a document."""

    def __init__(self, document: Document, schemas: Schemas) -> None:
        self.document = document
        self.is_new = document.version == "3.0"
        # The files of the document, with other names than the library gives them.
        self.files: Files = {}
        # The paths of the fields with a wrong value.
        self.values: set[str] = set()
        # The paths of the objects that lack a field or have one that is not allowed.
        self.places: set[str] = set()
        # The paths of the fields that a person should look at although BCF allows them.
        self.hints: set[str] = set()
        # The path of the object that an element belongs to.
        self._objects: dict[etree._Element, str] = {}
        # The path of the field in an attribute, or in the text of an element.
        self._texts: dict[tuple[etree._Element, str], str] = {}

        self._write()
        for path, root in self.files.items():
            if not isinstance(root, bytes) and path != "extensions.xsd":
                self._check(schemas.root(document.version, str(root.tag)), root)
        self._compare_guids()

    def _check(self, declaration: Any, root: etree._Element) -> None:
        """Finds what the schema does not allow, which is more than the first error."""
        for error in declaration.iter_errors(root):
            attribute = re.match(r"attribute (\w+)=", error.reason)
            text = (error.elem, attribute[1] if attribute else "")
            if text in self._texts:
                self.values.add(self._texts[text])
            else:
                self.places.add(self._objects[error.elem])

    def _compare_guids(self) -> None:
        def known(parts: Any, path: str, repeated: set[str]) -> set[str]:
            found: set[str] = set()
            for number, it in enumerate(parts):
                guid = tidy("Guid", it.guid or "")
                if guid and guid in found:
                    repeated.add(f"{path}[{number}].guid")
                found.add(guid)
            return found

        known(self.document.topics, "topics", self.values)
        documents = known(self.document.documents, "documents", self.values)
        for number, topic in enumerate(self.document.topics):
            path = f"topics[{number}]"
            known(topic.comments, f"{path}.comments", self.hints)
            views = known(topic.viewpoints, f"{path}.viewpoints", self.hints)
            links = [
                ("comments", "viewpoint_guid", views),
                ("document_references", "document_guid", documents),
            ]
            for name, field, guids in links:
                for place, it in enumerate(getattr(topic, name)):
                    guid = getattr(it, field)
                    if not is_empty(guid) and tidy("Guid", guid) not in guids:
                        self.hints.add(f"{path}.{name}[{place}].{field}")

    def _root(self, tag: str, path: str) -> etree._Element:
        root = etree.Element(tag)
        self._objects[root] = path
        return root

    def _node(self, above: etree._Element, names: str, path: str) -> etree._Element:
        """A new element, inside others that are added if they are missing."""
        *outer, name = names.split("/")
        for it in outer:
            found = above.find(it)
            if found is None:
                found = etree.SubElement(above, it)
                self._objects[found] = path
            above = found
        node = etree.SubElement(above, name)
        self._objects[node] = path
        return node

    def _set(self, node: etree._Element, name: str, value: Any, path: str) -> None:
        """Sets the text of an element, or an attribute if the name starts with `@`."""
        text = text_of(value)
        try:
            etree.Element("a").text = text
        except ValueError:  # XML does not allow one of the characters
            self.values.add(path)
            text = "?"
        if isinstance(value, str):
            text = tidy(name if name == "@Color" else name.removeprefix("@"), text)
        # The schemas also allow `NaN` and `INF`, which no place in a model can have.
        is_number = name in NUMBERS and (self.is_new or name != "AspectRatio")
        is_finite = not is_number or math.isfinite(value)
        if (name in CODES and "," in text) or not is_finite:
            self.values.add(path)
        if name.startswith("@"):
            node.set(name[1:], text)
            self._texts[node, name[1:]] = path
        else:
            node.text = text
            self._texts[node, ""] = path

    def _add(self, above: etree._Element, value: Any, field: str, path: str) -> Any:
        """Adds a field to the element of its object, or nothing if it is empty.

        Returns the elements of a list, each with its value and its path.
        """
        own = getattr(value, field.removeprefix("@"))
        inner = f"{path}.{field.removeprefix('@')}".removeprefix(".")
        if is_empty(own):
            return []
        if field.startswith("@"):
            name = _name(field[1:])
            if name == "IsExternal" and not self.is_new:
                name = "isExternal"
            self._set(above, f"@{name}", own, inner)
            return []
        names = LISTS[field][self.is_new] if field in LISTS else _name(field)
        numbers = enumerate(own) if isinstance(own, tuple) else [(None, own)]
        added = []
        for number, it in numbers:
            if is_empty(it):
                continue
            place = inner if number is None else f"{inner}[{number}]"
            is_text = isinstance(it, str | bool | int | float | datetime)
            node = self._node(above, names, path)
            if field in LINKS:
                self._set(node, "@Guid", it, place)
            elif is_text:
                self._set(node, str(node.tag), it, place)
            else:
                self._objects[node] = place
                if type(it) in FIELDS:
                    self._fill(node, it, place)
            added.append((node, it, place))
        return added

    def _fill(self, node: etree._Element, value: Any, path: str) -> None:
        for field in FIELDS[type(value)].split():
            name = field.removeprefix("@")
            self._add(node, value, field, path)
            is_needed = name in EMPTY.get(type(value), set())
            if is_needed and is_empty(getattr(value, name)) and not self.is_new:
                if name != field:
                    node.set(_name(name), "")
                else:
                    self._node(node, _name(name), path)
                if name != "comment" or is_empty(value.viewpoint_guid):
                    self.hints.add(f"{path}.{name}")
        if isinstance(value, Comment) and self.is_new:
            # Only the documentation says that a comment has a text or a viewpoint.
            if is_empty(value.comment) and is_empty(value.viewpoint_guid):
                self.places.add(path)
        elif isinstance(value, DocumentReference):
            self._reference(node, value, path)

    def _reference(
        self, node: etree._Element, value: DocumentReference, path: str
    ) -> None:
        """A reference has either a document or an address, by the documentation."""
        has_guid, has_url = not is_empty(value.document_guid), not is_empty(value.url)
        if has_guid and has_url or self.is_new and not has_guid and not has_url:
            self.places.add(path)
        if self.is_new:
            return
        for child in node.xpath("DocumentGuid | Url"):
            text = child.text or ""
            if child.tag == "DocumentGuid":
                if not re.fullmatch(GUID, text):
                    self.values.add(f"{path}.document_guid")
                text = f"../Documents/{self.names.get(text, text)}"
            node.remove(child)
            if node.find("ReferencedDocument") is None:
                target = etree.Element("ReferencedDocument")
                target.text = text
                node.insert(0, target)
                self._objects[target] = path

    def _write(self) -> None:
        document = self.document
        self.files["bcf.version"] = etree.Element("Version", VersionId=document.version)
        extensions = self._root("Extensions", "extensions")
        self._fill(extensions, document.extensions, "extensions")
        if self.is_new:
            self.files["extensions.xml"] = extensions
        else:
            self.files["extensions.xsd"] = self._old_extensions(extensions)
        if not is_empty(document.project):
            root = self._root("ProjectInfo" if self.is_new else "ProjectExtension", "")
            self._add(root, document, "project", "")
            if not self.is_new:
                etree.SubElement(root, "ExtensionSchema")
            self.files["project.bcfp"] = root
        self._documents()
        for number, topic in enumerate(document.topics):
            if not is_empty(topic):
                self._topic(topic, f"topics[{number}]")
        guids = {tidy("Guid", it.guid or "") for it in document.topics} - {""}
        reserved = [RESERVED, *(f"{re.escape(it)}(/.*)?" for it in guids)]
        reserved += [] if self.is_new else [r"extensions\.xsd"]
        reserved += ["documents"] if document.documents else []
        self._others("", document.files, "files", "|".join(reserved))

    def _old_extensions(self, extensions: etree._Element) -> etree._Element:
        """The schema with the lists in BCF 2.1."""
        root = etree.Element(f"{{{XS}}}schema")
        for name, (above, below) in EXTENSIONS.items():
            simple = etree.SubElement(root, f"{{{XS}}}simpleType", name=name)
            for node in extensions.iterfind(f"{above}/{below}"):
                value = node.text or ""
                etree.SubElement(simple, f"{{{XS}}}enumeration", value=value)
        return root

    def _documents(self) -> None:
        root = self._root("DocumentInfo", "")
        # The path of each document by its GUID.
        self.names: dict[str, str] = {}
        for number, it in enumerate(self.document.documents):
            path = f"documents[{number}]"
            if is_empty(it):
                continue
            if is_empty(it.content):
                self.hints.add(f"{path}.content")
            node = self._node(root, "Documents/Document", path)
            self._fill(node, it, path)
            guid = name = node.get("Guid", "")
            if not self.is_new:
                self._old_document(guid, it, path)
                if not is_empty(it.filename):
                    name = f"{guid}/{(it.filename or '').strip()}"
            self.names[guid] = name
            self.files[f"Documents/{name}"] = it.content or b""
        if self.is_new and len(root):
            self.files["documents.xml"] = root

    def _old_document(self, guid: str, it: DocumentFile, path: str) -> None:
        """BCF 2.1 has no list of the documents that a schema could check."""
        if not guid or not is_empty(it.description):
            self.places.add(path)
        if guid and not re.fullmatch(GUID, guid):
            self.values.add(f"{path}.guid")
        if not is_empty(it.filename) and not _is_file_name((it.filename or "").strip()):
            self.values.add(f"{path}.filename")

    def _others(self, folder: str, files: Any, path: str, reserved: str) -> None:
        """The files that BCF has no field for."""
        known = set()
        paths = [(it.path or "").strip().lower() for it in files]
        for number, it in enumerate(files):
            own = (it.path or "").strip()
            is_folder = any(it.startswith(f"{own.lower()}/") for it in paths)
            if is_empty(it):
                continue
            if not own or re.fullmatch(reserved, own.lower(), re.DOTALL):
                self.places.add(f"{path}[{number}]")
            elif (
                own.lower() in known
                or is_folder
                or not all(map(_is_file_name, own.split("/")))
            ):
                self.values.add(f"{path}[{number}].path")
            known.add(own.lower())
            self.files.setdefault(folder + own, it.content or b"")

    def _topic(self, topic: Topic, path: str) -> None:
        # Its folder has the path as its name, because the GUID can be missing.
        markup = self._root("Markup", path)
        self._add(markup, topic, "model_files", path)
        self._fill(self._node(markup, "Topic", path), topic, path)
        self._add(markup, topic, "comments", path)
        for node, viewpoint, own in self._add(markup, topic, "viewpoints", path):
            self._viewpoint(node, viewpoint, path, own)
        self.files[f"{path}/markup.bcf"] = markup
        reserved = r"(.*/)?markup\.bcf|[^/]*\.bcfv"
        self._others(f"{path}/", topic.files, f"{path}.files", reserved)

    def _viewpoint(
        self, node: etree._Element, value: Viewpoint, folder: str, path: str
    ) -> None:
        self._add(node, value, "@guid", path)
        view = self._root("VisualizationInfo", path)
        self._view(view, value, folder, path)
        if len(view):
            self._add(view, value, "@guid", path)
            name = f"{path}.bcfv"
            self._node(node, "Viewpoint", path).text = name
            self.files[f"{folder}/{name}"] = view
        if value.snapshot:
            self._image(node, "Snapshot", value.snapshot, folder, f"{path}.snapshot")
            if image_type(value.snapshot) is None:
                self.hints.add(f"{path}.snapshot")
        self._add(node, value, "index", path)

    def _image(
        self, node: etree._Element, tag: str, data: bytes, folder: str, path: str
    ) -> None:
        """Adds an image to the folder of its topic, and an element with its name."""
        self._node(node, tag, place_of(path)).text = path
        self.files[f"{folder}/{path}"] = data

    def _view(
        self, view: etree._Element, value: Viewpoint, folder: str, path: str
    ) -> None:
        if not is_empty((value.selection, value.visibility, value.coloring)):
            node = self._node(view, "Components", path)
            visibility = None if is_empty(value.visibility) else value.visibility
            if not self.is_new:
                self._hints(node, visibility, path)
            self._add(node, value, "selection", path)
            if visibility or not self.is_new:
                self._visibility(node, visibility, f"{path}.visibility")
            self._add(node, value, "coloring", path)
        if value.camera is not None and not is_empty(value.camera):
            tag = f"{type(value.camera).__name__}Camera"
            camera = self._node(view, tag, f"{path}.camera")
            self._fill(camera, value.camera.value, f"{path}.camera")
        for field in ("lines", "clipping_planes"):
            self._add(view, value, field, path)
        for number, it in enumerate(value.bitmaps):
            if not is_empty(it):
                own = f"{path}.bitmaps[{number}]"
                names = LISTS["bitmaps"][self.is_new]
                self._bitmap(self._node(view, names, own), it, folder, own)

    def _hints(self, node: etree._Element, value: Visibility | None, path: str) -> None:
        if value and not all(is_empty(getattr(value, it)) for it in HINTS):
            hints = self._node(node, "ViewSetupHints", path)
            for it in HINTS:
                self._add(hints, value, f"@{it}", path)

    def _visibility(
        self, node: etree._Element, value: Visibility | None, path: str
    ) -> None:
        own = self._node(node, "Visibility", path)
        if value:
            self._add(own, value, "@default_visibility", path)
            if self.is_new:
                self._hints(own, value, path)
            self._add(own, value, "exceptions", path)

    def _bitmap(
        self, node: etree._Element, value: Bitmap, folder: str, path: str
    ) -> None:
        kind = image_type(value.image or b"")
        name = "Format" if self.is_new else "Bitmap"
        format_ = kind or "png"
        self._node(node, name, path).text = format_ if self.is_new else format_.upper()
        if value.image:
            self._image(node, "Reference", value.image, folder, f"{path}.image")
            if kind is None:
                self.values.add(f"{path}.image")
        self._fill(node, value, path)
