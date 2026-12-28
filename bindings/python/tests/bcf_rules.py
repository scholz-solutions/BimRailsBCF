"""What is wrong in a document, found without the library.

`broken` changes one element of a valid file, and the official schema decides whether this
is wrong. The rules of `by_documentation` are only in the documentation of BCF
(<https://github.com/buildingSMART/BCF-XML/tree/release_3_0/Documentation> and the same
folder of the branch `release_2_1`), or follow from it, e.g. that two files of an archive
cannot have the same path.
"""

import copy
import math
import re
import unicodedata
from typing import Any, NamedTuple, TypeAlias

from bcf_documents import joined, pack, to_bytes
from bcf_model import VALUES, at, example, image_type, is_empty, put, text_of, walk
from bcf_schema import Schemas
from bcf_xml import GUID, Files, content, tidy, xml_files
from bimrails_bcf import ArchiveFile, Document, Topic
from hypothesis import note
from hypothesis import strategies as st

UNKNOWN = "11111111-2222-4333-8444-555555555555"

# Texts around the limits of what is right, for elements and attributes with these names.
CODES = joined(["2O2Fr$t4X7Zf8NOew3FN"], ["r2", "r", "r23", "r-", " r2"])
NUMBERS = st.sampled_from(["0", "-1", "5e-324", "1e300", "NaN", "INF"])
ANGLES = st.sampled_from(["44.9", "45", "60", "60.1", "179.9", "180"]) | NUMBERS
LIMITS = {
    "Guid": joined(
        ["0b9c2f5e", "0b9c2f5g"],
        ["-3d0f-4c57-a6d5-", "3d0f4c57a6d5", "-3d0f4c57-a6d5-"],
        ["6a2a3a5f8c11", "6a2a3a5f8c1"],
    ),
    "Color": joined(["", "#"], ["FF", "ff", "FG"], ["0000", "00", "000000"]),
    "IfcGuid": CODES,
    "IfcProject": CODES,
    "IfcSpatialStructureElement": CODES,
    "AspectRatio": NUMBERS,
    "FieldOfView": ANGLES,
    "ViewToWorldScale": NUMBERS,
    "X": NUMBERS,
    "Height": NUMBERS,
}
# What only BCF 3.0 has, by the element that it is in.
NEW = {"Topic": "ServerAssignedId"}
NEW |= dict.fromkeys(["OrthogonalCamera", "PerspectiveCamera"], "AspectRatio")
# These are no fields of the model.
NO_FIELDS = {"ExtensionSchema", "Format", "Topic", "Visibility"}
# The type of an image and the name of a file, by the element that they are in.
OWN_NO_FIELDS = {
    "Bitmap": "Bitmap",
    "Viewpoints": "Viewpoint",
    "ViewPoint": "Viewpoint",
}

# The paths in an archive that BCF defines, besides the folders of the topics.
RESERVED = r"bcf\.version|project\.bcfp|extensions\.xml|documents\.xml|"
RESERVED += rf"documents/{GUID}(/.*)?|(.*/)?markup\.bcf"
# Paths that a file cannot have, or not everywhere.
PATHS = [None, "", ".", "../a.txt", "/a.txt", "a//b", "a/", "a\\b", "a\nb", " a.txt "]
PATHS += ["a.txt", "A.txt", "a.txt/b", "C:/a.txt", "sub", "documents"]
PATHS += ["bcf.version", "Extensions.XML", "extensions.xsd", "old/bcf.version"]
PATHS += ["markup.bcf", "old/Markup.bcf", "viewpoint.bcfv", "sub/viewpoint.bcfv"]
PATHS += [f"Documents/{UNKNOWN}", f"documents/{UNKNOWN}/a.txt"]
# The mistakes that a program can make in fields with these names.
MISTAKES: dict[str, list[Any]] = {
    "viewpoint_guid": [UNKNOWN],
    "document_guid": [UNKNOWN],
    "snapshot": [b"GIF89a"],
    "image": [b"GIF89a"],
    "filename": ["a/b.pdf", "C:a.pdf", "..", "a\tb.pdf", "\\", "0 ", "Markup.BCF"],
    "content": [b""],
}


class Mistakes(NamedTuple):
    """The paths of the fields of a document that are not as they should be."""

    # These prevent writing.
    wrong: set[str]
    # BCF allows these, but a person should look at them.
    odd: set[str]


# New texts of attributes and children by their names, or nothing to remove them.
Changes: TypeAlias = dict[str, str | None]


class _Place:
    """An element in a file of an archive, which can be changed again and again."""

    def __init__(self, version: str, files: Files, file: str, node: Any) -> None:
        self.version = version
        self.files = files
        self.file = file
        self.node = node
        self.original = copy.deepcopy(node)
        names = [*map(str, node.attrib), *(str(it.tag) for it in node)]
        others = {*NO_FIELDS, OWN_NO_FIELDS.get(node.tag)}
        self.names = [it for it in dict.fromkeys(names) if it not in others]

    def read(self, changes: Changes) -> Document:
        """The document with these changes to the original file."""
        self.node.attrib.clear()
        self.node.attrib.update(self.original.attrib)
        self.node[:] = copy.deepcopy(self.original)[:]
        for name, text in changes.items():
            found = self.node.findall(name)
            if text is None:
                self.node.attrib.pop(name, None)
                for it in found:
                    self.node.remove(it)
            elif found:
                found[0].clear()
                found[0].text = text
            else:
                self.node.set(name, text)
        return Document.from_bcf(pack(self.files))

    def is_valid(self, schemas: Schemas, changes: Changes) -> bool:
        """Whether the changed file is valid, or a file without its empty parts."""
        self.read(changes)
        removed, node = [], self.node
        while not (
            is_right := schemas.is_valid(self.version, to_bytes(self.files[self.file]))
        ):
            above = node.getparent()
            if above is None or content(node) is not None:
                break
            removed.append((above, above.index(node), node))
            above.remove(node)
            node = above
        for above, number, it in reversed(removed):
            above.insert(number, it)
        return is_right


def _first_change(old: Document, new: Document) -> str | None:
    """The path of the first field with another value."""
    values = {path: own for path, _, _, own in walk(new)}
    for path, _, _, own in walk(old):
        other = values.get(path)
        is_other = isinstance(own, VALUES) and own != other
        if is_empty(own) != is_empty(other) or is_other:
            return path
    return None


def _is_there(known: Document, document: Document, path: str) -> bool:
    """Whether the document still has the part around a field, after a change of one part."""
    above, _, field = path.rpartition(".")
    lists = [above[: it.start()] for it in re.finditer(r"\[", above)]
    if any(len(at(document, it) or ()) < len(at(known, it)) for it in lists):
        return False
    # Without a project, there is no file for it.
    part = at(document, above) if above else None
    if field == "camera" and part:
        # A viewpoint can also be only a picture.
        part = part.__replace__(guid=None, snapshot=None, index=None)
    return not is_empty(part)


def _add_change(
    schemas: Schemas, place: _Place, change: Changes, known: Document, found: Mistakes
) -> None:
    """Finds out which field one change belongs to, and whether it is wrong."""
    document = place.read(change)
    ((name, text),) = change.items()
    path = _first_change(known, document)
    if path is None:
        return
    value = at(document, path)
    if is_empty(value):
        # A list lacks all of its values.
        path = re.sub(r"\[\d+\]$", "", path)
        if place.is_valid(schemas, {name: None}):
            return
        is_text = isinstance(at(known, path), str)
        if not is_text or not place.is_valid(schemas, {name: ""}):
            found.wrong.add(path)
        elif name != "Comment":
            # Instead of a text, a comment can also have a viewpoint.
            found.odd.add(path)
    elif text or name == "Guid":
        # Without its GUID, a topic has the name of its folder.
        own = tidy("@Color" if name == "Color" else name, text_of(value))
        # The schemas also allow `NaN` and `INF`, which no place in a model can have.
        is_finite = not isinstance(value, float) or math.isfinite(value)
        if not is_finite or not place.is_valid(schemas, {name: own}):
            found.wrong.add(path)


@st.composite
def broken(
    draw: st.DrawFn, schemas: Schemas, version: str, files: Files
) -> tuple[Document, Mistakes]:
    """The document of a valid file after a change in one element, by the schema."""
    known = Document.from_bcf(pack(files))
    paths = [it for it in xml_files(files) if it != "bcf.version"]
    nodes = [(it, node) for it in paths for node in files[it].iter()]
    places: dict[tuple[str, str], list[_Place]] = {}
    for place in [_Place(version, files, *it) for it in nodes]:
        for name in place.names:
            # All points are alike.
            tag = "" if name in {"X", "Y", "Z"} else place.node.tag
            places.setdefault((tag, name), []).append(place)
    if not places:
        return known, Mistakes(set(), set())
    # The names come first. Otherwise, the many components would hide the rest.
    tag, name = draw(st.sampled_from(sorted(places)))
    place = draw(st.sampled_from(places[tag, name]))
    # Few rules depend on several fields, but these are harder to find.
    kinds = ["one", "others", "others"] + ["value"] * 3 * (name in LIMITS)
    kinds += ["new"] * 2 * (version == "2.1" and tag in NEW)
    changes: Changes
    match draw(st.sampled_from(kinds)):
        case "one":
            changes = {name: None}
        case "others":
            changes = {it: None for it in place.names if it != name}
        case "value":
            changes = {name: draw(LIMITS[name])}
        case _:
            changes = {NEW[tag]: "1"}

    # Each change alone, because one of them can remove the whole part.
    found = Mistakes(set(), set())
    for own, text in changes.items():
        _add_change(schemas, place, {own: text}, known, found)
    note(f"{tag}: {changes}")
    document = place.read(changes)
    return document, Mistakes(
        *({path for path in own if _is_there(known, document, path)} for own in found)
    )


def _is_file_name(text: str) -> bool:
    is_wrong = any(it in "/\\:" or unicodedata.category(it) == "Cc" for it in text)
    return not is_wrong and bool(text.strip()) and text not in {".", ".."}


def _wrong_paths(files: Any, path: str, reserved: str) -> set[str]:
    """The files that BCF has no field for and whose path is wrong."""
    wrong, known = set[str](), set[str]()
    paths = [(it.path or "").strip().lower() for it in files]
    for number, own in enumerate(paths):
        if is_empty(files[number]):
            continue
        is_folder = any(it.startswith(f"{own}/") for it in paths)
        is_right = own and all(map(_is_file_name, own.split("/")))
        is_used = own in known or is_folder or re.fullmatch(reserved, own, re.DOTALL)
        if not is_right or is_used:
            wrong.add(f"{path}[{number}].path")
        known.add(own)
    return wrong


def _guids(parts: Any) -> list[str]:
    return [tidy("Guid", it.guid or "") for it in parts]


def _repeated(parts: Any, path: str) -> set[str]:
    """The GUIDs that an earlier part has too."""
    own = _guids(parts)
    numbers = [at for at, it in enumerate(own) if it and it in own[:at]]
    return {f"{path}[{it}].guid" for it in numbers}


def _in_topic(topic: Topic, path: str, documents: list[str], is_new: bool) -> Mistakes:
    wrong = _wrong_paths(topic.files, f"{path}.files", r"(.*/)?markup\.bcf|[^/]*\.bcfv")
    odd = _repeated(topic.comments, f"{path}.comments")
    odd |= _repeated(topic.viewpoints, f"{path}.viewpoints")
    for place, _, field, own in walk(topic, path):
        if field in {"snapshot", "image"} and own and image_type(own) is None:
            (odd if field == "snapshot" else wrong).add(place)
    viewpoints = _guids(topic.viewpoints)
    for number, comment in enumerate(topic.comments):
        above = f"{path}.comments[{number}]"
        guid = comment.viewpoint_guid
        if is_empty(comment.comment) and is_empty(guid):
            (wrong if is_new else odd).add(f"{above}.comment")
        if not is_empty(guid) and tidy("Guid", guid or "") not in viewpoints:
            odd.add(f"{above}.viewpoint_guid")
    for number, it in enumerate(topic.document_references):
        above = f"{path}.document_references[{number}].document_guid"
        has_guid, has_url = not is_empty(it.document_guid), not is_empty(it.url)
        if (has_guid and has_url) or (is_new and not has_guid and not has_url):
            wrong.add(above)
        if has_guid and tidy("Guid", it.document_guid or "") not in documents:
            odd.add(above)
    return Mistakes(wrong, odd)


def by_documentation(document: Document) -> Mistakes:
    """What no schema says."""
    is_new = document.version == "3.0"
    wrong = _repeated(document.topics, "topics")
    wrong |= _repeated(document.documents, "documents")
    odd = set[str]()
    for number, it in enumerate(document.documents):
        odd |= {f"documents[{number}].content"} if is_empty(it.content) else set()
        # In BCF 2.1, the name is that of a file in the archive.
        name = (it.filename or "").strip()
        is_right = _is_file_name(name) and name.lower() != "markup.bcf"
        if not is_new and name and not is_right:
            wrong.add(f"documents[{number}].filename")
    for number, topic in enumerate(document.topics):
        documents = _guids(document.documents)
        found = _in_topic(topic, f"topics[{number}]", documents, is_new)
        wrong |= found.wrong
        odd |= found.odd
    folders = [it for it in _guids(document.topics) if it]
    reserved = [RESERVED, *(f"{re.escape(it)}(/.*)?" for it in folders)]
    reserved += [] if is_new else [r"extensions\.xsd"]
    reserved += ["documents"] if document.documents else []
    wrong |= _wrong_paths(document.files, "files", "|".join(reserved))
    return Mistakes(wrong, odd)


def _places(document: Document, known: Mistakes) -> dict[str, list[str]]:
    """The paths of the fields for each kind of mistake."""
    topics = range(len(document.topics))
    places = {"path": ["files", *(f"topics[{it}].files" for it in topics)]}
    for path, part, field, own in walk(document):
        if path in known.wrong | known.odd | {"version"}:
            continue
        kinds = [field] * (field in MISTAKES and not is_empty(own))
        if isinstance(own or example(type(part), field), str):
            kinds.append("blank" if is_empty(own) else "character")
        if path.endswith("[1].guid"):
            kinds.append("twin")
        for it in kinds:
            places.setdefault(it, []).append(path)
    return places


@st.composite
def mistaken(
    draw: st.DrawFn, document: Document, known: Mistakes
) -> tuple[Document, set[str]]:
    """The document after a mistake of a program, and the path of a forbidden character."""
    places = _places(document, known)
    # There are several mistakes for each of these.
    often = [it for it in places if it in MISTAKES or it == "path"]
    kind = draw(st.sampled_from(["nothing", *places, *often]))
    if kind == "nothing":
        return document, set()
    path = draw(st.sampled_from(places[kind]))
    match kind:
        case "path":
            guids = [it.guid for it in document.topics]
            names = [*PATHS, *(f"{it}{end}" for it in guids for end in ("", "/a.txt"))]
            paths = draw(st.lists(st.sampled_from(names), min_size=1, max_size=3))
            value: Any = [ArchiveFile(path=it, content=b"a") for it in paths]
        case "blank":
            value = " \n"
        case "character":
            forbidden = draw(st.sampled_from("\0\v\x1f\ufffe\uffff"))
            return put(document, path, f"{at(document, path)}{forbidden}a"), {path}
        case "twin":
            first = at(document, path.replace("[1].guid", "[0].guid")) or ""
            # Any other text is wrong for one more reason.
            value = first.upper() if re.fullmatch(GUID, first) else at(document, path)
        case _:
            value = draw(st.sampled_from(MISTAKES[kind]))
    return put(document, path, value), set()
