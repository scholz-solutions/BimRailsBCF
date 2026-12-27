"""The topics about the four models of the house, an answer to one of them, and the change to
BCF 2.1.
"""

import math
import struct
import uuid
import zlib

import bimrails_bcf as bcf

ARCHITECT = "architect@example.com"
STRUCTURE = "structure@example.com"
HVAC = "hvac@example.com"
ELECTRICAL = "electrical@example.com"

# The GUIDs of objects in the IFC models.
BEAM = "1hOSvn6df7F8_7GcBWlRGQ"
DUCT = "2O2Fr$t4X7Zf8NOew3FNr2"
WALL = "3cUkl32yn9qRSPvBJVyWYp"
BEDROOM = "0BTBFw6f90Nfh9rP1dlXr2"
DETECTOR = "1xS3BCk291UvhgP2dvNsgp"


def guid(name: str) -> str:
    """A GUID that is always the same for the same name, so that the example always writes
    the same files. A real program uses `uuid.uuid4()`.
    """
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://example.com/house/{name}"))


def picture(red: int, green: int, blue: int) -> bytes:
    """A PNG with a single color, which stands for the picture of a viewer."""

    def chunk(kind: bytes, data: bytes) -> bytes:
        checksum = struct.pack(">I", zlib.crc32(kind + data))
        return struct.pack(">I", len(data)) + kind + data + checksum

    width, height = 300, 200
    row = b"\0" + bytes([red, green, blue]) * width
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    chunks = chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(row * height))
    return b"\x89PNG\r\n\x1a\n" + chunks + chunk(b"IEND", b"")


def point(x: float, y: float, z: float) -> bcf.Point:
    return bcf.Point(x=str(x), y=str(y), z=str(z))


def direction(x: float, y: float, z: float) -> bcf.Direction:
    return bcf.Direction(x=str(x), y=str(y), z=str(z))


def models(*names: str) -> list[bcf.ModelFile]:
    """The models that a topic is about. They are not in the BCF file."""
    return [bcf.ModelFile(filename=f"{name}.ifc") for name in names]


CLASH = bcf.Topic(
    guid=guid("clash"),
    topic_type="Clash",
    topic_status="Open",
    title="Ventilation duct runs through a beam",
    priority="High",
    labels=["Structure", "HVAC"],
    creation_date="2026-12-01T09:30:00+01:00",
    creation_author=ARCHITECT,
    due_date="2026-12-11T00:00:00Z",
    assigned_to=HVAC,
    stage="Building permit",
    description="The duct for the bathroom crosses the beam above the kitchen.",
    model_files=models("structure", "hvac"),
    viewpoints=[
        bcf.Viewpoint(
            guid=guid("clash/view"),
            snapshot=picture(200, 60, 60),
            selection=[bcf.Component(ifc_guid=BEAM), bcf.Component(ifc_guid=DUCT)],
            visibility=bcf.Visibility(
                default_visibility=False,
                exceptions=[bcf.Component(ifc_guid=BEAM), bcf.Component(ifc_guid=DUCT)],
            ),
            coloring=[
                bcf.Coloring(color="FF0000", components=[bcf.Component(ifc_guid=DUCT)])
            ],
            camera=bcf.PerspectiveCamera(
                camera_view_point=point(2.5, -4, 1.7),
                camera_direction=direction(0, 1, 0),
                camera_up_vector=direction(0, 0, 1),
                field_of_view="40",
                aspect_ratio="1.5",
            ),
            clipping_planes=[
                bcf.ClippingPlane(
                    location=point(0, 0, 2.9), direction=direction(0, 0, 1)
                )
            ],
        )
    ],
    comments=[
        bcf.Comment(
            guid=guid("clash/comment"),
            date="2026-12-01T09:35:00+01:00",
            author=ARCHITECT,
            comment="Can the duct go around the beam?",
            viewpoint_guid=guid("clash/view"),
        )
    ],
)

OPENING = bcf.Topic(
    guid=guid("opening"),
    topic_type="Request",
    topic_status="Open",
    title="Opening for the heating pipe",
    priority="Normal",
    labels=["Structure", "HVAC"],
    creation_date="2026-12-02T14:00:00+01:00",
    creation_author=HVAC,
    assigned_to=STRUCTURE,
    description="The wall in the basement needs an opening of 20 x 20 cm.",
    model_files=models("structure", "hvac"),
    related_topics=[guid("clash")],
    bim_snippet=bcf.BimSnippet(
        snippet_type=".ifc",
        reference="opening.ifc",
        reference_schema="https://standards.buildingsmart.org/IFC/RELEASE/IFC4/ADD2_TC1/EXPRESS/IFC4.exp",
    ),
    files=[
        bcf.ArchiveFile(path="opening.ifc", content=b"The opening as an IFC model\n")
    ],
    viewpoints=[
        bcf.Viewpoint(
            guid=guid("opening/view"),
            selection=[bcf.Component(ifc_guid=WALL)],
            visibility=bcf.Visibility(default_visibility=True),
            camera=bcf.OrthogonalCamera(
                camera_view_point=point(4, -10, -1.2),
                camera_direction=direction(0, 1, 0),
                camera_up_vector=direction(0, 0, 1),
                view_to_world_scale="3",
                aspect_ratio="1.5",
            ),
            lines=[
                bcf.Line(start_point=point(3.9, 0, -1.1), end_point=point(4.1, 0, -1.1))
            ],
            bitmaps=[
                bcf.Bitmap(
                    image=picture(60, 60, 200),
                    location=point(4, 0, -0.5),
                    normal=direction(0, -1, 0),
                    up=direction(0, 0, 1),
                    height="0.4",
                )
            ],
        )
    ],
)

DETECTORS = bcf.Topic(
    guid=guid("detector"),
    topic_type="Remark",
    topic_status="Open",
    title="No smoke detector in the bedroom",
    priority="High",
    labels=["Electrical"],
    creation_date="2026-12-03T08:15:00+01:00",
    creation_author=ARCHITECT,
    assigned_to=ELECTRICAL,
    description="The detector is in the hall, but the law demands one in each bedroom.",
    model_files=models("architecture", "electrical"),
    document_references=[
        bcf.DocumentReference(
            guid=guid("detector/plan"),
            document_guid=guid("rooms.txt"),
            description="The bedroom is DG.02.",
        )
    ],
    viewpoints=[
        bcf.Viewpoint(
            guid=guid("detector/view"),
            selection=[
                bcf.Component(ifc_guid=BEDROOM),
                bcf.Component(ifc_guid=DETECTOR),
            ],
            visibility=bcf.Visibility(default_visibility=True, spaces_visible=True),
            camera=bcf.PerspectiveCamera(
                camera_view_point=point(6, 3, 7.5),
                camera_direction=direction(0, 0, -1),
                camera_up_vector=direction(0, 1, 0),
                field_of_view="40",
                aspect_ratio="1.5",
            ),
        )
    ],
)

HOUSE = bcf.Document(
    version="3.0",
    project=bcf.Project(project_id=guid("project"), name="House of Max Mustermann"),
    extensions=bcf.Extensions(
        topic_types=["Clash", "Request", "Remark"],
        topic_statuses=["Open", "Answered", "Closed"],
        priorities=["Normal", "High"],
        topic_labels=["Architecture", "Structure", "HVAC", "Electrical"],
        users=[ARCHITECT, STRUCTURE, HVAC, ELECTRICAL],
        snippet_types=[".ifc"],
        stages=["Building permit"],
    ),
    topics=[CLASH, OPENING, DETECTORS],
    documents=[
        bcf.DocumentFile(
            guid=guid("rooms.txt"),
            filename="rooms.txt",
            description="List of the rooms",
            content=b"DG.01 Bathroom\nDG.02 Bedroom\n",
        )
    ],
    files=[bcf.ArchiveFile(path="readme.txt", content=b"Coordination meeting 1\n")],
)


def answered(document: bcf.Document) -> bcf.Document:
    """The document after the HVAC engineer has solved the clash in the model."""
    date = "2026-12-08T16:20:00+01:00"

    def answer(topic: bcf.Topic) -> bcf.Topic:
        if topic.guid != CLASH.guid:
            return topic
        comment = bcf.Comment(
            guid=guid("clash/answer"),
            date=date,
            author=HVAC,
            comment="The duct runs below the beam in the next version of the model.",
        )
        return topic.__replace__(
            topic_status="Answered",
            assigned_to=ARCHITECT,
            modified_date=date,
            modified_author=HVAC,
            comments=[*topic.comments, comment],
        )

    return bcf.edit(document, bcf.Topic, answer)


def in_bcf_2_1(document: bcf.Document) -> bcf.Document:
    """The document for programs that do not read BCF 3.0."""

    def perspective(camera: bcf.PerspectiveCamera) -> bcf.PerspectiveCamera:
        # The angle is the vertical one in BCF 3.0, and the horizontal one in BCF 2.1.
        ratio = float(camera.aspect_ratio or 1)
        half = math.radians(float(camera.field_of_view or 60)) / 2
        angle = 2 * math.degrees(math.atan(math.tan(half) * ratio))
        return camera.__replace__(field_of_view=f"{angle:.3f}", aspect_ratio=None)

    document = bcf.edit(document, bcf.PerspectiveCamera, perspective)
    document = bcf.edit(
        document, bcf.OrthogonalCamera, lambda it: it.__replace__(aspect_ratio=None)
    )
    document = bcf.edit(
        document, bcf.DocumentFile, lambda it: it.__replace__(description=None)
    )
    return document.__replace__(version="2.1")
