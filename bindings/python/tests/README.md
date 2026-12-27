# Tests

An architect sends a BCF file with open issues, an engineer answers with comments, and both rely
on what is in the file. These tests check that they can: nothing in it gets lost, its errors
are found, and the result follows the official schemas. They cover BCF 2.0, 2.1 and 3.0. The
[documentation of the format](../../../docs/bcf/README.md) explains the terms.

## Running the tests

```bash
just test  # less than a minute on four cores
just fuzz  # ten times as many documents

# A quick check:
uv run pytest bindings/python --examples 10
```

The first run downloads the official schemas of BCF and of the BCF API from GitHub, because their
licence does not fit that of this repository. The commits and checksums are pinned in
[bcf_schema.py](bcf_schema.py).

Every run draws new documents, also in CI. A pull request can therefore fail because of an
error that was already there. The error is still real, so please report or fix it. The
output shows the smallest document that causes it and a line starting with
`@reproduce_failure`, which
[repeats this case](https://hypothesis.readthedocs.io/en/latest/tutorial/replaying-failures.html)
on another computer.

## Rules for new tests

- **Use Hypothesis only.** [Hypothesis](https://hypothesis.readthedocs.io) draws files
  and documents, and searches for one that breaks a rule. Handwritten
  examples only cover the cases that somebody thought of.
- **Test what matters to users**, in the words of the domain. A test that can only be
  explained with the code does not belong here.
- **Prefer a few tests with a wide scope** to many that check a detail.
- **Compare with the official rules**, not with our own understanding of them.

## How the documents are drawn

[bcf_documents.py](bcf_documents.py) follows the official schemas and draws valid archives, from
almost empty ones to some with several topics, viewpoints, images and documents. It adds the
links between the files, which no schema describes, and files that BCF does not know.

[bcf_drafts.py](bcf_drafts.py) builds documents from the classes of the library, as a program
of a user does. Some of them follow all rules. Each of the others breaks only one kind of
rule, so that no error hides another one.

[bcf_xml.py](bcf_xml.py) reads an archive with `zipfile` and lxml. It puts the files into the
places where others name them, so that two archives can be compared whose files have
different names.

## Exchanging a file

Code: [test_exchanging_a_file.py](test_exchanging_a_file.py)

### Nothing in a file is lost

A valid archive has the same content after it is read and written again. The test compares every
element, attribute, text, image and additional file. A file of BCF 2.0 becomes one of BCF 2.1,
and the test converts the original by the documentation of BCF 2.0.

The written XML follows the official schemas and is canonical, and the same document always
results in the same bytes. Each topic has an entry for its folder. In BCF 2.1, the first
file with a viewpoint of a topic is called `viewpoint.bcfv`, because some programs only read
this one.

### Unknown content does no harm

The test adds up to five elements, attributes and texts that BCF does not have. The library
ignores them and reads the rest as before. Of a repeated element, it reads the first one.

### Other ways to write a file are accepted

Programs do not always follow the schemas. [bcf_variants.py](bcf_variants.py) changes a
valid archive in ways that do not change its meaning, and the library has to read the
same document:

- elements in another order, in a namespace, in lower case or instead of attributes
- the lists of BCF 3.0 in a file of BCF 2.1, and the other way round
- GUIDs with braces, in upper case or without hyphens, dates with a space, `1.0` as an integer,
  `True` as a truth value and colors with `#`
- UTF-16, a byte order mark, comments and line breaks
- one more folder around all files, `\` in the paths and names in upper case
- no `bcf.version`, no GUID in the topic, and a viewpoint that the topic does not mention

### Values without a meaning count as missing

The test puts random texts into a date, a number, an index and a truth value, e.g. `2026-02-29`,
`1,5` or `yes`. If XML Schema knows the text, or would know it in the tidy form of the last test,
the library has to read the same value. Any other text counts as missing.

### A file can be converted

A document in the other version has the same values, except for those that this version does not have
or that mean something else there. The test checks the angles of the cameras by comparing the
width and the height of the picture. The library has to report exactly these changes. A
converted document only lacks what a person has to decide, and if it lacks nothing, its file follows
the schemas of the other version. A document of BCF 2.1 is the same after it is converted to BCF 3.0
and back.

### A damaged file does no harm

A file that ends too early causes an error, and so does another version such as 1.0. The
library does not repair XML: it passes on the errors of the XML parser with the name of the
file. Elements that are nested too deeply are an error, because Python cannot catch a stack
overflow. Any other damage causes an error too, or the rest is read and can be saved.

### The JSON is that of the BCF API

The JSON of each part has exactly the fields and values that the part has, and follows the schema
of the API. The test allows the lack of what only a server knows, e.g. the `topic_guid` of a
comment, and of what a BCF file can do without. After reading, the part has the same JSON, also
if the text had unknown fields or another order. Truncated JSON and wrong Base64 cause an error.

## Checking a file

Code: [test_checking_a_file.py](test_checking_a_file.py)

### Notices find all that is wrong

There are notices exactly for the fields with a wrong value and for the parts that lack a field
or have one too many. If one of them prevents writing, `to_bcf` raises an error with the first.
Otherwise the file has the content of the document.

[bcf_rules.py](bcf_rules.py) writes each document as XML in the simplest way, also if it is
wrong, and the official schemas decide. Some rules are only in the documentation of BCF, e.g.
that a comment needs a text or a viewpoint. Others follow from the archive: two files
cannot have the same path. The same module checks what a person should look at although BCF
allows it, e.g. a comment on a viewpoint that does not exist.

The documents also contain numbers at the limits of what is allowed, and GUIDs, colors and paths that
are put together at random, and many of these are wrong.

## Working on a file

Code: [test_working_on_a_file.py](test_working_on_a_file.py)

### A change applies everywhere and to nothing else

A change to all comments, components or other parts reaches every one of them, in the whole
document or only in one part of it, and changes nothing else. Inner parts come before those that
contain them. The test makes the same change with a few lines of Python and compares the results.

### Documents behave like values

A copy, a pickled document and one made from its fields or its printed form are equal to the
original. The same is true for notices. A document cannot be changed in place, and
`__replace__` changes only the given field.

### Mistakes in the code raise a type error

An unknown field, a value of a wrong type and a class that is not part of the model raise a
`TypeError`. So does a text in place of a list of texts.

### Threads can share a document

Several threads read, change and write the same document at the same time, with the same
results as one thread.

## Comparing and merging copies

Code: [test_comparing_and_merging.py](test_comparing_and_merging.py)

The tests draw a document and change its copies: other values, other parts, and lists that are
shorter or in another order. They write each document as a flat table. The place of an entry in it
consists of the names of the fields and of GUIDs, so that it does not depend on the order.

### All differences are found

`compare` returns exactly what is different between the tables, with the right paths, GUIDs and
texts. Of a part that is new, it only names the part and not each field in it.

### Copies can be merged

The merged document contains everything that one of the copies has. Where both have another value, that
of the later change counts, and `merge` reports the other one. Documents and other parts that are not
mixed come from one of the copies as a whole, and viewpoints always from the first one. Merging the same copy again changes
nothing, and copies with different versions cause an error.

## What is not tested

- **Whether a field has the right name.** The schema says what is allowed, not what it means.
- **Whether components exist in a model.** The library does not read models.
- **Requests to a server.** The library only reads and writes the JSON for them.
- **The text of the notices**, and whether one is `missing` or `not allowed` where the schema
  only says that a part is wrong.
- **Speed and very large files**, because tests with time limits fail at random on slow machines.
