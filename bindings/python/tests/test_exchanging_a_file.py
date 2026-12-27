"""A file comes from a partner or goes to one. README.md explains each test."""

import base64
import copy
import io
import json
import math
import re
import zipfile
from datetime import datetime
from typing import Any

import pytest
from bcf_documents import VERSIONS, documents, pack, to_bytes
from bcf_drafts import right
from bcf_rules import FIELDS, HINTS, VALUES, fields, image_type, is_empty, text_of, walk
from bcf_schema import Schemas
from bcf_variants import TEXTS, Writer, meaning
from bcf_xml import (
    EXTENSIONS,
    XSI,
    Files,
    contents,
    is_blank,
    raw_files,
    tidy,
    unpack,
    upgrade,
    xml_files,
)
from bimrails_bcf import (
    Bitmap,
    Camera,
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
from hypothesis import given, note
from hypothesis import strategies as st
from lxml import etree

GUID = "0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11"
versions = pytest.mark.parametrize("version", VERSIONS)

# The fields that one version has or needs and the other does not.
ONLY_NEW = {(Topic, "server_assigned_id"), (DocumentFile, "description")}
ONLY_NEW |= {(OrthogonalCamera, "aspect_ratio"), (PerspectiveCamera, "aspect_ratio")}
NEEDED = {
    "2.1": {"field_of_view", "filename"},
    "3.0": {"topic_type", "topic_status", "guid", "camera", "filename", "color"},
}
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


def _written(document: Document, schemas: Schemas) -> Files:
    """The files of a valid document, after the checks that do not need its source."""
    data = document.to_bcf()
    assert Document.from_bcf(data) == document
    assert copy.deepcopy(document).to_bcf() == data
    files = unpack(data)
    for path, xml in raw_files(data).items():
        if not isinstance(files[path], bytes):
            assert xml == etree.tostring(files[path], method="c14n")
    for path in xml_files(files):
        assert schemas.is_valid(document.version, to_bytes(files[path]))
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        # Some programs look for the folders of the topics.
        names = archive.namelist()
    for topic in document.topics:
        assert f"{topic.guid}/" in names
        if document.version == "2.1":
            # Some programs only read a viewpoint with this name.
            markup = files[f"{topic.guid}/markup.bcf"]
            views = markup.xpath("Viewpoints/Viewpoint/text()")
            assert views[:1] in ([], ["viewpoint.bcfv"])
    return files


@versions
@given(data=st.data())
def test_nothing_in_a_file_is_lost(schemas: Schemas, version: str, data: st.DataObject):
    files = data.draw(documents(schemas, version))
    note({path: to_bytes(file) for path, file in files.items()})
    for path in xml_files(files):
        assert schemas.is_valid(version, to_bytes(files[path]))
    document = Document.from_bcf(pack(files))
    written = _written(document, schemas)
    if version == "2.0":
        files = upgrade(files)
    assert contents(written) == contents(files)


# Elements that can only occur once in a topic, so that the second one is unknown.
SINGLE = ["Title", "Priority", "Index", "CreationDate", "AssignedTo", "Description"]


@versions
@given(data=st.data())
def test_unknown_content_does_no_harm(
    schemas: Schemas, version: str, data: st.DataObject
):
    files = data.draw(documents(schemas, version))
    known = Document.from_bcf(pack(files))
    paths = st.sampled_from(xml_files(files))
    for path in data.draw(st.lists(paths, min_size=1, max_size=5)):
        node = data.draw(st.sampled_from([*files[path].iter()]))
        match data.draw(st.sampled_from(["element", "attribute", "second", "text"])):
            case "element":
                name = data.draw(st.sampled_from(["{urn:vendor}cost", "cost"]))
                new = etree.Element(name, unit="m")
                etree.SubElement(new, "part").text = "3"
                node.append(new)
            case "attribute":
                names = ["{urn:vendor}cost", "cost", f"{{{XSI}}}nil"]
                node.set(data.draw(st.sampled_from(names)), "true")
            case "second":
                for it in files[path].xpath("|".join(f"Topic/{it}" for it in SINGLE)):
                    new = etree.Element(it.tag)
                    new.text = "2"
                    if not is_blank(it.text):
                        it.addnext(new)
            case _:
                files[path].text = "stray"
    note({path: to_bytes(file) for path, file in files.items()})
    assert Document.from_bcf(pack(files)) == known


@versions
@given(data=st.data())
def test_other_ways_to_write_a_file_are_accepted(
    schemas: Schemas, version: str, data: st.DataObject
):
    files = data.draw(documents(schemas, version))
    known = Document.from_bcf(pack(files))
    archive = Writer(data, copy.deepcopy(files), version).archive()
    note(raw_files(archive))
    assert Document.from_bcf(archive) == known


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


@versions
@given(data=st.data())
def test_a_damaged_file_does_no_harm(
    schemas: Schemas, version: str, data: st.DataObject
):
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


@given(document=right())
def test_a_file_can_be_converted(schemas: Schemas, document: Document):
    assert document.convert(document.version) == (document, ())
    version: Any = "2.1" if document.version == "3.0" else "3.0"
    converted, changes = document.convert(version)
    assert converted.version == version
    note(changes)
    old = {path: (part, field, own) for path, part, field, own in walk(document)}
    new = {path: own for path, _, _, own in walk(converted)}
    assert {*old} == {*new}
    expected = set()
    for path, (part, field, own) in old.items():
        if path == "version" or not isinstance(own, VALUES | None):
            continue
        is_camera = isinstance(part, OrthogonalCamera | PerspectiveCamera)
        if (type(part), field) in ONLY_NEW and version == "2.1":
            assert new[path] is None
            expected |= set() if is_empty(own) else {(path, "left out")}
        elif is_camera and field == "aspect_ratio":
            # The documentation of BCF 3.0 prescribes this value.
            assert new[path] == 1
            expected.add((path, "added"))
        elif field == "field_of_view" and version == "2.1" and new[path] != own:
            # The angle is that between the left and the right end of the same picture.
            height = 2 * math.tan(math.radians(own) / 2)
            width = 2 * math.tan(math.radians(new[path]) / 2)
            # As angles, because a ratio can be too small or too large for the calculation.
            ratios = math.atan(width / height), math.atan(part.aspect_ratio)
            assert math.isclose(*ratios, abs_tol=1e-9)
            expected.add((path, "replaced"))
        elif (type(part), field) == (DocumentFile, "filename") and version == "2.1":
            # It becomes the name of a file.
            assert new[path] == own.strip()
            expected |= {(path, "replaced")} if new[path] != own else set()
        elif field == "default_visibility" and version == "2.1":
            # Only BCF 3.0 says what applies without a value.
            assert new[path] == bool(own)
        else:
            assert (type(new[path]), new[path]) == (type(own), own)
        is_square = field == "field_of_view" and part.aspect_ratio in {1, None}
        assert not is_square or new[path] == own
    assert {(it.path, it.kind) for it in changes} == expected

    wrong = {it.path for it in converted.notices() if it.prevents_writing}
    assert {it.rpartition(".")[2] for it in wrong} <= NEEDED[version]
    if not wrong:
        written = Document.from_bcf(converted.to_bcf())
        assert written.compare(converted) == ()
        _written(written, schemas)
    if version == "3.0":
        back = edit(converted.convert("2.1")[0], Visibility, _explicit)
        assert back == edit(document, Visibility, _explicit)


def _explicit(value: Visibility) -> Visibility:
    return value.__replace__(default_visibility=bool(value.default_visibility))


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
# What the schemas require, but only a server knows or BCF files can do without.
OPTIONAL = {
    Comment: {".topic_guid", ".comment"},
    DocumentFile: {".filename"},
    DocumentReference: {".guid"},
    Project: {".name"},
    Topic: {".server_assigned_id", ".bim_snippet.is_external"},
}
# The objects of the API that some fields are in.
INSIDE = dict.fromkeys(["selection", "visibility", "coloring"], "components")
INSIDE |= dict.fromkeys(HINTS, "view_setup_hints")


def _as_json(value: Any) -> Any:
    """What the JSON of a part of a document should contain."""
    if isinstance(value, tuple):
        return [_as_json(it) for it in value if not is_empty(it)]
    if isinstance(value, datetime):
        return text_of(value)
    if isinstance(value, str | bool | int | float):
        return value
    result: dict[str, Any] = {}
    for field in fields(type(value)):
        own = getattr(value, field)
        if field in NO_JSON.get(type(value), ()):
            continue
        if isinstance(value, Extensions):
            names = [tag[1] for tag in EXTENSIONS.values()]
            name = names[FIELDS[Extensions].split().index(field)]
            name = "users" if name == "User" else name
            result[re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()] = _as_json(own)
        elif is_empty(own):
            continue
        elif isinstance(own, bytes):
            name = "bitmap" if isinstance(value, Bitmap) else field
            text = base64.b64encode(own).decode()
            image = {f"{name}_type": image_type(own), f"{name}_data": text}
            result |= image if name == "bitmap" else {name: image}
        elif isinstance(own, Camera):
            kind = type(own).__name__.lower()
            result[f"{kind}_camera"] = _as_json(own.value)
        else:
            inner = result.setdefault(INSIDE[field], {}) if field in INSIDE else result
            inner[field] = _as_json(own)
    return result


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
    document = data.draw(right())
    kinds = [it for it in RESOURCES if find_all(document, it)]
    kind: Any = data.draw(st.sampled_from(kinds))
    part = data.draw(st.sampled_from(find_all(document, kind)))
    text = part.to_json()
    note(text)
    value = json.loads(text)
    assert value == _as_json(part)
    errors = schemas.json_errors(RESOURCES[kind], value)
    assert {*errors} <= {f"{it}: missing" for it in OPTIONAL.get(kind, ())}

    same = kind.from_json(text)
    assert _as_json(same) == value
    assert same.to_json() == text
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
