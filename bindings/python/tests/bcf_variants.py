"""Ways to write a BCF file that its schemas do not allow."""

import io
import posixpath
import re
import zipfile
from typing import Any

import xmlschema
from bcf_documents import PLANS, joined
from bcf_xml import GUIDS, XML_SPACE, XSI, Files, is_blank, tidy, xml_files
from hypothesis import strategies as st
from lxml import etree

SIGN = ["", "+", "-"]
DIGITS = ["", "0", "12"]
# Texts for elements with these names. Many of them have no meaning.
TEXTS = {
    # The parts are whole dates and times, so that the first and last ones occur together.
    "Date": joined(
        [
            "2026-02-28",
            "2024-02-29",
            "1900-02-29",
            "2026-11-31",
            "2026-13-01",
            "26-1-1",
        ],
        ["T", "T", "T", " ", "t", ""],
        ["09:30:00", "23:59:59", "24:00:00", "24:00", "24:00:01", "23:59:60"],
        ["", "", "", ".5", ".0", ".", ".1234567890", ".12345678é"],
        ["", "Z", "+01:00", "+0100", "-14:00", "+14:01", "+01", "z", " "],
    )
    | joined(
        ["0000-12-31", "0001-01-01", "9999-12-31"],
        ["T00:00:00", "T24:00", "T24:00:00.0", "T09:60:00", "T9:30:00", "T09:30", ""],
        ["", "+0100"],
    ),
    "Index": joined(SIGN, ["", "7", "2147483647", "2147483648"], ["", ".", ".0", ".5"]),
    "Height": joined(
        SIGN, DIGITS, ["", ".", ","], DIGITS, ["", "", "e", "E"], SIGN, DIGITS
    )
    | st.sampled_from(["NaN", "INF", "-INF", "1e999", "0x1F", "1_0", "٣", " 1\n"]),
    "IsExternal": st.sampled_from(["true", " True", "0", "1", "FALSE", "yes", "2", ""]),
}
TYPES = {
    "Date": "dateTime",
    "Index": "int",
    "Height": "double",
    "IsExternal": "boolean",
}


def meaning(name: str, text: str) -> str | None:
    """The value in a text, or nothing if XML Schema does not know it even when tidy."""
    own = text.strip(XML_SPACE)
    if name == "Date":
        own = own[:10] + (own[10:].upper().replace(" ", "T", 1) or "T00:00")
        own = re.sub(r"(T.*[+-]\d\d)(\d\d)$", r"\1:\2", own)
        own = re.sub(r"(T\d\d:\d\d)(Z|[+-].*)?$", r"\1:00\2", own)
        # The digits after the ninth are lost.
        own = re.sub(r"(\.\d{9})\d+", r"\1", own)
        if own.startswith(("0000", "9999-12-31T24")):
            return None
    elif name == "Index":
        own = re.sub(r"\.0*$", "", own)
    elif name == "IsExternal":
        own = own.lower()
    types = xmlschema.XMLSchema10.builtin_types()
    return tidy(name, own) if types[TYPES[name]].is_valid(own) else None


# The elements of the lists in BCF 2.1 and 3.0, if not the same, and where they are.
LISTS = {
    ".": [
        ("Bitmap", "Bitmaps/Bitmap"),
        ("Comment", "Topic/Comments/Comment"),
        ("Header/File", "Header/Files/File"),
        ("Viewpoints", "Topic/Viewpoints/ViewPoint"),
    ],
    "Topic": [
        ("DocumentReference", "DocumentReferences/DocumentReference"),
        ("Labels", "Labels/Label"),
        ("ReferenceLink", "ReferenceLinks/ReferenceLink"),
        ("RelatedTopic", "RelatedTopics/RelatedTopic"),
    ],
    "Components/Coloring/Color": [("Component", "Components/Component")],
}


# Elements that can only occur once in a topic, so that the second one is unknown.
SINGLE = {"Title", "Priority", "Index", "CreationDate", "AssignedTo", "Description"}


class Writer:
    """Writes files in other ways than the schemas ask for, with the same meaning."""

    def __init__(self, data: st.DataObject, files: Files, version: str) -> None:
        self.data = data
        self.files = files
        self.version = version

    def some(self) -> bool:
        return self.data.draw(st.booleans())

    def archive(self) -> bytes:
        paths = st.sampled_from(xml_files(self.files))
        for path in self.data.draw(st.lists(paths, max_size=3)):
            self.unknown(self.files[path])
        # Most lists have few values, so few of them move.
        changes = [self.data.draw(st.sampled_from([self.links, self.form, self.form]))]
        others = [self.values, self.parts, self.names, self.order]
        changes += [it for it in others if self.some()]
        for change in changes:
            for path in xml_files(self.files):
                change(path, self.files[path])
        names = self.paths()
        above = ""
        if not any(it in self.files for it in PLANS) and self.some():
            # The GUIDs that documents of BCF 2.1 get depend on this folder.
            above = "Export/"
        separator = self.data.draw(st.sampled_from(["/", "\\"]))
        methods = [zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED]
        method = self.data.draw(st.sampled_from(methods))
        stream = io.BytesIO()
        with zipfile.ZipFile(stream, "w", method) as archive:
            if self.some():
                archive.writestr(f"{above}Documents/", b"")
            for path, name in names.items():
                info = zipfile.ZipInfo((above + name).replace("/", separator))
                archive.writestr(info, self.encoded(self.files[path]), method)
        return stream.getvalue()

    def paths(self) -> dict[str, str]:
        """The other paths of the files in another order.

        That of the topics and of the files that BCF does not know stays the same.
        """
        names = {path: path for path in self.files}
        is_told = self.version != "3.0" or "extensions.xml" in names
        if self.some() and is_told and any(it.endswith("markup.bcf") for it in names):
            # The other files show the version, and where the archive starts.
            del names["bcf.version"]
        elif self.some():
            other = {"2.0": "2", "2.1": "2.0", "3.0": "3"}
            self.files["bcf.version"].set("VersionId", other[self.version])
        for path in [it for it in xml_files(self.files) if it in names]:
            if not path.endswith("markup.bcf") and self.some():
                names[path] = names.pop(path)
            if self.some():
                # On some computers, upper and lower case are the same.
                folder, name = posixpath.split(path)
                names[path] = posixpath.join(folder, name.upper())
        return names

    def encoded(self, file: Any) -> bytes:
        if isinstance(file, bytes):
            return file
        encoding = self.data.draw(st.sampled_from(["utf-8", "utf-8-sig", "utf-16"]))
        name = encoding.removesuffix("-sig")
        text = etree.tostring(
            file,
            encoding="unicode",
            pretty_print=self.some(),
            doctype=f'<?xml version="1.0" encoding="{name}"?>',
        )
        if self.some():
            text = text.replace("</", "<!-- a --><?b c?></")
        return text.encode(encoding)

    def links(self, path: str, root: etree._Element) -> None:
        """Leaves out what the names of files and folders also say."""
        folder = posixpath.dirname(path)
        if root.tag != "Markup":
            return
        # Some programs start the paths of files at that of the archive.
        for node in root.iter("ReferencedDocument"):
            node.text = re.sub(r"^\.\./(?!missing)", "", node.text or "")
        named = {it.text for it in root.iter("Reference")}
        for name in [it for it in self.files if it.startswith(f"{folder}/image ")]:
            image = posixpath.basename(name)
            if image not in named and self.some():
                self.files[image] = self.files.pop(name)
        topic = root.find("Topic")
        assert topic is not None
        if tidy("Guid", topic.get("Guid", "")) == tidy("Guid", folder):
            del topic.attrib["Guid"]
        views = root.xpath("Viewpoints | Topic/Viewpoints/ViewPoint")
        # The last viewpoint stays the last one if it is only found by its file.
        if not views or f"{folder}/snapshot.png" in self.files:
            return
        view = self.files.get(f"{folder}/{views[-1].findtext('Viewpoint')}")
        is_told = view is not None and view.get("Guid") == views[-1].get("Guid")
        if is_told and len(views[-1]) == 1:
            views[-1].getparent().remove(views[-1])

    def values(self, path: str, root: etree._Element) -> None:
        """Other spellings of values with only one meaning."""
        for node in root.iter():
            for name, text in node.items():
                node.set(name, self.value(name, text))
            if node.text and not is_blank(node.text):
                node.text = self.value(str(node.tag), node.text)
            if node.tag == "Color" and node.get("Color"):
                node.set("Color", "#" + node.get("Color", "").lower())

    def value(self, name: str, text: str) -> str:
        if name in GUIDS:
            digits = text.replace("-", "") if self.some() else text
            return f"{{{digits.upper()}}}"
        return text

    def form(self, path: str, root: etree._Element) -> None:
        """The lists of the other version."""
        if self.version == "2.0" or root.tag not in {"Markup", "VisualizationInfo"}:
            return
        lists = [(it, names) for it, own in LISTS.items() for names in own]
        for place, names in lists:
            own, other = names[::-1] if self.version == "3.0" else names
            for above in root.findall(place):
                # Those in the place of the own version come first.
                found = above.findall(own)
                found = found[self.data.draw(st.integers(0, len(found))) :]
                *outer, name = other.split("/")
                if name == "Label":
                    # Some programs repeat the name of the list.
                    spellings = ["Label", "Labels", "Labels"]
                    name = self.data.draw(st.sampled_from(spellings))
                inner = above
                for it in outer if found else []:
                    known = inner.find(it) if it in {"Topic", "Header"} else None
                    inner = etree.SubElement(inner, it) if known is None else known
                for it in found:
                    it.tag = name
                    inner.append(it)

    def parts(self, path: str, root: etree._Element) -> None:
        """Elements instead of attributes."""
        for node in root.iter():
            for name, text in node.items():
                if self.some():
                    del node.attrib[name]
                    etree.SubElement(node, name).text = text

    def names(self, path: str, root: etree._Element) -> None:
        """Another namespace, and names that differ in upper and lower case."""
        is_lower = self.some()
        for node in root.iter():
            name = etree.QName(node).localname
            node.tag = f"{{urn:vendor}}{name.lower() if is_lower else name}"

    def unknown(self, root: etree._Element) -> None:
        """Content that BCF does not have, which is ignored."""
        node = self.data.draw(st.sampled_from([*root.iter()]))
        match self.data.draw(
            st.sampled_from(["element", "attribute", "second", "text"])
        ):
            case "element":
                name = self.data.draw(st.sampled_from(["{urn:vendor}cost", "cost"]))
                new = etree.SubElement(node, name, unit="m")
                etree.SubElement(new, "part").text = "3"
            case "attribute":
                names = ["{urn:vendor}cost", "cost", f"{{{XSI}}}nil"]
                node.set(self.data.draw(st.sampled_from(names)), "true")
            case "second":
                for it in root.iterfind("{*}Topic/*"):
                    if etree.QName(it).localname in SINGLE and not is_blank(it.text):
                        new = etree.Element(it.tag)
                        new.text = "2"
                        it.addnext(new)
            case _:
                root.text = "stray"

    def order(self, path: str, root: etree._Element) -> None:
        for node in root.iter():
            # Elements with the same name are in a list. Of two cameras, the first one counts.
            # Documents are in the order in which the topics mention them.
            names = [
                re.sub("(?i).*(camera|documentreference)s?$", r"\1", str(it.tag))
                for it in node
            ]
            queues = {it: [] for it in names}
            for it, name in zip([*node], names, strict=True):
                queues[name].append(it)
            node[:] = [
                queues[it].pop(0) for it in self.data.draw(st.permutations(names))
            ]
