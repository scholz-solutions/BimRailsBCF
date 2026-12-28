# User guide

The examples are in Python. The last section describes the [Rust API](#rust), which has the same
functions. The [documentation of the standard](bcf/README.md) explains the terms.

- [Read, change and write a file](#read-change-and-write-a-file)
- [Find and edit values](#find-and-edit-values)
- [Create a topic](#create-a-topic)
- [Viewpoints](#viewpoints)
- [Comments](#comments)
- [Types, statuses and other values of a project](#types-statuses-and-other-values-of-a-project)
- [Documents and other files](#documents-and-other-files)
- [See what is missing or wrong](#see-what-is-missing-or-wrong)
- [Repair a document](#repair-a-document)
- [Change the version](#change-the-version)
- [Exchange topics with a server](#exchange-topics-with-a-server)
- [From a table and back](#from-a-table-and-back)
- [Merge and compare files](#merge-and-compare-files)
- [What gets lost](#what-gets-lost)
- [Errors](#errors)
- [Python details](#python-details)
- [Rust](#rust)

## Read, change and write a file

`Document.from_bcf` turns the bytes of a file into a `Document`, and `to_bcf` turns it back into a file:

```python
from pathlib import Path

import bimrails_bcf as bcf

document = bcf.Document.from_bcf(Path("clash.bcf").read_bytes())
for topic in document.topics:
    print(topic.title, topic.topic_status, topic.assigned_to)
document = document.__replace__(project=bcf.Project(project_id="1", name="House"))
Path("copy.bcf").write_bytes(document.to_bcf())
```

`clash.bcf` is the file from the [README](../README.md#usage). Any other BCF file works too, also with the extension
`.bcfzip`, e.g. one of the
[test cases of buildingSMART](https://github.com/buildingSMART/BCF-XML/tree/release_3_0/Test%20Cases).

All objects are immutable. `__replace__` returns a copy with other values; from Python 3.13 on, you can
write `copy.replace(document, project=project)` instead. To add or remove a part of a list, pass the whole new
list. Only `Camera` has no `__replace__`: create a new one.

`from_bcf` is tolerant. It accepts elements in a wrong order, names of another version of BCF, `\` in the paths of the
archive and a missing `bcf.version`. Texts and numbers that BCF does not allow stay in the document, and
[`notices`](#see-what-is-missing-or-wrong) reports them. A number, date or truth value that cannot be read as such
counts as missing. A damaged file raises an [`Error`](#errors).

`to_bcf` is strict. It only writes files that are valid by the schemas of BCF and that follow
[a few more rules](bcf/structure.md#rules-outside-of-the-schema). A file that can be read can therefore need a
[repair](#repair-a-document) before it can be written.

## Find and edit values

`find_all` returns all values of a class, wherever they are in the document:

```python
people = {topic.assigned_to for topic in bcf.find_all(document, bcf.Topic)}
objects = {component.ifc_guid for component in bcf.find_all(document, bcf.Component)}
```

`edit` replaces them:

```python
from datetime import UTC, datetime


def close(topic: bcf.Topic) -> bcf.Topic:
    if topic.assigned_to != "ben@example.com":
        return topic
    return topic.__replace__(
        topic_status="Closed",
        modified_date=datetime.now(UTC),
        modified_author="ben@example.com",
    )


document = bcf.edit(document, bcf.Topic, close)
```

Both also take a part of a document, e.g. a single topic. The library does not set `modified_date` and
`modified_author` on its own, because it does not know who changes the document.

## Create a topic

```python
import uuid

wall = bcf.Topic(
    guid=str(uuid.uuid4()),
    title="Wall is too thin",
    topic_type="Remark",
    topic_status="Open",
    priority="High",
    labels=["Architecture"],
    creation_date=datetime.now(UTC),
    creation_author="anna@example.com",
    due_date=datetime(2027, 1, 15, tzinfo=UTC),
    assigned_to="ben@example.com",
    description="The wall next to the stairs needs 24 cm.",
    model_files=[bcf.ModelFile(filename="architecture.ifc")],
)
document = document.__replace__(topics=[*document.topics, wall])
```

- Each topic needs a GUID of its own. The library does not create one.
- Dates are `datetime` objects. Give them a time zone, because programs can understand a time without one differently.
- People are texts. BCF recommends email addresses.

## Viewpoints

A viewpoint is a picture, a camera and lists of objects. Each part is optional, but BCF 3.0 requires a camera if there
is more than a picture:

```python
duct = bcf.Component(ifc_guid="2O2Fr$t4X7Zf8NOew3FNr2")
beam = bcf.Component(ifc_guid="1hOSvn6df7F8_7GcBWlRGQ")

viewpoint = bcf.Viewpoint(
    guid=str(uuid.uuid4()),
    snapshot=Path("clash.png").read_bytes(),
    selection=[duct, beam],
    visibility=bcf.Visibility(default_visibility=False, exceptions=[duct, beam]),
    coloring=[bcf.Coloring(color="FF0000", components=[duct])],
    camera=bcf.PerspectiveCamera(
        camera_view_point=bcf.Point(x=2.5, y=-4, z=1.7),
        camera_direction=bcf.Direction(x=0, y=1, z=0),
        camera_up_vector=bcf.Direction(x=0, y=0, z=1),
        field_of_view=60,
    ),
)
```

The snapshot is a PNG or JPEG. The library does not make pictures. In this viewpoint, only the duct and the beam are
visible. [Structure](bcf/structure.md#viewpoints) describes all fields, and [how the visibility
works](bcf/structure.md#visibility).

In BCF 3.0, a camera also needs `aspect_ratio`, the width of the view divided by its height. An `OrthogonalCamera` has
`view_to_world_scale`, the height of the view in metres, instead of the angle.

Where a `Camera` is expected, its content alone is enough: `bcf.PerspectiveCamera(…)` stands for
`bcf.Camera.Perspective(bcf.PerspectiveCamera(…))`. When you read the field, you always get the `Camera`:

```python
match viewpoint.camera:
    case bcf.Camera.Perspective(camera):
        print("angle", camera.field_of_view)
    case bcf.Camera.Orthogonal(camera):
        print("height", camera.view_to_world_scale)
```

Programs must not change a viewpoint that others already have, because comments refer to it. Add another one with its
own GUID.

## Comments

A comment has a text, a viewpoint or both:

```python
comment = bcf.Comment(
    guid=str(uuid.uuid4()),
    date=datetime.now(UTC),
    author="anna@example.com",
    comment="Can the duct go around the beam?",
    viewpoint_guid=viewpoint.guid,
)


def ask(topic: bcf.Topic) -> bcf.Topic:
    if topic.title != "Duct runs through a beam":
        return topic
    return topic.__replace__(
        viewpoints=[*topic.viewpoints, viewpoint],
        comments=[*topic.comments, comment],
    )


document = bcf.edit(document, bcf.Topic, ask)
```

`viewpoint_guid` refers to a viewpoint of the same topic. BCF has no replies and does not say how the comments are
sorted, so sort them by their `date`.

## Types, statuses and other values of a project

`extensions` contains the values that a project has agreed on:

```python
document = document.__replace__(
    extensions=bcf.Extensions(
        topic_types=["Clash", "Remark"],
        topic_statuses=["Open", "Closed"],
        priorities=["Normal", "High"],
        users=["anna@example.com", "ben@example.com"],
    )
)
```

`notices` does not report other values. This example finds them:

```python
known = set(document.extensions.topic_statuses)
if known:
    unknown = {it.topic_status for it in document.topics} - known
```

An empty list means that the project has not said anything about the field.

In BCF 2.1, the values are in a schema with the name `extensions.xsd`. The library reads and writes the lists in it,
but no other parts of the schema.

## Documents and other files

A `DocumentFile` is a document in the archive, e.g. a plan. Topics refer to it by its GUID, or to a document elsewhere
by its address:

```python
plan = bcf.DocumentFile(
    guid=str(uuid.uuid4()),
    filename="ground-floor.pdf",
    content=b"%PDF-1.7 ...",
)
references = [
    bcf.DocumentReference(
        guid=str(uuid.uuid4()), document_guid=plan.guid, description="Plan"
    ),
    bcf.DocumentReference(guid=str(uuid.uuid4()), url="https://example.com/rules.pdf"),
]
first, *others = document.topics
document = document.__replace__(
    documents=[plan],
    topics=[first.__replace__(document_references=references), *others],
)
```

A reference has either a `document_guid` or a `url`.

All files that BCF has no field for are in `files` as an `ArchiveFile`: in `Document.files`, or in `Topic.files` if
they are in the folder of a topic. The path of the latter starts in this folder. This is also the place for the file
of a BIM snippet and for models:

```python
model = bcf.ArchiveFile(path="models/walls.ifc", content=b"ISO-10303-21; ...")
document = document.__replace__(files=[model])
```

## See what is missing or wrong

```python
for notice in document.notices():
    print(notice)  # e.g. "topics[0].creation_date: missing"
```

`notices` checks the document against the schemas of its version and against rules in the documentation of BCF. It
works on the document, not on the file, and changes nothing. A `Notice` has these attributes:

| Attribute | Content |
| --- | --- |
| `path` | the field, e.g. `topics[0].comments[1].author`; indices start at 0 |
| `kind` | see below |
| `prevents_writing` | whether `to_bcf` fails because of it |
| `text` | what is wrong, e.g. `must be greater than 0` |

| Kind | Meaning |
| --- | --- |
| `missing` | The version of BCF requires the field. |
| `malformed` | The value is not as it has to be, e.g. the color `red`, or an angle of 200 degrees. |
| `not allowed` | The version of BCF does not have the field, it contradicts another one, or BCF uses the name or path itself. |
| `repeated` | Another part has the same GUID or path. |
| `unresolved` | The value refers to a viewpoint or document that is not there. |

[`convert`](#change-the-version) returns notices of three more kinds.

`to_bcf` calls `notices` itself and fails with the first one that prevents writing. The others are for information. For
example, BCF 2.1 allows an empty title, so a missing one does not prevent writing there. In BCF 3.0, it does.

[Rules outside of the schema](bcf/structure.md#rules-outside-of-the-schema) lists what `notices` does not check.

## Repair a document

Many files of other programs do not follow the schemas, so `to_bcf` can fail after you have changed something else.
The library does not repair such a document on its own. Each repair would be a statement that nobody has made, e.g.
about the time when a topic was created. Your program or the person who uses it has to decide. These are common notices:

| Notice | What you can do |
| --- | --- |
| `creation_date: missing` | Take the date of the first comment or of the file, or ask a person. The file may contain a date that cannot be read, such as `31.12.2026`. |
| `viewpoints[0].guid: missing` | Create a GUID. Old files have none. |
| `field_of_view: must be from 45 to 60 degrees, the limits of BCF 2.1` | Change the angle, which changes what is visible, or write [BCF 3.0](#change-the-version). |
| `guid: must be a GUID …` | Create a GUID, and use it in all references to the old one. |

This example does the first three. It takes the closest angle that BCF 2.1 allows:

```python
def with_date(topic: bcf.Topic) -> bcf.Topic:
    if topic.creation_date or not topic.comments:
        return topic
    return topic.__replace__(creation_date=topic.comments[0].date)


def with_guid(viewpoint: bcf.Viewpoint) -> bcf.Viewpoint:
    if viewpoint.guid:
        return viewpoint
    return viewpoint.__replace__(guid=str(uuid.uuid4()))


def within_limits(camera: bcf.PerspectiveCamera) -> bcf.PerspectiveCamera:
    if camera.field_of_view is None:
        return camera
    return camera.__replace__(field_of_view=min(max(camera.field_of_view, 45), 60))


repaired = bcf.edit(document, bcf.Topic, with_date)
repaired = bcf.edit(repaired, bcf.Viewpoint, with_guid)
repaired = bcf.edit(repaired, bcf.PerspectiveCamera, within_limits)
left = [it for it in repaired.notices() if it.prevents_writing]
```

Show the notices in `left` to the person.

## Change the version

`Document.version` is the version that `to_bcf` writes. `convert` returns the document in another version, and what
this has changed:

```python
converted, changes = document.convert("3.0")
for change in changes:
    # e.g. "topics[0].viewpoints[0].camera.aspect_ratio: 1, which BCF 3.0 prescribes …"
    print(change)
```

Do not set `version` with `__replace__` instead, because an angle does not mean the same in both versions. The changes
are [notices](#see-what-is-missing-or-wrong) of these kinds:

| Kind | To | Fields |
| --- | --- | --- |
| `left out` | 2.1 | `aspect_ratio`, `server_assigned_id` and the `description` of a `DocumentFile`, which BCF 2.1 does not have |
| `replaced` | 2.1 | `field_of_view`: the angle is the vertical one in BCF 3.0 and the horizontal one in BCF 2.1, and is calculated from the `aspect_ratio` |
| `replaced` | 2.1 | `filename` of a `DocumentFile`: BCF 2.1 uses it as the name of a file in the archive, without white space around it |
| `added` | 3.0 | `aspect_ratio`: the documentation of BCF 3.0 [prescribes](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#implementation-notes) 1.0 for old cameras |

What the other version only writes in another way, such as the `extensions`, is not listed. Neither are the truth values
of a `Visibility` that are missing: in BCF 3.0 they mean `False`, and BCF 2.1 does not say what applies, so they become
`False` there. The other way round, a missing `default_visibility` starts to mean that nothing is visible.

Converting back does not restore what was left out, so keep the original document.

Nothing else is made up. `notices` says what the document still needs, and your program or a person has to decide.
BCF 3.0 requires a type and a status of each topic, a GUID of each document reference, and a camera in each viewpoint
that is more than a picture. The type and the status are a decision of this example:

```python
def for_topic(topic: bcf.Topic) -> bcf.Topic:
    return topic.__replace__(
        topic_type=topic.topic_type or "Remark",
        topic_status=topic.topic_status or "Open",
    )


def for_reference(reference: bcf.DocumentReference) -> bcf.DocumentReference:
    return reference.__replace__(guid=reference.guid or str(uuid.uuid4()))


converted = bcf.edit(converted, bcf.Topic, for_topic)
converted = bcf.edit(converted, bcf.DocumentReference, for_reference)
Path("clash-3.0.bcf").write_bytes(converted.to_bcf())
```

BCF 2.1 only allows angles from 45 to 60 degrees. A vertical angle of 60 degrees in a view with the `aspect_ratio` 1.5
becomes a horizontal one of 82 degrees, which prevents writing. `within_limits` from
[Repair a document](#repair-a-document) takes the closest angle that is allowed. The program of the receiver then shows
a smaller part of the model.

A document from a file of BCF 2.0 has the version `2.1`.

## Exchange topics with a server

Programs talk to a BCF server with the [BCF API](https://github.com/buildingSMART/BCF-API/tree/release_3_0), which
exchanges JSON. `to_json` and `from_json` translate between it and the objects of the library:

```python
request = wall.to_json()  # the body of POST …/topics
answer = """{"guid": "0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11", "title": "Wall is too thin",
"server_assigned_id": "ARC-7", "creation_author": "anna@example.com",
"creation_date": "2026-12-31T08:30:00Z", "authorization": {"topic_actions": ["update"]}}"""
created = bcf.Topic.from_json(answer)
print(created.server_assigned_id)
```

A server answers with a list if there are several objects. Take it apart with the module `json`:

```python
import json

topics = [bcf.Topic.from_json(json.dumps(it)) for it in json.loads(f"[{answer}]")]
```

The library does not send anything. Addresses, signing in, pages and errors of HTTP are up to your program.

`Project`, `Extensions`, `Topic`, `Comment`, `Viewpoint`, `ModelFile`, `DocumentReference` and `DocumentFile` have both
methods. They are those of the API 3.0. Before you send objects of a document of BCF 2.1, [convert](#change-the-version)
it to 3.0, because the angle of a camera means something else there. Put what you receive into a document of BCF 3.0.

The API exchanges the parts of a topic separately, so the JSON of an object does not contain everything that belongs to
it:

| Object | Not in its JSON |
| --- | --- |
| `Topic` | `comments`, `viewpoints`, `model_files`, `document_references`, `related_topics`, `files` |
| `DocumentFile` | `content`, `description` |
| `ModelFile` | `is_external` |

Send a topic first, and then its comments and viewpoints. The models of a topic are sent together as one list. A document
is sent as the file itself, and its JSON only comes from the server. The JSON of the API for related topics is a list
of `{"related_topic_guid": "…"}`, for which the library has no function.

- A server sets the author and the date of a topic or a comment itself. Take over what it answers, as in the example.
- `from_json` ignores fields that a document does not have, such as `authorization` and the `topic_guid` of a comment.
  As in a file, a number or date that cannot be read as such counts as missing.
- To change something, send the whole object, not only the changed fields
  ([source](https://github.com/buildingSMART/foundation-API#13-updating-resources-via-http-put)).
- A viewpoint that a server returns [has neither its image nor its objects](https://github.com/buildingSMART/BCF-API/tree/release_3_0#353-get-viewpoint-service).
  Get them from their own addresses. When you send a viewpoint, both are in the JSON.

`to_json` does not check the object. Call `notices` on the document before. In a BIM snippet, set `is_external` also if
it is `False`, because the API requires it.

## From a table and back

Remarks are often collected in a table, here in `remarks.csv`:

```csv
title,type,person,description
Door opens to the wrong side,Remark,ben@example.com,Escape route in the hall
```

This example makes one topic of each row. An empty cell is an empty text, which counts as a missing value. The
encoding `utf-8-sig` also reads the files of Excel. In some countries, Excel separates the cells by `;`, so pass
`delimiter=";"` to `DictReader` there:

```python
import csv

with open("remarks.csv", newline="", encoding="utf-8-sig") as file:
    rows = list(csv.DictReader(file))
from_table = bcf.Document(
    version="2.1",
    topics=[
        bcf.Topic(
            guid=str(uuid.uuid4()),
            title=row["title"],
            topic_type=row["type"],
            topic_status="Open",
            creation_date=datetime.now(UTC),
            creation_author="anna@example.com",
            assigned_to=row["person"],
            description=row["description"],
        )
        for row in rows
    ],
)
```

For the way back, choose the fields:

```python
with open("topics.csv", "w", newline="", encoding="utf-8-sig") as file:
    writer = csv.writer(file)
    writer.writerow(["title", "status", "person", "comments"])
    for topic in document.topics:
        count = len(topic.comments)
        writer.writerow([topic.title, topic.topic_status, topic.assigned_to, count])
```

If the table comes back, find the topics again by their `guid` and not by their title.

## Merge and compare files

If two people have worked on their own copy of a file, `merge` puts the copies together. Both need the same version:

```python
from_ben = bcf.Document.from_bcf(Path("clash-ben.bcf").read_bytes())
from_ben, _ = from_ben.convert(document.version)
merged, conflicts = document.merge(from_ben)
```

Topics, comments and other parts belong together if they have the same GUID, and files if they have the same path,
apart from upper and lower case. Parts without a GUID only belong together if they are equal.

- What only one of the documents has is kept, e.g. a comment or a label. Nobody can tell from two documents whether the
  other person has deleted it or never had it. New parts are at the end of a list, whatever their date.
- If a field has different values, that of the topic or comment that was changed last counts. If neither is later, and
  for everything outside of topics, that of `document` counts.
- Viewpoints, BIM snippets, documents and files are not mixed. One of the two counts as a whole. For viewpoints, it is
  always that of `document`, because nobody may change a viewpoint that others have.

`conflicts` contains what was left out because of the last two rules. Show it to a person, because the value that counts
can also be the old one, which nobody has changed. Each conflict is a
`Difference` from the value that was left out (`old`) to the one that counts (`new`). `path` names the field or part.
With the `guid`, you can find the part, e.g. to show the title of its topic:

```python
titles = {
    part.guid: topic.title
    for topic in merged.topics
    for part in (
        topic,
        *topic.comments,
        *topic.viewpoints,
        *topic.document_references,
    )
    if part.guid
}
for conflict in conflicts:
    # e.g. "Wall is too thin: topics[1].priority: changed from `High` to `Normal`"
    print(f"{titles.get(conflict.guid)}: {conflict}")
```

Check the `notices` of the merged document before you write it. For example, an archive cannot contain a file `plans` of
one person and a file `plans/a.pdf` of the other.

`compare` returns the differences between an older and a newer document. This example lists what Ben has changed in the
file that he got:

```python
sent = bcf.Document.from_bcf(Path("clash.bcf").read_bytes())
for difference in sent.compare(from_ben):
    print(difference)  # e.g. "topics[0].comments[1]: added"
```

The `path` of a part that was removed is that in the older document. The order of a list does not count, and
neither does the time zone in which a date is written. If a topic was removed, the sender may only have left
it out.

## What gets lost

A file that is read and written again contains the same data, except for:

- **Elements and attributes that BCF does not have**, e.g. those of a vendor.
- **What BCF 2.0 has and 2.1 does not:** `Status`, `VerbalStatus` and `ReplyToComment` of a comment. If a topic has
  neither a type nor a status, it gets those of its most recent comment.
- **One of two files with the same path** in the archive. The last one counts. If the paths only differ in upper and lower
  case, the first one does.
- **The names of files that are not in the archive**, e.g. of a snapshot, and the address of a schema for the
  extensions that is not in the archive. The names in `model_files` and of a BIM snippet are kept. The path of a document
  that is not in the archive becomes the `url` of the reference.
- **The name of a picture that a BIM snippet also refers to.** The picture gets another name, and the snippet keeps the
  old one.
- **The GUID in the file of a viewpoint** if `markup.bcf` has another one for it.
- **All parts of `extensions.xsd`** except for the lists of values.
- **A second element where BCF has only one**, e.g. a second camera or a second topic in the same
  `markup.bcf`. The first one counts.
- **Empty elements**, and numbers, dates and truth values that cannot be read as such. They count as missing.
- **Digits that do not fit:** a number has about 16 of them, and a date nine after the second.
- **Comments and processing instructions** in the XML.

`notices` does not report what was lost, because it checks the document and not the file. It only reports what is
missing, e.g. a required date.

The form of the file can change without a change of the data:

- The library makes the names of all files. Only `files` keep their paths.
- GUIDs are in lower case, and colors in upper case.
- Dates have a time with seconds, and a colon in the time zone. If the file has only a date, the time is midnight, and
  `24:00:00` becomes the start of the next day.
- Numbers have no unnecessary digits: `1.50` becomes `1.5`, and `60.0` becomes `60`.
- The elements are in the order of the schema, and the encoding is UTF-8.
- Visible, selected and colored objects of BCF 2.0 are in the lists of BCF 2.1.

## Errors

`from_bcf`, `to_bcf`, `merge` and `from_json` raise a `bcf.Error`, which is a `ValueError`. Its text names the field that
cannot be written, or the file in the archive and, if it is known, the line:

```python
try:
    bcf.Document(version="2.1", topics=[bcf.Topic(title="Wall")]).to_bcf()
except bcf.Error as error:
    print(error)  # topics[0].guid: missing
```

`from_bcf` fails if

- the data is not a ZIP archive, or the archive is damaged or encrypted
- it contains neither a `bcf.version` nor a topic
- it has another version than 2.0, 2.1 and 3.0
- one of its XML files is truncated, is not correct XML, is nested too deeply or has a wrong root element
- the unpacked files together have more than 1 GiB, or their XML more than 5 million elements and attributes

`to_bcf` fails if a [notice](#see-what-is-missing-or-wrong) prevents writing, and `merge` if the documents have
different versions.

A value of a wrong type, such as `title=5`, is a `TypeError`, and a number that is too large for its field an
`OverflowError`. A `version` that the library cannot write is a `ValueError`, but no `bcf.Error`.

## Python details

### Types

| Rust | Python |
| --- | --- |
| struct | immutable class; the constructor takes keyword arguments |
| enum with content: `Camera` | one class per variant, e.g. `Camera.Perspective`, with the content in `value` |
| `Version::V2_1` | `str`, e.g. `"2.1"` |
| `NoticeKind`, `DifferenceKind` | `str` with the name, e.g. `"not allowed"` |
| `String`, also for GUIDs | `str` |
| `Number` | `float`; parameters also take `int` |
| `i32` | `int` |
| `bool` | `bool` |
| `DateTime` | `datetime` |
| `Data` | `bytes` |
| `Vec` | `tuple`; parameters take any sequence |
| `Error` | `bcf.Error`, a `ValueError` |
| `to_json` and `from_json` of the trait `Resource` | methods of the classes |

If a file states no time zone, the `tzinfo` of the date is `None`. The documentation of BCF 3.0 says that such a time is
in UTC. Python cannot compare it with a date that has a time zone, so replace it before you sort:

```python
def created(topic: bcf.Topic) -> datetime:
    date = topic.creation_date or datetime.min
    return date.replace(tzinfo=date.tzinfo or UTC)


newest = max(document.topics, key=created)
```

A `datetime` has six digits after the second, and some files have more. The library keeps them if it reads and writes
the file. They are lost if you pass the date on to another object, or pickle the document. BCF only has time zones with
whole minutes and up to 14 hours from UTC. A `datetime` with another one is converted to UTC.

Documents, their parts, notices and differences can be pickled, for example to send them to another process. The text of
`repr` shortens long lists and the contents of files.

### Performance

Reading a field copies its value, also images. In a loop, store large values such as `document.topics` in a variable.

The methods of `Document`, `to_json` and `from_json` release the GIL, so other threads can run in the meantime. `edit`,
`find_all` and `__replace__` do not. In `asyncio`, use a thread to avoid blocking the event loop:

```python
import asyncio


async def read(data: bytes) -> bcf.Document:
    return await asyncio.to_thread(bcf.Document.from_bcf, data)
```

## Rust

The names are the same as in Python, except for those in the [table](#types) above. The types of the model are in
the module `model`.

Documents are mutable, so `convert` and `merge` change the document itself and return only the changes or conflicts:

```rust
use std::error::Error;
use std::fs;

use bimrails_bcf::model::{Component, Topic};
use bimrails_bcf::{DateTime, Document, Resource, Version, find_all};

fn main() -> Result<(), Box<dyn Error>> {
    let mut document = Document::from_bcf(fs::read("clash.bcf")?)?;
    document.edit(|topic: &mut Topic| {
        topic.priority.get_or_insert_with(|| "Normal".to_owned());
        topic.modified_date = Some(DateTime::now());
    });
    for topic in &document.topics {
        let components = find_all::<Component>(topic);
        println!("{} objects: {}", components.len(), topic.to_json());
    }
    for change in document.convert(Version::V2_1) {
        println!("{change}");
    }
    for notice in document.notices() {
        println!("{notice}");
    }
    fs::write("copy.bcf", document.to_bcf()?)?;
    Ok(())
}
```

`edit` and `find_all` exist as methods of `Document` and as free functions, which also work on a part of a
document. Where Python takes the content of a `Camera`, Rust needs the variant, e.g.
`Camera::Perspective(camera)`. A `Vec<u8>` becomes `Data` with `into()`. `Data` is shared and not copied when a
document is cloned.

An `f64` becomes a `Number` with `into()`, and `get` returns it again. A text becomes a `DateTime` with `parse()`. Two of
them are only equal if they also have the same time zone, so compare their `timestamp_nanos()` to find out which one is
earlier.

The [documentation of the crate](../crates/bimrails-bcf/src/lib.rs) contains an example that writes a topic. For the
full Rust documentation, run `cargo doc --open -p bimrails-bcf` in the repository.
