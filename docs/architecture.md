# Architecture

The library is built like [BimRailsGAEB](https://github.com/scholz-solutions/BimRailsGAEB) and
[BimRailsIDS](https://github.com/scholz-solutions/BimRailsIDS), which do the same for other formats of the
construction industry. The main difference is that a BCF file is an archive with many files, and that the same content
also exists as JSON.

| Path | Content |
| --- | --- |
| `crates/bimrails-bcf` | the library |
| `crates/bimrails-bcf-derive` | derive macro for the `bcf` annotations of the model |
| `bindings/python` | Python package and all tests |

## One central model

There is one model for all versions of BCF and for the JSON of the BCF API. Each field of the types carries annotations
that say where it is located and which rules apply to it:

```rust
/// Identifier of one of the [`documents`](super::Document::documents).
#[bcf(
    path = "DocumentGuid",
    format = "guid",
    required = "3.0 !+url",
    forbidden = "+url"
)]
pub document_guid: Option<String>,
```

A field that is in another place in BCF 2.1 has two paths, e.g.
`path = "2.1: Comment | Topic/Comments/Comment"`. In JSON, its key is the name of the field, unless `json` says
something else. `json = ""` means that the API does not have it.

The derive macro `Bcf` turns the annotations into two tables with one entry per field:

| Table | Content | Used by |
| --- | --- | --- |
| `rules::Member` | what the field means: its name, when it is required or forbidden, how its text has to look, which numbers are allowed | `notices`, `convert`, `compare`, `node`, `xml`, `json` |
| `xml::binding::Binding` | where the field is in both versions of the XML and in the JSON; it refers to the `Member` | `xml`, `json` |

The code contains no list of the fields. The exceptions are:

- the rules that compare several parts of a document, in `notices`
- the values with another meaning in each version, in `convert`
- the fields of the parts that are merged [field by field](#merging-two-documents), in `merge`
- the elements that the archive needs to [put its files together](#one-tree-for-all-files)

A type and its annotations have three forms:

| Rust type | In the file |
| --- | --- |
| struct, e.g. `Topic` | an element, whose fields are attributes and children |
| enum whose variants have a `path`, i.e. `Camera` | a choice between elements |
| enum whose variants have a `value`, i.e. `Version` | a text from a list |

A struct with the annotation `resource` also gets `to_json` and `from_json`.

The derive crate explains the annotations at the place that reads them:

- those of a [field and of a variant](../crates/bimrails-bcf-derive/src/annotations.rs)
- the [conditions](../crates/bimrails-bcf-derive/src/condition.rs), such as `3.0 !+url` above

## How to change something

**Add a field or a type:** put it at the place that the schemas demand, with its comment and annotations: the
order of the fields is the order in the XML. Where the two versions or the wrapping elements need another order,
`FIRST` in [`xml/write.rs`](../crates/bimrails-bcf/src/xml/write.rs) lists the elements that come first. Reading,
writing, JSON, `edit`, `notices`, `convert`, `compare` and the Python class follow from the annotations. `merge` names
the fields of some types, and the compiler complains if one is missing there. Run `just stubs`, and update:

- the [diagram](model/README.md) and the [structure](bcf/structure.md)
- the example, which has to use every type
- in the tests, `FIELDS` in `bcf_rules.py`, and the names in `bcf_xml.py` if the field is a GUID, a date, a number, or
  true or false

**Add a rule:**

- If it is about one field and the other fields of its struct, use `required`, `forbidden` or `blank`. The last one is
  for elements that the schema requires but that can be empty: `notices` reports them, and they do not prevent writing.
- If it is about the form of a text, use `format`. A new form is a variant of `Format` with its check
  and its name. `tidy` can bring a text into this form, but only if it can have no other meaning.
- If it is about which numbers are allowed, use `range`, which works in the same way with the variants of `Range`.
- If it compares several parts of a document, or looks into a file, it needs code in `notices`. This is the case for
  repeated GUIDs, references, the paths of additional files and the type of an image.

The tests take the rules of the schemas from the schemas. Add any other rule with its source to
[`bcf_rules.py`](../bindings/python/tests/bcf_rules.py), with which they check `notices`, and to the
[list](bcf/structure.md#rules-outside-of-the-schema).

**Add a version:** `Version` gets a variant, each `Binding` another path, and `VERSIONS` in the derive crate another
name. The compiler finds the other places in the archive, because they use `match`. The exceptions are single
comparisons with a version, so search for `Version::`.

## Modules of the library

Each module has one reason to change:

| Module | Content | Changes with |
| --- | --- | --- |
| `model` | the types with their annotations | the content of BCF |
| `rules` | evaluates the conditions of the annotations | the syntax of the conditions |
| `format` | checks and corrects how a text has to look, and checks which numbers are allowed | the rules of BCF for texts and numbers |
| `number`, `date_time` | the types for numbers and dates | how numbers and dates are written |
| `node` | finds and changes values at any depth | what callers need for editing |
| `data` | the content of a file, shared between copies | how large contents are stored |
| `error` | the only error type | how errors are reported |
| `notices` | finds what is missing or wrong in a document | what people should be told |
| `convert` | changes a document to another version | the differences between the versions |
| `compare` | finds what is different between two documents | when two parts count as the same |
| `merge` | puts two documents together | which of two values counts |
| `xml` | trees of elements: parses and writes them, and turns them into the model and back with the tables of the derive macro | XML and what programs make of it |
| `json` | the JSON of the BCF API | JSON and the API |
| `archive` | the ZIP archive, its files and their names, BCF 2.0 and `extensions.xsd` | the files of an archive |

All modules build on `rules`, `format`, `node`, `data`, `number`, `date_time` and `error`, never the other way round.
`archive`, `notices`, `convert`, `compare` and `merge` build on `model` and work on it, not on XML or JSON. `archive` and
`json` use `xml`, which does not know the model. The `layers` hooks in
`.pre-commit-config.yaml` check this. The code generated by the derive macro is the only connection from the
model to `xml` and `json`.

Some of these relations are less obvious:

- **`json` uses `xml`.** JSON is read into the same tree of elements, so that one function reads both forms into the
  model. Writing is separate, because XML has an order and empty elements, and JSON has types for numbers and lists.
- **`archive` uses `notices`**, but only through the method of `Document`, because `to_bcf` refuses a document that
  would not be valid.
- **`convert` uses `notices`** only for the type `Notice`, with which it reports its changes. It does not check the
  document.
- **`merge` uses `compare`** to find the parts that belong together and to describe the conflicts, so both functions have
  the same idea of what the same part is.

Code that changes for the same reason belongs together, however long the file gets. Split a module or
type when its parts change for different reasons, not because of its size:

- **Together:** a `Viewpoint` contains the entry in the markup and the content of its own XML file. For people, it is
  one thing.
- **Together:** both versions of BCF have the same types, with conditions for the fields that only one of them has. The
  official schemas are separate.
- **Apart:** `DocumentFile` and `ArchiveFile` are both files in the archive, but topics can refer only to the first one.
- **Apart:** `Point` and `Direction` have the same three fields, but a direction has no place.

## Decisions

### Read tolerantly, report, write strictly

The library does not contain the XSD of BCF. It has three separate steps around the central model:

1. `from_bcf` reads into the model. It accepts elements in any order and in the form of any version, ignores unknown
   ones and keeps texts and numbers that BCF does not allow, because a program can only help to correct a file that it
   can open. It does not repair XML: the errors of `quick-xml` are passed on with the line.
2. `notices` compares the model with the rules of its version. What the writer corrects anyway, such as a GUID in upper
   case, is no notice. It stores no result, so nothing has to be updated when the document changes. `Notice` is
   the only type for hints. If there is no result at all, that is an `Error`.
3. `to_bcf` writes the names and the order of the schemas as Canonical XML 1.0 with indentation, so the same document
   always gives the same bytes. It fails if a notice says `prevents_writing`.

The third step is stricter than in BimRailsIDS, which also writes unfinished documents. An IDS file can be stored
while somebody is still working on it. A BCF file is made to be sent, and the other program may reject all of its
topics because of one that is wrong. So that tolerance and strictness fit together, nearly all fields are optional in
the model.

The library makes no decision about the content for the user. It does not invent a missing date and does not limit an
angle. The [guide](guide.md#repair-a-document) shows how a program can do it.

Only the tests and the example use the official schemas, to prove that the written files are valid. They download them,
because their [licence](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/LICENSE) does not fit that of this
repository.

### One tree for all files

The XML of a topic is spread over several files, and which field is in which file depends on the version. The
annotations of the model do not know this. `archive` first puts all files into one tree of elements: a viewpoint's own
XML becomes a child of its entry in the markup, and the content of an image is attached to the element that names it.
Then the tables read this tree like a single XML file. For writing, the model becomes the same tree, and `archive`
takes it apart, makes the names of the files and writes each part.

This has a price: `archive` contains the names of some elements, e.g. `Markup`, `Viewpoints` and `Bitmaps`. In
return, the model and the tables stay free of files.

### Old versions

BCF 2.0 has no version in the model. `archive/legacy.rs` changes its elements into those of BCF 2.1 before the model
is read. The elements decide what is changed, and not the version that the file states, because some programs state
another one than they write. For the same reason, a field that is not in the place of its version is also searched in
that of the other one.

Some values of BCF 2.0 have [no place in the model](guide.md#what-gets-lost). BCF 1.0 is not
supported. Its files have no `bcf.version` and are read as if they were BCF 2.1.

### Types for numbers and dates

Programs calculate with coordinates and sort by dates, so these are not texts in the model. A number, a date or a truth
value that cannot be read as such counts as missing. `notices` then reports it if the field is required, but cannot say
what was in the file.

| In the schema | In the model | Why |
| --- | --- | --- |
| `xs:double` | `Number` | It is an `f64`, as the schemas define it. The type of its own is there because an `f64` has neither `Eq` nor `Hash`, which all types of the model have. |
| `xs:int` | `i32` | It has the same limits. |
| `xs:dateTime` | `DateTime` | see below |

The standard library of Rust has no type for a date with a time zone. A type from another crate would be part of the
public interface, so each major version of that crate would be a breaking change of this library. `DateTime` is small,
because it only reads and writes texts and tells which time is earlier. It keeps what files contain: some have no time
zone, and some have seven digits after the second. The time zone is not converted to UTC, so that a file that is read
and written keeps its dates.

A type can change the form of a value but, apart from digits that do not fit, not its meaning: `1.50` becomes `1.5`.
GUIDs and colors are texts, whose form `format` only changes if they have exactly one meaning, e.g. a GUID in upper case.

### Converting to another version

The model is the same for all versions, so a conversion has little to do:

1. Rewrite what has another meaning in the other version. These are only the angle and the aspect ratio of a camera, and
   the default of the visibility.
2. Leave out the fields that the annotation `forbidden` does not allow in this version, and give texts the form of the
   annotation `format`.
3. Set `version`. The writer then takes the names and places of the elements from the other paths of the annotations.

The first two steps return a `Notice` for each change that a person should know about. What the version requires is left
to `notices`, because only the caller can say, for example, which type a topic has. The aspect ratio 1.0 is the only value
that is made up: the documentation of BCF 3.0 prescribes it.

### Merging two documents

`merge` takes two documents, and not the one that both come from, because a program often gets a file without knowing from
which one it was made. This has two consequences:

- A part that only one document has is kept. It could also have been deleted in the other one.
- If a field has different values, both could have been changed. The later change of the topic or comment counts, and the
  other value is returned as a conflict.

Topics, comments, the project and the extensions are merged field by field. Everything else is taken as a whole from one
of the documents, because half of one camera with half of another one would show a view that nobody has made. A viewpoint
must not change after others have seen it, so the one of the document on which `merge` is called counts. If a program has
converted a copy to BCF 2.1 and back, this also keeps the original camera.

A document of BCF 2.1 has no GUID in the file unless its folder is named by one. `archive` then derives it from the path
and the content. The same plan in two files becomes one document when they are merged, and two different plans with the
same name stay two.

A conflict has the type `Difference`, like the result of `compare`: from the value that was left out to the one that
counts.

### No connection to a server

`to_json` and `from_json` are the only part of the BCF API in the library. Signing in, addresses and
pages differ between servers and need a network, which other packages can do. The types of the API that have no
counterpart in a file, such as events, are left out.

## Breaking changes

A new field or variant in the model is a breaking change, like a changed or removed name, because Rust
users construct its structs and match its enums. `NoticeKind` is `#[non_exhaustive]`, so a new kind of notice breaks
nobody.

## Python bindings

The library does not depend on Python. In `bindings/python`:

- `build.rs` reads the source code of the library. It generates a Python class for each type of the model, for a notice
  and for a difference, and the module that contains them. The value lists are `str`.
- `src/bridge.rs` converts values between Rust and Python.
- `python/bimrails_bcf/__init__.py` contains the exception `Error`, and `edit` and `find_all` with their types.
- `src/document.rs` wraps the methods of a document. `src/functions.rs` wraps the free functions.
- `_core.pyi` is generated from the compiled module by `just stubs`. CI fails if it is out of date.

Python objects are immutable because PyO3 copies a field when it is read. With mutable objects, a
change to `document.project.name` would only affect the copy and be lost without an error.
