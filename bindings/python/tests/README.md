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
- **Check each thing once.** Extend the strategy of a test before you add a second test that draws
  the same documents.
- **Let rare cases come up often.** A test only runs with 100 documents, so a case has to be in at least
  one of 20 of them. `--hypothesis-show-statistics` shows how many cases are given up. The reasons for
  the choices in these files:
  - No `filter` and no `assume`. A small part that is given up now and then removes most of the large
    documents.
  - First the kind of a part and its field are drawn, and then where it is. Otherwise, most changes
    would be in the many points and components.
  - Values come from small sets with special texts, e.g. `"0 "` or a blank one, so that two of them are
    often equal or only differ in what does not count.

## How the documents are drawn

[bcf_documents.py](bcf_documents.py) follows the official schemas and draws valid archives, from
almost empty ones to some with several topics, viewpoints, images and documents. It adds the
links between the files, which no schema describes, and files that BCF does not know. All tests use these
archives.

[bcf_model.py](bcf_model.py) treats the classes of the library as plain fields and values. It changes
documents in a few places, as a program of a user does.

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

Programs do not always follow the schemas. [bcf_variants.py](bcf_variants.py) changes the
archive in ways that do not change its meaning, and the library has to read the same document:

- elements, attributes and texts that BCF does not have, and a second title or date
- elements in another order, in a namespace, in lower case or instead of attributes
- some or all values of a list in the place where the other version has them
- GUIDs with braces, in upper case or without hyphens, and colors with `#`
- UTF-16, a byte order mark, comments and line breaks
- one more folder around all files, `\` in the paths and names in upper case
- images and documents whose paths start at the archive instead of the folder of the topic
- no `bcf.version`, no GUID in the topic, and a viewpoint that the topic does not mention

### Values without a meaning count as missing

The test puts random texts into a date, a number, an index and a truth value, e.g. `2026-02-29`,
`1,5` or `yes`. If XML Schema knows the text, the library has to read the same value. The same applies
to some other spellings: a date with a space or without seconds, `1.0` as an integer and `True` as a truth
value. Any other text counts as missing.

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

The JSON of each part has exactly the values that the part has, each in the field with the right name,
and follows the schema of the API. The test allows the lack of what only a server
knows, e.g. the `topic_guid` of a comment, and of what a BCF file can do without. After reading, the part
is the same except for the fields that the schema does not have, also if the text had unknown fields or
another order. Truncated JSON and wrong Base64 cause an error.

## Checking a file

Code: [test_checking_a_file.py](test_checking_a_file.py)

### Notices find all that is wrong

There are notices exactly for the fields with a wrong value and for the parts that lack a field
or have one too many. If one of them prevents writing, `to_bcf` raises an error with the first.
Otherwise the file has the content of the document.

[bcf_rules.py](bcf_rules.py) takes a valid archive and changes one element: it removes one or almost all
of its fields, or sets one to a value at the limit of what is allowed. The official schema decides which
of these changes are wrong. Then one more mistake is made in the document itself, e.g. a path that BCF
uses, a character that XML forbids or a GUID that occurs twice. Some of these rules are only in the
documentation of BCF, e.g. that a comment needs a text or a viewpoint. The same module checks what a
person should look at although BCF allows it, e.g. a comment on a viewpoint that does not exist.

## Working on a file

Code: [test_working_on_a_file.py](test_working_on_a_file.py)

### A change applies everywhere and to nothing else

A change to all comments, components or other parts reaches every one of them, in the whole
document or only in one part of it, and changes nothing else. The test makes the same change with
a few lines of Python and compares the results.

### Documents behave like values

A copy, a pickled document and one made from its fields or its printed form are equal to the
original. The same is true for notices. A document cannot be changed in place, and
`__replace__` changes only the given field.

### Mistakes in the code raise a type error

An unknown field, a value of a wrong type and a class that is not part of the model raise a
`TypeError`. So does a text in place of a list of texts.

## Comparing and merging copies

Code: [test_comparing_and_merging.py](test_comparing_and_merging.py)

### Copies are compared and merged

The test makes a few changes in the same kinds of parts of two copies: another value, the same time in
another time zone, or a list that is shorter or in another order. It writes each copy as a flat
table. The place of an entry in it consists of the names of the fields and of GUIDs, so that it does not
depend on the order.

`compare` returns exactly what is different between the tables, with the right paths, GUIDs and
texts. Of a part that is new, it only names the part and not each field in it.

The merged document contains everything that one of the copies has. Where both have another value, that
of the later change counts, and `merge` reports the other one. Documents and other parts that are not
mixed come from one of the copies as a whole, and viewpoints always from the first one. Merging the
same copy again or one that only has more blank texts changes nothing, and copies with different
versions cause an error.

## What is not tested

- **Whether a field has the right name.** The schema says what is allowed, not what it means.
- **Whether components exist in a model.** The library does not read models.
- **Requests to a server.** The library only reads and writes the JSON for them.
- **Threads.** The compiler already checks that they can share a document.
- **The text of the notices**, and whether one is `missing` or `not allowed` where the schema
  only says that a part is wrong.
- **Speed and very large files**, because tests with time limits fail at random on slow machines.
