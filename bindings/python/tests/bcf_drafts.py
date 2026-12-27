"""Hypothesis strategy for documents that a user makes from the classes of the library.

Some of them follow all rules. The others break rules of one kind.
"""

from typing import Any

from bcf_documents import (
    ADDRESSES,
    DATES,
    IFC_GUIDS,
    IMAGES,
    INSIDE,
    INTEGERS,
    NUMBERS,
    OTHERS,
    WORDS,
)
from bimrails_bcf import (
    ArchiveFile,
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
from hypothesis import strategies as st


def _joined(*parts: list[str]) -> st.SearchStrategy[str]:
    """One text of each list, one after another."""
    return st.tuples(*map(st.sampled_from, parts)).map("".join)


# Right values of each kind. Those of `angle` have the limits of BCF 2.1.
RIGHT = {
    # xmlschema takes all characters for blank that Python does, e.g. a no-break space.
    "text": WORDS.filter(str.strip),
    "ifc guid": IFC_GUIDS,
    "date": DATES,
    "integer": INTEGERS,
    "number": NUMBERS,
    "positive": st.sampled_from(["1", "1.7777777777777777", "5E-1", "+.1"]),
    "angle": st.sampled_from(["45", "60.0", "5.5E1"]),
    "color": st.sampled_from(["FF0000", "80FF0000", "00FF7F"]),
}
# Values around the limits of what is right.
SIGN = ["", "+", "-"]
DIGITS = ["", "0", "12"]
NUMBER = _joined(SIGN, DIGITS, ["", ".", ","], DIGITS, ["", "", "e", "E"], SIGN, DIGITS)
NUMBER |= st.sampled_from(["NaN", "INF", "-INF", "inf", "1e999", "0x1F", "1_0", "٣"])
ANGLES = ["44.9", "45", "60.1", "0", "-1", "1E-9", "90", "179.9", "180", "360"]
CLOSE = {
    "guid": _joined(
        ["", "{"],
        ["0b9c2f5e", "0B9C2F5E", "0b9c2f5g"],
        ["-3d0f-4c57-a6d5-", "3d0f4c57a6d5", "-3d0f4c57-a6d5-"],
        ["6a2a3a5f8c11", "6a2a3a5f8c1"],
        ["", "}", " "],
    ),
    "ifc guid": _joined(
        ["2O2Fr$t4X7Zf8NOew3FN"], ["r2", "r", "r23", "r,", "r-", " r2"]
    ),
    "date": _joined(
        ["2026", "2024", "1900", "0001", "0000", "26"],
        ["-02-28", "-02-29", "-12-31", "-11-31", "-13-01", "-1-1", ""],
        ["T", "T", "T", " ", "t", ""],
        ["09:30", "23:59", "24:00", "9:30", "09:60", ""],
        [":00", ":59", ":60", ""],
        ["", "", ".5", ".0", "."],
        ["", "Z", "+01:00", "+0100", "-14:00", "+14:01", "+01", "z"],
    ),
    "integer": _joined(
        SIGN, ["", "7", "2147483647", "2147483648"], ["", ".", ".0", ".5"]
    ),
    "number": NUMBER,
    "positive": NUMBER,
    "angle": NUMBER | st.sampled_from(ANGLES),
    "color": _joined(
        ["", "#", "##"], ["FF", "ff", "F,", "FG"], ["0000", "00", "000000"]
    ),
}
BLANK = [None, "", " \n"]
UNKNOWN = "11111111-2222-4333-8444-555555555555"
# Paths that a file cannot have, or not everywhere.
PATHS = [None, "", ".", "../a.txt", "/a.txt", "a//b", "a/", "a\\b", "a\nb", " a.txt "]
PATHS += ["a.txt", "A.txt", "bcf.version", "Extensions.XML", "old/bcf.version"]
PATHS += [
    "a.txt/b",
    "sub",
    "C:/a.txt",
    "markup.bcf",
    "old/Markup.bcf",
    "documents",
    f"Documents/{UNKNOWN}",
]
PATHS += [f"documents/{UNKNOWN}/a.txt", "viewpoint.bcfv", "sub/viewpoint.bcfv"]
# In what a document can be wrong. Only one kind of error in each document makes sure that
# no error hides another one.
FLAWS = ["missing", "missing", "value", "value", "version", "version", "character"]
FLAWS += ["repeated", "link", "path", "path", "image", "", "", ""]


class _Drafts:
    """Draws one document. The entry point is `document`."""

    def __init__(self, draw: st.DrawFn, flaws: list[str]) -> None:
        self.draw = draw
        self.flaw = draw(st.sampled_from(flaws))
        self.version: Any = draw(st.sampled_from(["2.1", "3.0"]))
        # The version whose fields the document has.
        self.is_new = self.version == "3.0"
        if self.flaw == "version":
            self.is_new = not self.is_new
        self.guids: list[str] = []

    def has(self, flaw: str) -> bool:
        """Whether to add an error of this kind here."""
        return self.flaw == flaw and self.draw(st.integers(0, 5)) == 0

    def some(self) -> bool:
        return self.draw(st.booleans())

    def many(self, most: int = 2) -> range:
        return range(self.draw(st.integers(0, most)))

    def right(self, kind: str, *, is_needed: bool = False) -> str | None:
        """A value of a kind, or nothing if the field can do without it."""
        if self.has("missing") or not (is_needed or self.some()):
            return self.draw(st.sampled_from(BLANK))
        if kind == "text" and self.has("character"):
            return self.draw(st.sampled_from("\0\v\x1f\ufffe\uffff")) + "a"
        if kind in CLOSE and self.has("value"):
            return self.draw(CLOSE[kind])
        return self.draw(RIGHT[kind])

    def needed(self, kind: str) -> str | None:
        return self.right(kind, is_needed=True)

    def guid(self) -> str | None:
        """An identifier that no other part has."""
        if self.has("missing"):
            return self.draw(st.sampled_from(BLANK))
        if self.has("value"):
            return self.draw(CLOSE["guid"])
        if self.guids and self.has("repeated"):
            return self.draw(st.sampled_from(self.guids)).upper()
        guids = st.uuids().map(str).filter(lambda it: it not in self.guids)
        self.guids.append(self.draw(guids))
        return self.guids[-1]

    def link(self, parts: list[Any]) -> str | None:
        """The identifier of one of the parts."""
        guids = [it.guid for it in parts if it.guid]
        if not guids or self.has("link"):
            return UNKNOWN if self.has("link") else None
        return self.draw(st.sampled_from(guids))

    def texts(self) -> list[str]:
        return [self.right("text") or "" for _ in self.many()]

    def document(self) -> Document:
        documents = [
            DocumentFile(
                guid=self.guid(),
                filename=self.needed("text") if self.is_new else self.file_name(),
                description=self.right("text") if self.is_new else None,
                content=self.draw(st.sampled_from([None, b"", b"%PDF"])),
            )
            for _ in self.many()
        ]
        topics = [self.topic(documents) for _ in self.many()]
        project = Project(project_id=self.needed("text"), name=self.right("text"))
        return Document(
            version=self.version,
            project=project if self.some() else None,
            extensions=Extensions(
                topic_types=self.texts(),
                topic_statuses=self.texts(),
                priorities=self.texts(),
                topic_labels=self.texts(),
                users=self.texts(),
                snippet_types=self.texts(),
                stages=self.texts(),
            ),
            topics=topics,
            documents=documents,
            files=self.files(
                OTHERS, [f"{it.guid}{end}" for it in topics for end in ("", "/a.txt")]
            ),
        )

    def file_name(self) -> str | None:
        wrong = ["a/b.pdf", "C:a.pdf", "..", "a\tb.pdf", "\\"]
        right = ["Plan 1.pdf", "grün.pdf", "extensions.xsd", None]
        return self.draw(st.sampled_from(wrong if self.has("path") else right))

    def files(self, right: list[str], wrong: list[str]) -> list[ArchiveFile]:
        paths: list[str | None] = [*right[: len(self.many(len(right)))]]
        if self.flaw == "path":
            paths += self.draw(st.lists(st.sampled_from([*PATHS, *wrong]), max_size=3))
        contents = st.sampled_from([None, b"", b"a"])
        return [ArchiveFile(path=it, content=self.draw(contents)) for it in paths]

    def topic(self, documents: list[DocumentFile]) -> Topic:
        viewpoints = [self.viewpoint() for _ in self.many()]
        return Topic(
            guid=self.guid(),
            server_assigned_id=self.right("text") if self.is_new else None,
            topic_type=self.right("text", is_needed=self.is_new),
            topic_status=self.right("text", is_needed=self.is_new),
            reference_links=self.texts(),
            title=self.needed("text"),
            priority=self.right("text"),
            index=self.right("integer"),
            labels=self.texts(),
            creation_date=self.needed("date"),
            creation_author=self.needed("text"),
            modified_date=self.right("date"),
            modified_author=self.right("text"),
            due_date=self.right("date"),
            assigned_to=self.right("text"),
            stage=self.right("text"),
            description=self.right("text"),
            bim_snippet=self.snippet() if self.some() else None,
            model_files=[self.model_file() for _ in self.many()],
            document_references=[self.reference(documents) for _ in self.many()],
            related_topics=[it for _ in self.many() if (it := self.guid())],
            comments=[self.comment(viewpoints) for _ in self.many()],
            viewpoints=viewpoints,
            files=self.files(INSIDE, []),
        )

    def snippet(self) -> BimSnippet:
        return BimSnippet(
            snippet_type=self.needed("text"),
            is_external=self.draw(st.sampled_from([None, True, False])),
            reference=self.needed("text"),
            reference_schema=self.needed("text"),
        )

    def model_file(self) -> ModelFile:
        return ModelFile(
            ifc_project=self.right("ifc guid"),
            ifc_spatial_structure_element=self.right("ifc guid"),
            is_external=self.draw(st.sampled_from([None, True, False])),
            filename=self.right("text"),
            date=self.right("date"),
            reference=self.right("text"),
        )

    def reference(self, documents: list[DocumentFile]) -> DocumentReference:
        guid = self.link(documents)
        address = None
        if guid is None or self.has("version"):
            address = self.draw(st.sampled_from(ADDRESSES))
        if self.has("missing"):
            guid = address = None
        return DocumentReference(
            guid=self.guid() if self.is_new or self.some() else None,
            document_guid=guid,
            url=address,
            description=self.right("text"),
        )

    def comment(self, viewpoints: list[Viewpoint]) -> Comment:
        viewpoint = self.link(viewpoints) if self.some() else None
        return Comment(
            guid=self.guid(),
            date=self.needed("date"),
            author=self.needed("text"),
            comment=self.right("text", is_needed=viewpoint is None),
            viewpoint_guid=viewpoint,
            modified_date=self.right("date"),
            modified_author=self.right("text"),
        )

    def viewpoint(self) -> Viewpoint:
        # BCF 2.1 can do without a camera, and so can a viewpoint that is only a picture.
        fields: dict[str, Any] = {}
        if self.some():
            fields = {
                "selection": [self.component() for _ in self.many()],
                "visibility": self.visibility() if self.some() else None,
                "coloring": [self.coloring() for _ in self.many()],
                "lines": [
                    Line(start_point=self.point(), end_point=self.point())
                    for _ in self.many()
                ],
                "clipping_planes": [
                    ClippingPlane(location=self.point(), direction=self.direction())
                    for _ in self.many()
                ],
                "bitmaps": [self.bitmap() for _ in self.many()],
            }
        has_camera = self.is_new and not self.has("missing")
        return Viewpoint(
            guid=self.guid(),
            snapshot=self.image() if self.some() else None,
            index=self.right("integer"),
            camera=self.camera() if has_camera or self.some() else None,
            **fields,
        )

    def image(self) -> bytes | None:
        if self.has("missing"):
            return self.draw(st.sampled_from([None, b""]))
        return b"GIF89a" if self.has("image") else self.draw(IMAGES)

    def component(self) -> Component:
        return Component(
            ifc_guid=self.right("ifc guid"),
            originating_system=self.right("text"),
            authoring_tool_id=self.right("text"),
        )

    def visibility(self) -> Visibility:
        flags = st.sampled_from([None, True, False])
        return Visibility(
            default_visibility=self.draw(flags),
            exceptions=[self.component() for _ in self.many()],
            spaces_visible=self.draw(flags),
            space_boundaries_visible=self.draw(flags),
            openings_visible=self.draw(flags),
        )

    def coloring(self) -> Coloring:
        components = [self.component() for _ in self.many()]
        if not self.has("missing"):
            components.append(Component(ifc_guid=self.draw(IFC_GUIDS)))
        return Coloring(color=self.needed("color"), components=components)

    def point(self) -> Point | None:
        if self.has("missing"):
            return None
        return Point(x=self.needed("number"), y=self.needed("number"), z="0")

    def direction(self) -> Direction | None:
        if self.has("missing"):
            return None
        return Direction(x="0", y=self.needed("number"), z=self.needed("number"))

    def camera(self) -> Camera:
        fields: dict[str, Any] = {
            "camera_view_point": self.point(),
            "camera_direction": self.direction(),
            "camera_up_vector": self.direction(),
        }
        if self.is_new:
            fields["aspect_ratio"] = self.needed("positive")
        if self.some():
            scale = self.needed("number")
            return Camera.Orthogonal(
                OrthogonalCamera(view_to_world_scale=scale, **fields)
            )
        angle = self.needed("angle")
        if self.is_new and self.some():
            angle = self.draw(st.sampled_from(["1E-9", "90", "179.9"]))
        return Camera.Perspective(PerspectiveCamera(field_of_view=angle, **fields))

    def bitmap(self) -> Bitmap:
        return Bitmap(
            image=self.image(),
            location=self.point(),
            normal=self.direction(),
            up=self.direction(),
            height=self.needed("number"),
        )


@st.composite
def drafts(draw: st.DrawFn, flaws: list[str] = FLAWS) -> Document:
    return _Drafts(draw, flaws).document()


def right() -> st.SearchStrategy[Document]:
    """Documents that follow all rules."""
    return drafts([""])
