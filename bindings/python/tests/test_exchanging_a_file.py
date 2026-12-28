"""A file comes from a partner or goes to one. README.md explains each test."""

import base64
import copy
import io
import json
import math
import re
import zipfile
from collections import Counter
from collections.abc import Iterator
from datetime import datetime
from typing import Any

import pytest
from bcf_documents import VERSIONS, documents, pack, to_bytes
from bcf_model import VALUES, changed, image_type, is_empty, rebuilt, text_of, walk
from bcf_schema import Schemas
from bcf_variants import TEXTS, Writer, meaning
from bcf_xml import (
    contents,
    raw_files,
    tidy,
    unpack,
    upgrade,
    xml_files,
)
from bimrails_bcf import (
    Comment,
    Document,
    DocumentFile,
    DocumentReference,
    Error,
    Extensions,
    ModelFile,
    OrthogonalCamera,
    PerspectiveCamera,
    Project,
    Topic,
    Viewpoint,
    Visibility,
    edit,
    find_all,
)
from hypothesis import given, note, settings
from hypothesis import strategies as st
from lxml import etree

GUID = "0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11"

# The fields that only BCF 3.0 has.
ONLY_NEW = {(Topic, "server_assigned_id"), (DocumentFile, "description")}
ONLY_NEW |= {(OrthogonalCamera, "aspect_ratio"), (PerspectiveCamera, "aspect_ratio")}
# The truth values of a visibility.
HINTS = ["default_visibility", "spaces_visible"]
HINTS += ["space_boundaries_visible", "openings_visible"]
# The parts whose values can have another meaning in BCF 2.1.
SPECIAL_KINDS = [PerspectiveCamera, Visibility, DocumentFile, Topic]
# What is an error inside of an element.
WRONG_XML = [
    "&unknown;",
    "&#0;",
    '<a b="1" b="2"/>',
    "<a b=1/>",
    "</a>",
    # A limit of the library, because Python cannot catch a stack overflow.
    "<a>" * 100 + "</a>" * 100,
]


@pytest.mark.parametrize("version", VERSIONS)
@given(data=st.data())
def test_nothing_in_a_file_is_lost(schemas: Schemas, version: str, data: st.DataObject):
    files = data.draw(documents(schemas, version))
    document = Document.from_bcf(pack(files))
    # Programs do not always follow the schemas.
    archive = Writer(data, copy.deepcopy(files), version).archive()
    note(raw_files(archive))
    assert Document.from_bcf(archive) == document

    saved = document.to_bcf()
    assert Document.from_bcf(saved) == document
    written = unpack(saved)
    assert contents(written) == contents(upgrade(files) if version == "2.0" else files)
    for path, xml in raw_files(saved).items():
        if not isinstance(written[path], bytes):
            assert xml == etree.tostring(written[path], method="c14n")
    for path in xml_files(written):
        assert schemas.is_valid(document.version, to_bytes(written[path]))
    with zipfile.ZipFile(io.BytesIO(saved)) as file:
        # Some programs look for the folders of the topics.
        names = file.namelist()
    for topic in document.topics:
        assert f"{topic.guid}/" in names
        if document.version == "2.1":
            # Some programs only read a viewpoint with this name.
            markup = written[f"{topic.guid}/markup.bcf"]
            views = markup.xpath("Viewpoints/Viewpoint/text()")
            assert views[:1] in ([], ["viewpoint.bcfv"])


# Each case is only a few texts, and there are many ways to write a date.
@settings(max_examples=5 * settings().max_examples)
@given(data=st.data())
def test_values_without_a_meaning_count_as_missing(data: st.DataObject):
    texts = {it: data.draw(TEXTS[it]) for it in TEXTS}
    file = etree.Element("File", IsExternal=texts["IsExternal"])
    etree.SubElement(file, "Date").text = texts["Date"]
    markup = etree.Element("Markup")
    etree.SubElement(etree.SubElement(markup, "Header"), "Files").append(file)
    topic = etree.SubElement(markup, "Topic", Guid=GUID)
    etree.SubElement(topic, "Title").text = "a"
    etree.SubElement(topic, "Index").text = texts["Index"]
    views = etree.SubElement(topic, "Viewpoints")
    view = etree.SubElement(views, "ViewPoint", Guid=GUID)
    etree.SubElement(view, "Viewpoint").text = "a.bcfv"
    root = etree.Element("VisualizationInfo", Guid=GUID)
    bitmap = etree.SubElement(etree.SubElement(root, "Bitmaps"), "Bitmap")
    etree.SubElement(bitmap, "Height").text = texts["Height"]
    version = etree.Element("Version", VersionId="3.0")
    folder = {"markup.bcf": markup, "a.bcfv": root}
    files = {f"{GUID}/{name}": it for name, it in folder.items()}
    document = Document.from_bcf(pack({"bcf.version": version} | files))

    found = {it: None for it in TEXTS} | {
        path.rpartition(".")[2].title().replace("_", ""): text_of(value)
        for path, _, field, value in walk(document)
        if field in {"date", "index", "height", "is_external"} and value is not None
    }
    note(found)
    for name, text in texts.items():
        own = found[name]
        # A `datetime` has six digits after the point, and `repr` has all of the file.
        assert (None if own is None else _short(tidy(name, own))) == (
            None if meaning(name, text) is None else _short(meaning(name, text) or "")
        ), text


def _short(text: str) -> str:
    """The text of a date with only the digits that Python knows."""
    date, _, fraction = text.partition(" ")
    return f"{date} {fraction[:6]}".strip()


def _damaged(data: st.DataObject, source: bytes, new: list[bytes]) -> bytes:
    start = data.draw(st.integers(0, len(source) - 1))
    end = start + data.draw(st.integers(0, 20))
    return source[:start] + data.draw(st.sampled_from(new)) + source[end:]


@given(data=st.data())
def test_a_damaged_file_does_no_harm(schemas: Schemas, data: st.DataObject):
    version = data.draw(st.sampled_from(VERSIONS))
    files = data.draw(documents(schemas, version))
    archive = pack(files)
    end = data.draw(st.integers(0, len(archive) - 1))
    other = data.draw(st.sampled_from(["1.0", "2.2", "3.1", "4.0", "a"]))
    changed = {"bcf.version": etree.Element("Version", VersionId=other)}
    for wrong, message in [
        (archive[:end], ": "),
        (data.draw(st.binary(max_size=40)), ": "),
        (pack({"readme.txt": b"a"}), "^BCF: "),
        (pack(files | changed), f"^bcf.version: BCF `{other}`"),
    ]:
        with pytest.raises(Error, match=message):
            Document.from_bcf(wrong)

    # The version can also be told from the other files.
    paths = [it for it in xml_files(files) if it != "bcf.version"]
    if not paths:
        return
    path = data.draw(st.sampled_from(paths))
    xml = etree.tostring(files[path], method="c14n")
    ends = [it.start() for it in re.finditer(b"</", xml)]
    end = data.draw(st.sampled_from(ends))
    wrong = data.draw(st.sampled_from(WRONG_XML)).encode()
    for damaged in [xml[: end + 1], xml[:end] + wrong + xml[end:]]:
        # The errors of the XML parser are passed on, with the name of the file.
        with pytest.raises(Error, match=f"^{re.escape(path)}(, line \\d+)?: "):
            Document.from_bcf(pack(files | {path: damaged}))
    if path.endswith(("/markup.bcf", ".bcfv")):
        with pytest.raises(Error, match=f"^{re.escape(path)}: "):
            Document.from_bcf(pack(files | {path: b"<a>%b</a>" % xml}))

    # Any other damage is an error, or the rest is read and can be saved.
    if data.draw(st.booleans()):
        new = [b"", b"<", b">", b"&", b'"', b"\xff", b"9" * 40]
        archive = pack(files | {path: _damaged(data, xml, new)})
    else:
        archive = _damaged(data, archive, [b"", b"\0", b"\xff" * 4, b"PK"])
    try:
        document = Document.from_bcf(archive)
        written = document.to_bcf()
    except Error:
        return
    assert Document.from_bcf(written).to_bcf() == written


def _change(part: Any, field: str, own: Any, new: Any) -> str | None:
    """Checks a value from BCF 3.0 in BCF 2.1. Returns the kind of the notice about it."""
    if (type(part), field) in ONLY_NEW:
        assert new is None
        return None if is_empty(own) else "left out"
    if own is None and field in HINTS:
        # Only BCF 3.0 says what applies without a value.
        assert new is (None if is_empty(part) else False)
        return None
    same = own
    if isinstance(part, DocumentFile) and field == "filename" and own:
        # It becomes the name of a file.
        same = own.strip()
    elif (
        field == "field_of_view"
        and part.aspect_ratio not in {1, None}
        and part.aspect_ratio > 0
        and 0 < (own or 0) < 180
    ):
        # The angle is that between the left and the right end of the same picture.
        height = 2 * math.tan(math.radians(own) / 2)
        width = 2 * math.tan(math.radians(new) / 2)
        # As angles, because a ratio can be too small or too large for the calculation.
        ratios = math.atan(width / height), math.atan(part.aspect_ratio)
        assert math.isclose(*ratios, abs_tol=1e-9)
        same = new
    # As text, because `NaN` is not equal to itself.
    assert repr(new) == repr(same)
    return "replaced" if repr(new) != repr(own) else None


@given(data=st.data())
def test_a_file_can_be_converted(schemas: Schemas, data: st.DataObject):
    versions: list[Any] = data.draw(st.permutations(["2.1", "3.0"]))
    files = data.draw(documents(schemas, versions[0]))
    document = rebuilt(Document.from_bcf(pack(files)))
    kinds = [it for it in SPECIAL_KINDS if find_all(document, it)]
    if versions[0] == "3.0" and kinds:
        kind = data.draw(st.sampled_from(kinds))
        document = data.draw(changed(document, document, kind))
    assert document.convert(versions[0]) == (document, ())
    converted, changes = document.convert(versions[1])
    note(changes)
    assert converted.version == versions[1]
    if versions[1] == "3.0":
        # The documentation of BCF 3.0 prescribes this value.
        cameras = OrthogonalCamera | PerspectiveCamera
        expected = rebuilt(document.__replace__(version="3.0"), cameras, _square)
        assert converted == expected
        paths = [it for it, _, _, _ in walk(document) if it.endswith("aspect_ratio")]
        notices = dict.fromkeys(paths, "added")
        back = edit(converted.convert("2.1")[0], Visibility, _explicit)
        assert back == edit(document, Visibility, _explicit)
    else:
        new = {path: own for path, _, _, own in walk(converted)}
        notices = {
            path: _change(part, field, own, new.pop(path))
            for path, part, field, own in walk(document)
            if path != "version" and isinstance(own, VALUES | None)
        }
        assert [it for it in new.values() if isinstance(it, VALUES)] == ["2.1"]
    assert {it.path: it.kind for it in changes} == {
        path: kind for path, kind in notices.items() if kind
    }

    # What a person has to decide: the missing values, and some that BCF 2.1 does not allow.
    known = {it.path for it in document.notices()}
    wrong = [it for it in converted.notices() if it.prevents_writing]
    wrong = [it for it in wrong if it.path not in known]
    limited = ("field_of_view", "filename") if versions[1] == "2.1" else ()
    assert all(it.kind == "missing" or it.path.endswith(limited) for it in wrong)
    if not any(it.prevents_writing for it in converted.notices()):
        saved = unpack(converted.to_bcf())
        for path in xml_files(saved):
            assert schemas.is_valid(versions[1], to_bytes(saved[path]))


def _square(value: Any) -> Any:
    return value.__replace__(aspect_ratio=1)


def _explicit(value: Visibility) -> Visibility:
    if is_empty(value):
        return value
    flags: dict[str, Any] = {it: bool(getattr(value, it)) for it in HINTS}
    return value.__replace__(**flags)


# The parts that the API exchanges, with the names of their schemas.
RESOURCES: dict[type, str] = {
    Comment: "Collaboration/Comment/comment_GET.json",
    DocumentFile: "Collaboration/Document/document_GET.json",
    DocumentReference: "Collaboration/DocumentReference/document_reference_GET.json",
    Extensions: "Project/extensions_GET.json",
    ModelFile: "Collaboration/File/file_GET.json",
    Project: "Project/project_GET.json",
    Topic: "Collaboration/Topic/topic_GET.json",
    Viewpoint: "Collaboration/Viewpoint/viewpoint_POST.json",
}
# The fields that these schemas do not have. The API has other requests for some of them.
NO_JSON = {
    DocumentFile: {"description", "content"},
    ModelFile: {"is_external"},
    Topic: {"model_files", "document_references", "related_topics"}
    | {"comments", "viewpoints", "files"},
}
# The lists of the extensions, which have other names in JSON.
JSON_NAMES = {"topic_types": "topic_type", "topic_statuses": "topic_status"}
JSON_NAMES |= {"topic_labels": "topic_label", "snippet_types": "snippet_type"}
JSON_NAMES |= {"priorities": "priority", "stages": "stage"}
# What the schemas require, but only a server knows or BCF files can do without.
OPTIONAL = {
    Comment: {".topic_guid", ".comment"},
    DocumentFile: {".filename"},
    DocumentReference: {".guid"},
    Project: {".name"},
    Topic: {".server_assigned_id", ".bim_snippet.is_external"},
}


def _said_by_json(value: Any, name: str = "") -> Iterator[tuple[str, Any]]:
    """All texts, numbers and truth values with the names of their fields."""
    if isinstance(value, dict):
        for key, own in value.items():
            yield from _said_by_json(own, key)
    elif isinstance(value, list):
        for it in value:
            yield from _said_by_json(it, name)
    else:
        yield name, value


def _said_by(part: Any) -> Iterator[tuple[str, Any]]:
    """The same for a part of a document."""
    for _, _, field, own in walk(part):
        if isinstance(own, bytes):
            name = "bitmap" if field == "image" else field
            yield f"{name}_type", image_type(own)
            yield f"{name}_data", base64.b64encode(own).decode()
        elif isinstance(own, VALUES):
            is_date = isinstance(own, datetime)
            yield JSON_NAMES.get(field, field), text_of(own) if is_date else own


def _with_noise(value: Any, data: st.DataObject) -> Any:
    """The same JSON with fields that say nothing."""
    if isinstance(value, list):
        return [_with_noise(it, data) for it in value]
    if not isinstance(value, dict):
        return value
    noise = {"cost": data.draw(st.sampled_from([None, 1, "a", [{}], {"b": [1]}]))}
    names = data.draw(st.permutations([*value]))
    return noise | {it: _with_noise(value[it], data) for it in names}


@given(data=st.data())
def test_the_json_is_that_of_the_bcf_api(schemas: Schemas, data: st.DataObject):
    # A `datetime` has fewer digits than a file can have.
    document = rebuilt(Document.from_bcf(pack(data.draw(documents(schemas, "3.0")))))
    kinds = [it for it in RESOURCES if find_all(document, it)]
    kind: Any = data.draw(st.sampled_from(kinds))
    part: Any = data.draw(st.sampled_from(find_all(document, kind)))
    text = part.to_json()
    note(text)
    value = json.loads(text)
    errors = schemas.json_errors(RESOURCES[kind], value)
    assert {*errors} <= {f"{it}: missing" for it in OPTIONAL.get(kind, ())}
    lost: dict[str, Any] = {
        it: () if isinstance(getattr(part, it), tuple) else None
        for it in NO_JSON.get(kind, ())
    }
    expected = part.__replace__(**lost)
    assert Counter(_said_by_json(value)) == Counter(_said_by(expected))
    same = kind.from_json(text)
    assert same == expected
    noisy = json.dumps(
        _with_noise(value, data), indent=data.draw(st.sampled_from([None, 1]))
    )
    assert kind.from_json(noisy.encode()) == same

    end = data.draw(st.integers(0, len(text) - 1))
    for wrong in [text[:end], f"[{text}]", "1", b"\xff", "[" * 100_000]:
        with pytest.raises(Error, match="^JSON: "):
            kind.from_json(wrong)
    with pytest.raises(Error, match="^snapshot_data: "):
        Viewpoint.from_json('{"snapshot": {"snapshot_data": "a"}}')
