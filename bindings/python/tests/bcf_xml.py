"""What a BCF file contains, read with zipfile and lxml and not with the library."""

import copy
import io
import posixpath
import re
import zipfile
from datetime import UTC, datetime, timedelta
from typing import Any, TypeAlias

from bcf_schema import FILES
from lxml import etree

# The files of an archive by their paths. Those with XML are parsed.
Files: TypeAlias = dict[str, Any]
# The name of an element, its attributes, its text and its children.
Content: TypeAlias = tuple[str, dict[str, str], str, list[Any]]

XSI = "http://www.w3.org/2001/XMLSchema-instance"
XS = "http://www.w3.org/2001/XMLSchema"
XML_SPACE = " \t\r\n"

GUID = r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}"
GUIDS = {"Guid", "DocumentGuid"}
DATES = {"CreationDate", "Date", "DueDate", "ModifiedDate"}
NUMBERS = {"X", "Y", "Z", "Height", "ViewToWorldScale", "FieldOfView", "AspectRatio"}
# White space around these has no meaning.
SPACED = {"IfcGuid", "IfcProject", "IfcSpatialStructureElement"}
FLAGS = {"DefaultVisibility", "IsExternal", "OpeningsVisible", "Selected"}
FLAGS |= {"SpaceBoundariesVisible", "SpacesVisible", "Visible", "isExternal"}

# The types in the `extensions.xsd` of BCF 2.1 with the lists in the `extensions.xml` of
# BCF 3.0.
EXTENSIONS = {
    "TopicType": ("TopicTypes", "TopicType"),
    "TopicStatus": ("TopicStatuses", "TopicStatus"),
    "Priority": ("Priorities", "Priority"),
    "TopicLabel": ("TopicLabels", "TopicLabel"),
    "UserIdType": ("Users", "User"),
    "SnippetType": ("SnippetTypes", "SnippetType"),
    "Stage": ("Stages", "Stage"),
}


def raw_files(data: bytes) -> dict[str, bytes]:
    """The files of an archive, without its folders."""
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        names = [it for it in archive.namelist() if not it.endswith("/")]
        assert len({it.lower() for it in names}) == len(names)
        return {it: archive.read(it) for it in names}


def unpack(data: bytes) -> Files:
    """The files of an archive, with XML in those that BCF defines."""
    files = raw_files(data)
    folders = {posixpath.dirname(it) for it in files if it.endswith("/markup.bcf")}
    names = r"bcf\.version|project\.bcfp|extensions\.(xml|xsd)|documents\.xml"
    return {
        path: etree.fromstring(own)
        if re.fullmatch(rf"{names}|[^/]+/markup\.bcf", path)
        or (path.endswith(".bcfv") and posixpath.dirname(path) in folders)
        else own
        for path, own in files.items()
    }


def xml_files(files: Files) -> list[str]:
    """The paths of the files that have a schema."""
    names = [it for it, file in files.items() if not isinstance(file, bytes)]
    return [it for it in names if files[it].tag in FILES]


def resolve(folder: str, reference: str) -> str:
    """The path that a reference in a file of a folder leads to."""
    return posixpath.normpath(posixpath.join(folder, reference)).lstrip("/")


def date_time(text: str) -> tuple[datetime, str]:
    """The value of a date and time, and the digits of its fraction."""
    found = re.fullmatch(r"([^.Z+]+?)(?:\.(\d+))?(Z|[+-]\d\d:\d\d)?", text)
    assert found
    date, fraction, zone = found.groups()
    # The time 24:00:00 is the start of the next day.
    is_end = date.endswith("T24:00:00")
    value = datetime.fromisoformat(date.replace("T24:", "T00:") + (zone or ""))
    return value + timedelta(days=is_end), (fraction or "").rstrip("0")


def moment(text: str) -> tuple[timedelta, str]:
    """The time in UTC, for sorting. BCF says that this is also the missing time zone."""
    value, fraction = date_time(text)
    value = value if value.tzinfo else value.replace(tzinfo=UTC)
    return value - datetime(1970, 1, 1, tzinfo=UTC), fraction


def tidy(name: str, text: str) -> str:
    """The value of an attribute or element in the form that BCF asks for.

    Numbers and dates have the same text if they have the same value.
    """
    own = text.strip()
    if name in GUIDS:
        part = "([0-9a-f]{4})"
        guid = rf"([0-9a-f]{{8}})(-?){part}\2{part}\2{part}\2([0-9a-f]{{12}})"
        found = re.fullmatch(guid, own.strip("{}").lower())
        return "-".join(found.group(1, 3, 4, 5, 6)) if found else own
    if name in DATES:
        own = own.replace(" ", "T", 1)
        own = re.sub(r"(T.*[+-]\d\d)(\d\d)$", r"\1:\2", own)
        own = re.sub(r"(T\d\d:\d\d)(Z|[+-].*)?$", r"\1:00\2", own)
        value, fraction = date_time(own)
        return f"{value.isoformat()} {fraction}"
    if name == "Index":
        return str(int(re.sub(r"\.0*$", "", own)))
    if name in NUMBERS:
        return str(float(own) + 0.0)
    if name == "@Color":
        return own.lstrip("#").upper()
    if name in FLAGS:
        own = {"1": "true", "0": "false"}.get(own, own.lower())
    return own if name in FLAGS | SPACED else text


def is_blank(text: str | None) -> bool:
    return not (text or "").strip(XML_SPACE)


def content(node: etree._Element) -> Content | None:
    """All that an element says, or nothing if it is empty.

    BCF 2.1 allows empty texts and lists where BCF 3.0 does not. They say the same as a
    missing element.
    """
    values = {
        str(it): str(text) for it, text in node.items() if not is_blank(str(text))
    }
    values = {
        it: tidy("@Color" if it == "Color" else it, text)
        for it, text in values.items()
        if XSI not in it
    }
    children = [it for it in map(content, node) if it is not None]
    text = "" if len(node) or is_blank(node.text) else node.text or ""
    if not (values or children or text):
        return None
    return str(node.tag), values, tidy(str(node.tag), text), children


def _add(parent: etree._Element, tag: str, children: Any, **attributes: str) -> None:
    node = etree.SubElement(parent, tag, attributes)
    node.extend(copy.deepcopy(it) for it in children)


def _take(node: etree._Element, *names: str) -> None:
    """Removes the attributes and children with these names."""
    for name in names:
        node.attrib.pop(name, None)
        for child in node.findall(name):
            node.remove(child)


def _upgrade_components(components: etree._Element) -> None:
    """The lists of BCF 2.1 for the attributes of BCF 2.0.

    The documentation of BCF 2.0 says that what is selected or has a color is visible. If
    there are hidden components, all others are visible, and otherwise only those that are
    listed.
    """
    selected, visible, hidden = [], [], []
    colors: dict[str, list[etree._Element]] = {}
    for node in [*components]:
        flags = {it: tidy(it, node.get(it, "")) for it in ("Selected", "Visible")}
        color = node.get("Color", "").strip()
        _take(node, "Selected", "Visible", "Color")
        if color:
            colors.setdefault(color, []).append(node)
        if flags["Selected"] == "true":
            selected.append(node)
        is_hidden = flags["Visible"] == "false" and node not in selected and not color
        (hidden if is_hidden else visible).append(node)
        components.remove(node)
    _add(components, "Selection", selected)
    default = "true" if hidden else "false"
    _add(components, "Visibility", [], DefaultVisibility=default)
    _add(components[-1], "Exceptions", hidden or visible)
    _add(components, "Coloring", [])
    for color, nodes in colors.items():
        _add(components[-1], "Color", nodes, Color=color)


def _upgrade_status(markup: etree._Element) -> None:
    """The type and status of a topic, which BCF 2.0 also has in the comments.

    Its documentation says that those of the most recent comment count for a topic with
    neither. The library trims the two values, and so does this function.
    """
    comments = markup.findall("Comment")
    topic = markup.find("Topic")
    assert topic is not None
    names = {"Status": "TopicType", "VerbalStatus": "TopicStatus"}
    if comments and all(is_blank(topic.get(it)) for it in names.values()):
        last = max(
            reversed(comments),
            key=lambda it: moment((it.findtext("Date") or "").strip()),
        )
        for name, own in names.items():
            if is_blank(topic.get(own)):
                topic.set(own, (last.findtext(name) or "").strip(XML_SPACE))
    for node in comments:
        _take(node, *names, "Topic", "ReplyToComment")


def upgrade(files: Files) -> Files:
    """The files of BCF 2.0 in the form of BCF 2.1."""
    files = copy.deepcopy(files)
    names = {"DocumentReferences": "DocumentReference", "RelatedTopics": "RelatedTopic"}
    names |= {"Bitmaps": "Bitmap"}
    for root in [it for it in files.values() if not isinstance(it, bytes)]:
        for node in [*root.iter(*names)]:
            node.tag = names[node.tag]
        if root.tag == "Markup":
            _upgrade_status(root)
        for node in root.iterfind("Components"):
            _upgrade_components(node)
    return files


class _Reader:
    """Puts the files that others name into them."""

    def __init__(self, files: Files) -> None:
        self.files = copy.deepcopy(files)
        self.paths = {path.lower(): path for path in files}
        # The files that others name, or that are read in another way.
        self.used: set[str] = set()
        # The files of documents that a model or the data of a snippet refers to as well.
        self.kept: set[str] = set()

    def find(self, folder: str, reference: str) -> str | None:
        """The path of the file that a reference leads to, if it exists."""
        path = resolve(folder, reference.strip()).lower()
        return self.paths.get(path) or self.paths.get(reference.strip().lower())

    def get(self, folder: str, reference: str) -> Any:
        """The file that a reference leads to, if it exists."""
        path = self.find(folder, reference)
        if path is None:
            return None
        self.used.add(path)
        return self.files[path]

    def text(self, folder: str, node: etree._Element, name: str) -> Any:
        """The file that the text of a child names, which is then removed."""
        reference = node.findtext(name)
        _take(node, name)
        return None if is_blank(reference) else self.get(folder, reference or "")

    def extensions(self, project: Any) -> dict[str, list[str]]:
        schema = None if project is None else project.findtext("ExtensionSchema")
        own = self.get("", "extensions.xml")
        if own is None:
            own = self.get(
                "", schema if schema and schema.strip() else "extensions.xsd"
            )
        if own is None:
            return {}
        values = {}
        for name, (above, below) in EXTENSIONS.items():
            texts = [it.text for it in own.iterfind(f"{above}/{below}")]
            nodes = own.xpath(f"//*[@name='{name}']//*[local-name()='enumeration']")
            texts += [it.get("value") for it in nodes]
            values[name] = [it for it in texts if not is_blank(it)]
        return values

    def rest(self) -> list[str]:
        """The paths of the files that nothing else contains."""
        return [it for it in self.files if it not in self.used or it in self.kept]

    def documents(self) -> list[Any]:
        info = self.get("", "documents.xml")
        found = [] if info is None else info.iter("Document")
        return [
            (content(it), self.get("Documents", tidy("Guid", it.get("Guid"))))
            for it in found
        ]

    def topic(self, path: str) -> Any:
        folder = posixpath.dirname(path)
        markup = self.get("", path)
        references = []
        for node in markup.iter("DocumentReference"):
            _take(node, "isExternal")
            name = node.findtext("ReferencedDocument")
            file = self.text(folder, node, "ReferencedDocument")
            target = None if is_blank(name) else name
            if file is not None:
                target = (posixpath.basename(name.strip()), file)
            if target is not None or content(node) is not None:
                references.append(target)
        viewpoints = []
        for node in markup.xpath("Viewpoints | Topic/Viewpoints/ViewPoint"):
            view = self.text(folder, node, "Viewpoint")
            images = [self.text(folder, node, "Snapshot")]
            if view is not None:
                _take(view, "Guid")
                if view.find("OrthogonalCamera") is not None:
                    _take(view, "PerspectiveCamera")
                found = view.xpath("Bitmap | Bitmaps/Bitmap")
                images += [self.text(folder, it, "Reference") for it in found]
            viewpoints.append((None if view is None else content(view), images))
        named = [self.find(folder, it.text or "") for it in markup.iter("Reference")]
        # BCF does not allow additional files in the folders of documents.
        others = rf"{re.escape(folder)}/|documents/{GUID}/"
        self.kept |= {
            it for it in named if it and not re.match(others, it, re.IGNORECASE)
        }
        inside = [it for it in self.rest() if it.startswith(f"{folder}/")]
        rest = {it[len(folder) + 1 :]: it for it in inside}
        self.used |= {*inside}
        others = {name: self.files[it] for name, it in rest.items()}
        return content(markup), references, viewpoints, others


def contents(files: Files) -> dict[str, Any]:
    """All that the files of BCF 2.1 or 3.0 say, whatever their names are.

    A file stands in the place where another one names it. If it does not exist, its name
    says nothing.
    """
    reader = _Reader(files)
    project = reader.get("", "project.bcfp")
    extensions = reader.extensions(project)
    if project is not None:
        _take(project, "ExtensionSchema")
    reader.get("", "bcf.version")
    own = {
        "project": None if project is None else content(project),
        "extensions": extensions if any(extensions.values()) else {},
        "documents": reader.documents(),
        "topics": [
            reader.topic(it) for it in files if it.lower().endswith("/markup.bcf")
        ],
    }
    others = {it: files[it] for it in reader.rest()}
    return own | {"files": others}
