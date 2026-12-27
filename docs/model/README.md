# Model

This diagram shows the entities of the model and how they relate. The document (green) contains everything
else. The parts of a viewpoint are blue. A line means that one object contains the other, and a dotted line that it
refers to it by its GUID.

All types and fields are described in the
[Python API](../../bindings/python/python/bimrails_bcf/_core.pyi) and in the Rust documentation
(`cargo doc --open -p bimrails-bcf`). The [glossary](../bcf/README.md#glossary) explains the terms. To
find the field for an XML element, search for the name of the element in the
[source of the model](../../crates/bimrails-bcf/src/model).

```mermaid
erDiagram
    direction LR
    classDef root fill:#d3f9d8,stroke:#2b8a3e,color:#1b1b1b
    classDef view fill:#d0ebff,stroke:#1971c2,color:#1b1b1b
    Document:::root {
    }
    Viewpoint:::view {
    }
    Visibility:::view {
    }
    Coloring:::view {
    }
    Component:::view {
    }
    Camera:::view {
    }
    OrthogonalCamera:::view {
    }
    PerspectiveCamera:::view {
    }
    Line:::view {
    }
    ClippingPlane:::view {
    }
    Bitmap:::view {
    }
    Document ||--o| Project : has
    Document ||--|| Extensions : has
    Document ||--o{ Topic : has
    Document ||--o{ DocumentFile : has
    Document ||--o{ ArchiveFile : has
    Topic ||--o{ ModelFile : has
    Topic ||--o| BimSnippet : has
    Topic ||--o{ DocumentReference : has
    Topic ||--o{ Comment : has
    Topic ||--o{ Viewpoint : has
    Topic ||--o{ ArchiveFile : has
    Topic }o..o{ Topic : "related to"
    DocumentReference }o..o| DocumentFile : "refers to"
    Comment }o..o| Viewpoint : "refers to"
    Viewpoint ||--o{ Component : selection
    Viewpoint ||--o| Visibility : has
    Viewpoint ||--o{ Coloring : has
    Viewpoint ||--o| Camera : has
    Viewpoint ||--o{ Line : has
    Viewpoint ||--o{ ClippingPlane : has
    Viewpoint ||--o{ Bitmap : has
    Visibility ||--o{ Component : exceptions
    Coloring ||--o{ Component : has
    Camera ||--o| OrthogonalCamera : is
    Camera ||--o| PerspectiveCamera : is
```

- A `Camera` is exactly one of `OrthogonalCamera` and `PerspectiveCamera`.
- `Point` and `Direction` are left out. The cameras, `Line`, `ClippingPlane` and `Bitmap` contain them.
- An `ArchiveFile` is a file that BCF has no field for. In a `Topic`, it is in the folder of the topic.
- The model has the form of BCF 3.0. In files of BCF 2.1, the comments and viewpoints are next to the topic and not in
  it, the documents have no list, and the `Extensions` are a schema.
- An element that only groups others has no type of its own, e.g. `Header` and `Components`. Its children are fields of
  the type above it.
- The JSON of the BCF API has the names of the fields, except for those in the next table. The
  [guide](../guide.md#exchange-topics-with-a-server) lists what it does not contain.

| Field | In the JSON |
| --- | --- |
| lists of the `Extensions` except `users` | in the singular, e.g. `topic_type` |
| `selection`, `visibility` and `coloring` of a viewpoint | inside of `components` |
| `spaces_visible` and the other two of a `Visibility` | inside of `view_setup_hints` |
| `camera` | `orthogonal_camera` or `perspective_camera` |
| `snapshot` | `snapshot`, with the image as Base64 in `snapshot_data` |
| `image` of a `Bitmap` | `bitmap_data`, as Base64 |
