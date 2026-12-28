# Structure

This page describes the content of a file with the names of the library. The documentation of
[BCF 3.0](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md) and
[BCF 2.1](https://github.com/buildingSMART/BCF-XML/blob/release_2_1/Documentation/README.md) explains the content in
detail.

## Parts of a file

```mermaid
flowchart TD
    document[Document] --> project[Project: identifier, name]
    document --> extensions[Extensions: types, statuses, labels, people, …]
    document --> documents[DocumentFile: plans and other documents]
    document --> topic[Topic: title, status, person, dates, …]
    topic --> model[ModelFile: which models it is about]
    topic --> comment[Comment: author, date, text]
    topic --> viewpoint[Viewpoint: snapshot, camera, objects]
    comment -. refers to .-> viewpoint
    topic -. refers to .-> documents
```

The file is a ZIP archive. These are its files in BCF 3.0, and where the library has their content:

| File in the archive | In the library |
| --- | --- |
| `bcf.version` | `Document.version` |
| `project.bcfp` | `Document.project` |
| `extensions.xml` | `Document.extensions` |
| `documents.xml` and the folder `Documents` | `Document.documents` |
| `<GUID of the topic>/markup.bcf` | `Topic` with its comments |
| `<GUID of the topic>/*.bcfv` | `Viewpoint`, one file for each |
| `<GUID of the topic>/*.png` and `*.jpg` | `Viewpoint.snapshot` and `Bitmap.image` |
| all others | `Document.files` and `Topic.files` |

You do not have to know these names. The library makes them when it writes a file.

## Topics

- `guid`, `title`, `creation_date` and `creation_author` are required, and in BCF 3.0 also `topic_type` and
  `topic_status`.
- `topic_type`, `topic_status`, `priority`, `labels`, `assigned_to` and `stage` are texts. `extensions` lists the
  ones that a project uses. `notices` does not check whether the topics use them.
- `server_assigned_id` is the number that a server shows to people. Only the server
  [sets it](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#topic).
- `index` for the order of the topics is deprecated in BCF 3.0.
- `related_topics` contains only GUIDs. It does not say how the topics are related.
- `model_files` names the models that a person has to open.
- `bim_snippet` is data for a program, e.g. an IFC file with the proposed openings.

A comment needs a text, a viewpoint or both.

## Viewpoints

| Field | Content | Worth knowing |
| --- | --- | --- |
| `snapshot` | a picture of the view, PNG or JPEG | People without a program for models see only this. The longer side should have [at most 1500 pixels](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#topic-folder-structure-inside-a-bcfzip-archive). |
| `camera` | `OrthogonalCamera` or `PerspectiveCamera` | BCF 3.0 requires exactly one if there is more than a snapshot. |
| `selection` | the objects that the topic is about | |
| `visibility` | which objects are shown | see [below](#visibility) |
| `coloring` | other colors for some objects | Eight digits start with the transparency: `80FF0000` is a red at about half strength. |
| `lines` | lines in the model | |
| `clipping_planes` | planes that cut the model | `direction` points to the side that is [removed](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#clippingplanes-optional). |
| `bitmaps` | images in the model | `location` is their centre. |

Lengths are in metres and angles in degrees, whatever units the model has. The points are in the coordinates of the
IFC model. If several models have different ones, BCF does not say which counts
([issue 398](https://github.com/buildingSMART/BCF-XML/issues/398), open in December 2026).

An object is a `Component`. Its `ifc_guid` has 22 characters and is not a GUID like that of a topic. If an object has
none, `authoring_tool_id` and `originating_system` say which one it is in the program that it comes from.

### Visibility

A viewpoint does not list every object. `visibility` works in
[three steps](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#applying-visibility):

1. `default_visibility` applies to all objects.
2. `spaces_visible`, `space_boundaries_visible` and `openings_visible` decide about these three classes. In BCF 3.0,
   they are `false` if they are missing, so `default_visibility=True` alone does not show the spaces.
3. The opposite applies to the `exceptions`.

| Goal | `default_visibility` | `exceptions` |
| --- | --- | --- |
| show everything except for spaces, their boundaries and openings | `True` | none |
| hide some objects | `True` | these objects |
| show only some objects | `False` | these objects |

Choose the shorter list. A program should warn a person if a list has more than 1000 objects. A hidden storey does not
hide the walls in it, but a hidden curtain wall hides its parts.

## Versions

| | 2.0 | 2.1 | 3.0 |
| --- | --- | --- | --- |
| type and status of a topic | optional | optional | required |
| creation date and author of a topic | optional | required | required |
| `due_date`, `stage` | no | yes | yes |
| `server_assigned_id` | no | no | yes |
| empty texts | allowed | allowed | not allowed |
| snapshot | PNG | PNG | PNG or JPEG |
| GUIDs | upper or lower case | upper or lower case | lower case |
| visible objects | an attribute of each object | default and exceptions | default and exceptions |
| camera | none, one or both kinds | none, one or both kinds | exactly one |
| `field_of_view` | 45 to 60 | 45 to 60, horizontal | between 0 and 180, vertical |
| `aspect_ratio` | no | no | required |
| `extensions` | a schema, `extensions.xsd` | a schema, `extensions.xsd` | `extensions.xml` |
| documents | any path in the archive | any path in the archive | listed in `documents.xml`, with a `description` |

The library has one model for all versions: `Document.version` says which rules apply, and `notices` reports what does
not fit them. The [guide](../guide.md#change-the-version) shows a conversion.

## File and API

The BCF API has the same topics in JSON. Its version 3.0 differs from the file in these points:

| | File | API |
| --- | --- | --- |
| type and status of a topic | required | [optional](https://github.com/buildingSMART/BCF-XML/issues/397) (open in December 2026) |
| comments, viewpoints, documents, related topics | parts of the topic | [resources with their own addresses](https://github.com/buildingSMART/BCF-API/tree/release_3_0#3-bcf-services) |
| author and date of a topic or comment | in the file | set by the server |
| history | no | [events](https://github.com/buildingSMART/BCF-API/tree/release_3_0#39-topics-events-services) |
| what a person may do | no | [`authorization`](https://github.com/buildingSMART/BCF-API/tree/release_3_0#12-authorization) |

## Rules outside of the schema

A file can be valid by the schemas and still be wrong. The source of these rules is the
[documentation of BCF 3.0](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md), unless the
table says something else.

`notices` reports a violation of these:

| Rule | Prevents writing |
| --- | --- |
| No two topics and no two documents have the same GUID, because it is the name of their folder or file. | yes |
| No two comments or viewpoints of a topic have the same GUID (our reading). | no |
| A comment has a text or a viewpoint. | in BCF 3.0 |
| A reference to a document has either a GUID or an address. | yes; in BCF 2.1 only if it has both |
| The viewpoint of a comment and the document of a reference exist in the file. | no |
| A snapshot is a PNG or JPEG. In BCF 2.1, a JPEG is not reported, although its documentation only names PNG. | no |
| Additional files do not have the path of a part of BCF or of another file or folder, and no `:` in it (rule of the library). The same applies to the names of documents in BCF 2.1. | yes |

`notices` does not check these:

| Rule | Why |
| --- | --- |
| The types, statuses, labels and people are in the `extensions`. | The project decides whether its lists are complete. In BCF 2.1, `extensions.xsd` is a schema, and a program that uses it rejects other values. |
| The objects exist in the models. | The library does not read models. |
| Related topics exist in the file. | They may be in another file. |
| The direction and the up vector of a camera are not zero and not parallel. | not implemented |
| An object has an `ifc_guid` or an `authoring_tool_id`. | not implemented |
| A snapshot has at most 1500 pixels, and a list at most 1000 objects. | These are recommendations. |
| The file of a BIM snippet is in the archive if `is_external` is not `True`. | not implemented |

## Contradictions in the sources

| Topic | Sources | In the library |
| --- | --- | --- |
| time zone without a colon, `+0200` | The documentation allows it. The type `xs:dateTime` of the schema does not. | is read, and written as `+02:00` |
| date without a time zone | ISO 8601 means the local time. The documentation of BCF 3.0 names this and says UTC. That of 2.1 says nothing. | stays as it is |
| due date | It is a date with a time, but people use it as a date, so it [can move by a day](https://github.com/buildingSMART/BCF-XML/issues/346) between time zones (open in December 2026). | a date and time |
| angle of the camera in BCF 2.1 | The schema allows 45 to 60. The documentation says that programs should expect any angle from 0 to 360. | is read; `notices` reports it, and it prevents writing |
| exceptions of the visibility | The steps above invert what the hints say. A table in the same documentation looks only at `default_visibility` ([issue 395](https://github.com/buildingSMART/BCF-XML/issues/395), open in December 2026). | keeps the values and does not interpret them |
| name of the folder of a topic | It is the GUID of the topic, but an official test case had [another one](https://github.com/buildingSMART/BCF-XML/issues/358). | reads the GUID in `markup.bcf`, and writes the folder with this name |

## Obligations of programs

| Obligation | What the library does | What your program has to do |
| --- | --- | --- |
| [Do not change a viewpoint](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#viewpoints), because comments refer to it. | It does not prevent a change. | Add a viewpoint with another GUID. |
| Do not set or change `server_assigned_id`. | It keeps the value. | Show it, but do not let people edit it. |
| [Ignore unknown content](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md#additional-document-properties) without an error. | It does this. Unknown elements are [lost](../guide.md#what-gets-lost), unknown files are kept. | Keep the original file if it may contain more. |
| Use `/` and entries for the folders in the archive. | `to_bcf` does this. | |
| Help people to find the models of a topic, because an IFC file has no unique identifier. | It has the names in `model_files`. | Let people choose the model for each one. |
