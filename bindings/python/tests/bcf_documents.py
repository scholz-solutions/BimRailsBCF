"""Hypothesis strategy for BCF files that are valid by their XSD.

Every element, attribute and value is drawn from its declaration in the schema,
independently of the model of the library.
"""

import io
import posixpath
import zipfile
from functools import cache
from typing import Any, TypeAlias

from bcf_schema import Schemas
from bcf_xml import EXTENSIONS, GUIDS, XS, Files
from hypothesis import strategies as st
from lxml import etree
from xmlschema.validators import XsdElement, XsdGroup

# An element, group, attribute or type of a schema. It is `Any` because the
# annotations of xmlschema do not distinguish simple and complex types.
Component: TypeAlias = Any

VERSIONS = ["2.0", "2.1", "3.0"]

# How much of its optional content an element gets, in tenths.
FILL = st.sampled_from([3, 6, 9])

# Characters of XML 1.0, with a preference for those with a special meaning.
TEXT = st.text(
    st.sampled_from("aB0&<>\"' \t\n\r\u00a0ä€😀")
    | st.characters(
        codec="utf-8",
        exclude_categories=["Cc", "Cs"],
        exclude_characters="\ufffe\uffff",
    ),
    max_size=8,
)
# Texts that are not blank. A filter would give up more often the larger a document is.
WORDS = st.tuples(TEXT, st.sampled_from("a0&<ä€😀"), TEXT).map("".join)
SPACE = st.sampled_from(["", "", "", " ", "\n\t"])

DATES = st.builds(
    "{}{}{}".format,
    st.datetimes().map(lambda it: it.replace(microsecond=0).isoformat()),
    st.sampled_from(["", ".5", ".05", ".1234567"]),
    st.sampled_from(["", "Z", "+01:00", "-14:00"]),
)
INTEGERS = st.integers(-(2**31), 2**31 - 1).map(str) | st.sampled_from(["007", "+5"])
FLOATS = st.floats(allow_nan=False, allow_infinity=False).map(repr)
NUMBERS = st.sampled_from(["0", "-1.50", "+2", ".5", "5.", "1E3", "1.5e-3"]) | FLOATS
# The values with limits. BCF 2.1 only allows angles from 45 to 60 degrees.
RATIOS = st.sampled_from(["1", "1.7777777777777777", "5E-1", "5e-324", "1e300"])
ANGLES = st.sampled_from(["45", "60.0", "5.5E1"])
WIDE_ANGLES = ANGLES | st.sampled_from(["1e-9", "90", "179.9"])
IFC_GUIDS = st.text(
    "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$",
    min_size=22,
    max_size=22,
)
IMAGES = st.builds(
    bytes.__add__,
    st.sampled_from([b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff"]),
    st.binary(max_size=3),
)
# Files that no part of BCF describes, in the archive and in the folder of a topic.
OTHERS = ["models/walls.ifc", "readme.txt", "Documents/plan.pdf", "ä/b c.txt"]
INSIDE = ["part.ifc", "sub/a.png", "extra.png", "snapshot.png", "bitmap.jpg"]
# Files that a topic refers to, by their paths in the archive, and an address.
FOLDER = "Documents/0B9C2F5E-3D0F-4C57-A6D5-6A2A3A5F8C11"
PLANS = ["plan 1.pdf", "docs/grün.pdf", "Documents/a.PDF"]
PLANS += [f"{FOLDER}/a.pdf", f"{FOLDER}/b.pdf"]
ADDRESSES = ["https://a.example/b?c=d&e", "../missing.pdf", "urn:ä b"]


def joined(*parts: list[str]) -> st.SearchStrategy[str]:
    """One text of each list, one after another."""
    return st.tuples(*map(st.sampled_from, parts)).map("".join)


@cache
def _values(simple: Component) -> st.SearchStrategy[str]:
    if simple.enumeration:
        return st.sampled_from([str(value) for value in simple.enumeration])
    match simple.primitive_type.local_name:
        case "boolean":
            texts = st.sampled_from(["true", "false", "1", "0"])
        case "dateTime":
            # libxml2 refuses white space around them, which XML Schema allows.
            return DATES
        case "decimal":
            texts = INTEGERS
        case "double":
            texts = NUMBERS
        case "hexBinary":
            # A viewpoint has few colors.
            return st.sampled_from(["", "FF0000", "ff0000", "80FF0000"])
        case _:
            # The type of the texts that BCF 3.0 does not allow to be blank.
            return WORDS if simple.min_length else TEXT
    return st.builds("{}{}{}".format, SPACE, texts, SPACE)


def _is_list(part: Component) -> bool:
    """Whether an element only contains the values of a list."""
    if part.type.is_simple() or part.attributes:
        return False
    content = [*part.type.content]
    return len(content) == 1 and content[0].max_occurs is None


class _Builder:
    """Draws the files of one archive. The entry point is `archive`."""

    def __init__(self, draw: st.DrawFn, schemas: Schemas, version: str) -> None:
        self.draw = draw
        self.schemas = schemas
        self.version = version
        self.files: Files = {}
        # Those of BCF 3.0 are in lower case.
        self.guids = st.uuids().map(str)
        if version != "3.0":
            self.guids |= self.guids.map(str.upper)

    def some(self, fill: int) -> bool:
        """Whether to add optional content: yes in `fill` out of ten cases."""
        return self.draw(st.integers(0, 9)) >= 10 - fill

    def root(self, tag: str) -> etree._Element:
        """The root element of a file, by its schema."""
        node = etree.Element(tag)
        self.element(node, self.schemas.root(self.version, tag), self.draw(FILL))
        return node

    def element(self, node: etree._Element, declaration: Component, fill: int) -> None:
        for name, attribute in declaration.attributes.items():
            if attribute.use == "required" or self.some(fill):
                node.set(name, self.value(name, attribute.type))
        if declaration.type.is_simple():
            node.text = self.value(str(node.tag), declaration.type)
        elif declaration.type.content:
            self.group(node, declaration.type.content, fill)

    def value(self, name: str, simple: Component) -> str:
        if name in GUIDS:
            return self.draw(self.guids)
        if name.startswith("Ifc"):
            return self.draw(IFC_GUIDS)
        if name == "Color" and simple.patterns:
            return self.draw(st.sampled_from(["FF0000", "80FF0000", "00FF7F"]))
        if name == "AspectRatio":
            return self.draw(RATIOS)
        if name == "FieldOfView":
            return self.draw(WIDE_ANGLES if self.version == "3.0" else ANGLES)
        return self.draw(_values(simple))

    def group(self, node: etree._Element, group: Component, fill: int) -> None:
        for _ in range(self.occurrences(group, fill)):
            parts = list(group)
            if group.model == "choice":
                parts = [self.draw(st.sampled_from(parts))]
            for part in parts:
                if isinstance(part, XsdGroup):
                    self.group(node, part, fill)
                    continue
                assert isinstance(part, XsdElement)
                for _ in range(self.occurrences(part, fill)):
                    # Some elements are almost complete, so that all their parts occur
                    # together.
                    own = fill if _is_list(part) else self.draw(FILL)
                    self.element(etree.SubElement(node, str(part.name)), part, own)

    def occurrences(self, part: Component, fill: int) -> int:
        # An empty list says nothing.
        fill = 9 if isinstance(part, XsdElement) and _is_list(part) else fill
        count = part.min_occurs
        limit = count + 2
        if part.max_occurs is not None:
            limit = min(limit, part.max_occurs)
        while count < limit and self.some(fill):
            count += 1
        return count

    def archive(self) -> Files:
        self.files["bcf.version"] = self.root("Version")
        self.files["bcf.version"].set("VersionId", self.version)
        if self.version == "3.0":
            if self.some(5):
                self.files["project.bcfp"] = self.root("ProjectInfo")
            if self.some(9):
                self.files["extensions.xml"] = self.root("Extensions")
        elif self.some(5):
            self.project()
        documents = self.documents() if self.version == "3.0" else []
        guids = st.lists(self.guids, min_size=2, max_size=2, unique_by=str.lower)
        for guid in self.draw(guids)[: self.draw(st.sampled_from([0, 1, 1, 1, 2, 2]))]:
            self.topic(guid, documents)
        for path in [it for it in self.files if it.endswith("/markup.bcf")]:
            self.named(posixpath.dirname(path))
        for path in self.draw(st.lists(st.sampled_from(OTHERS), unique=True)):
            self.files[path] = self.draw(st.binary(max_size=3))
        return self.files

    def project(self) -> None:
        """The project of BCF 2.0 and 2.1, and the schema with the extensions."""
        project = self.files["project.bcfp"] = self.root("ProjectExtension")
        path = self.draw(st.sampled_from(["extensions.xsd", "own/a.xsd", ""]))
        schema = project.find("ExtensionSchema")
        assert schema is not None
        schema.text = path
        if not path:
            return
        root = etree.Element(f"{{{XS}}}schema", nsmap={"xs": XS})
        redefine = etree.SubElement(root, f"{{{XS}}}redefine", schemaLocation="a.xsd")
        for name in self.draw(st.permutations([*EXTENSIONS]))[:3]:
            simple = etree.SubElement(redefine, f"{{{XS}}}simpleType", name=name)
            values = etree.SubElement(simple, f"{{{XS}}}restriction", base=name)
            for value in self.draw(st.lists(TEXT, max_size=2)):
                etree.SubElement(values, f"{{{XS}}}enumeration", value=value)
        self.files[path] = root

    def documents(self) -> list[str]:
        """The list of the documents of BCF 3.0. Returns their GUIDs."""
        if self.some(5):
            return []
        info = self.files["documents.xml"] = self.root("DocumentInfo")
        guids = [it.get("Guid", "") for it in info.iter("Document")]
        for guid in guids:
            self.files[f"Documents/{guid}"] = self.draw(st.binary(max_size=3))
        return guids

    def topic(self, guid: str, documents: list[str]) -> None:
        markup = self.root("Markup")
        topic = markup.find("Topic")
        assert topic is not None
        topic.set("Guid", guid)
        folder = guid if self.some(8) else f"topic {len(self.files)}"
        before = ["Title", "Priority", "Index", "Labels", "CreationDate"]
        for name, values in (("CreationDate", DATES), ("CreationAuthor", WORDS)):
            # Only BCF 2.0 can do without them.
            if topic.find(name) is None:
                node = etree.Element(name)
                node.text = self.draw(values)
                [*topic.iterchildren(*before)][-1].addnext(node)
        self.files[f"{folder}/markup.bcf"] = markup
        views = markup.xpath("Viewpoints | Topic/Viewpoints/ViewPoint")
        for number, node in enumerate(views):
            self.viewpoint(node, folder, number)
        for node in markup.iter("Comment"):
            if len(node):
                self.comment(node, [it.get("Guid", "") for it in views])
        name = "DocumentReferences" if self.version == "2.0" else "DocumentReference"
        for node in markup.iter(name):
            self.reference(node, documents)
        for name in self.draw(st.lists(st.sampled_from(INSIDE), unique=True)):
            self.files[f"{folder}/{name}"] = self.draw(st.binary(max_size=3))

    def named(self, folder: str) -> None:
        """Lets some models and snippets of a topic be files that other parts have too."""
        images = [it for it in self.files if it.startswith(f"{folder}/image ")]
        files = [posixpath.basename(it) for it in images]
        plans = [it for it in PLANS if it in self.files]
        # Some programs start these paths at that of the archive.
        files += [*plans, *(f"../{it}" for it in plans)]
        for node in self.files[f"{folder}/markup.bcf"].iter("Reference"):
            if files and self.some(5):
                node.text = self.draw(st.sampled_from(files))

    def comment(self, node: etree._Element, viewpoints: list[str]) -> None:
        viewpoint = node.find("Viewpoint")
        if viewpoint is not None and viewpoints and self.some(8):
            viewpoint.set("Guid", self.draw(st.sampled_from(viewpoints)))
        if viewpoint is None and node.find("Comment") is None:
            # Only the documentation of BCF 3.0 says that one of them is required.
            author = node.find("Author")
            assert author is not None
            text = etree.Element("Comment")
            text.text = self.draw(WORDS)
            author.addnext(text)

    def reference(self, node: etree._Element, documents: list[str]) -> None:
        """Lets a reference lead to a document or an address."""
        if self.version == "3.0":
            guid = node.find("DocumentGuid")
            if guid is not None and documents:
                guid.text = self.draw(st.sampled_from(documents))
            elif guid is None and node.find("Url") is None:
                # Only the documentation says that one of them is required.
                node.insert(0, etree.Element("Url"))
                node[0].text = self.draw(st.sampled_from(ADDRESSES))
            return
        target = node.find("ReferencedDocument")
        if target is None:
            return
        target.text = self.draw(st.sampled_from([*PLANS, *PLANS, "", *ADDRESSES]))
        if target.text in PLANS:
            self.files.setdefault(target.text, self.draw(st.binary(max_size=3)))
            target.text = f"../{target.text}"
            # By the documentation, a file in the archive is not external.
            if node.get("isExternal"):
                node.set("isExternal", self.draw(st.sampled_from(["false", "0"])))

    def viewpoint(self, node: etree._Element, folder: str, number: int) -> None:
        for name in ("Viewpoint", "Snapshot"):
            for child in node.findall(name):
                node.remove(child)
        children = []
        name = self.draw(st.sampled_from(["viewpoint", "Ansicht ä", "view.1"]))
        if self.some(8):
            view = self.root("VisualizationInfo")
            if self.version != "2.0" and self.some(9):
                view.set("Guid", node.get("Guid", ""))
            bitmaps = {"2.0": "Bitmaps", "2.1": "Bitmap", "3.0": "Bitmaps/Bitmap"}
            for bitmap in view.findall(bitmaps[self.version]):
                self.bitmap(bitmap, folder)
            for component in view.iter("Component"):
                # The schemas also allow one that says nothing.
                if component.get("IfcGuid") is None:
                    component.set("IfcGuid", self.draw(IFC_GUIDS))
            path = f"{name}{number or ''}.bcfv"
            self.files[f"{folder}/{path}"] = view
            children.append(("Viewpoint", path))
        if self.some(5):
            children.append(("Snapshot", self.image(folder)[0]))
        for place, (tag, text) in enumerate(children):
            child = etree.Element(tag)
            child.text = text
            node.insert(place, child)

    def bitmap(self, node: etree._Element, folder: str) -> None:
        """Gives a bitmap its image. The first child is the type of the image."""
        reference = node.find("Reference")
        assert reference is not None
        reference.text, extension = self.image(folder)
        is_upper = self.version != "3.0"
        node[0].text = extension.upper() if is_upper else extension

    def image(self, folder: str) -> tuple[str, str]:
        """Adds an image to the archive. Returns its name and type."""
        data = self.draw(IMAGES)
        extension = "png" if data.startswith(b"\x89") else "jpg"
        name = f"image {len(self.files)}.{extension}"
        self.files[f"{folder}/{name}"] = data
        return name, extension


@st.composite
def documents(draw: st.DrawFn, schemas: Schemas, version: str) -> Files:
    """The files of an archive."""
    return _Builder(draw, schemas, version).archive()


def to_bytes(file: Any) -> bytes:
    return file if isinstance(file, bytes) else etree.tostring(file, encoding="utf-8")


def pack(files: Files) -> bytes:
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as archive:
        for path, file in files.items():
            archive.writestr(path, to_bytes(file))
    return data.getvalue()
