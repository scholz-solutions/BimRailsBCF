# The house of Max Mustermann

The family house of Max Mustermann has four IFC models: architecture, structure, heating with plumbing and
ventilation, and electricity. After the first check of all models together, the architect and the engineers
exchange what they have found as a BCF file.

```bash
just example
```

This needs the [setup](../../CONTRIBUTING.md#setup) of the repository. [`house.py`](house.py) contains the
topics, and [`__main__.py`](__main__.py) writes them to `output/`. The program stops with an error if a file is
not valid by the official schemas, if its content changes when it is read, or if a type of the library was not
used. It downloads the schemas from the repository of buildingSMART, so it needs the internet.

The topics are made up, and there are no models for them. The pictures have only one color.

## The files

| File | Content |
| --- | --- |
| `house.bcf` | the three topics after the meeting, as BCF 3.0 |
| `house-answered.bcf` | the same after the HVAC engineer has answered one of them |
| `house-answered-2.1.bcf` | the same as BCF 2.1, for programs that do not read BCF 3.0 |

## The topics

| Topic | From | To | What it shows |
| --- | --- | --- | --- |
| Ventilation duct runs through a beam | architect | HVAC engineer | a clash: only the two objects are visible, the duct is red, and a clipping plane removes the storey above |
| Opening for the heating pipe | HVAC engineer | structural engineer | a request with a BIM snippet, whose file is in the folder of the topic; a line and an image mark the place; the topic refers to the first one |
| No smoke detector in the bedroom | architect | electrician | a remark with a reference to a document in the file |

## How it is done

| Task | In the example |
| --- | --- |
| Show two objects and hide everything else. | `default_visibility=False`, with the two objects as `exceptions` |
| Also show the rooms, which are hidden without this field. | `spaces_visible=True` |
| Say which models a person has to open. | `model_files` with the names of the IFC files |
| Answer a topic. | `answered` adds a comment, changes the status and the person, and sets `modified_date` and `modified_author` |
| See what an answer changes. | `HOUSE.compare(answer)` lists the differences |
| Give a topic to a program that only reads BCF 2.1. | `answer.convert("2.1")` leaves out what BCF 2.1 does not have, and calculates the horizontal angles of the cameras from the vertical ones |

`house.py` makes the GUIDs from names, so that the example always writes the same files. A program for real
topics uses `uuid.uuid4()`.
