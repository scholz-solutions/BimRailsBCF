# BCF

BCF (BIM Collaboration Format) is a file format of buildingSMART. A BCF file has the extension `.bcf` or
`.bcfzip` and is a ZIP archive with XML files and images. It contains messages about building models in the format
IFC: what is wrong or open, where, who takes care of it, and what the others say.

This documentation explains what the files are for and what they contain. The source is the
[repository of the standard](https://github.com/buildingSMART/BCF-XML) with the schemas, the documentation and the
test cases (branches `release_2_0`, `release_2_1` and `release_3_0`, 2026-12-27), and for the JSON the
[repository of the BCF API](https://github.com/buildingSMART/BCF-API/tree/release_3_0). Other sources are linked where
they are used. Where this documentation interprets a source, it says "our reading".

1. [Context](context.md): who uses the files, and which contracts and standards are around them
2. [Structure](structure.md): the parts of a file, the differences between the versions, and the rules that the schemas
   do not contain

## The basic idea

A file is a list of **topics**. Each one is about one thing: a clash, a question, a request. A topic has:

1. **Information about it:** title, type, status, priority, dates, and the person who has to resolve it.
2. **Comments**, in which people discuss it.
3. **Viewpoints:** a picture, a camera, and lists of objects in the models that are selected, hidden or colored. A
   program that has the models can show the same view.

A file does not contain the models. It refers to objects by their IFC GUIDs, so the receiver needs the same models.

This topic has only the required information. It is the file `markup.bcf` in the folder of the topic:

```xml
<Markup>
  <Topic Guid="0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11" TopicStatus="Open" TopicType="Clash">
    <Title>Duct runs through a beam</Title>
    <CreationDate>2026-12-01T09:30:00+01:00</CreationDate>
    <CreationAuthor>anna@example.com</CreationAuthor>
  </Topic>
</Markup>
```

## What BCF can and cannot do

BCF is for passing on issues between programs and companies. It is not made for:

| Not possible | What the sources say |
| --- | --- |
| changes of the model | The author changes the model in the program that it was made with, and sends a new IFC file (our reading). |
| a record of who changed what | A topic names only who created it and who changed it last. A proposal for a history was [closed](https://github.com/buildingSMART/BCF-XML/issues/97). A server [has events](https://github.com/buildingSMART/BCF-API/tree/release_3_0#39-topics-events-services) for it. |
| steps and permissions | A file can list the statuses of a project, but not which one follows which, or who may set it. A server [can say](https://github.com/buildingSMART/BCF-API/tree/release_3_0#12-authorization) what a person may do. |
| reports and tables | The German federal building authorities say that issues [cannot completely replace](https://www.fib-bund.de/Inhalt/Themen/BIM_fuer_Bundesbauten/2023-06_BIM_AH_Modellpr%C3%BCfung.pdf) the reports of a model check (PDF, page 33). |
| costs, or several responsible people | There is no field for costs, and only one for a person. |

Everybody can change a file, and nothing in it shows that. It is no proof of what was agreed (our reading).

A file also does not say what a missing topic means. The sender may have left it out, so do not delete it on your side
(our reading).

## Versions

| Version | Final since | The library |
| --- | --- | --- |
| 1.0 | [2010](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/BIM%20Collaboration%20Format%20Improvements.pdf) | does not support it, but tries to read its files, which [have no `bcf.version`](https://github.com/buildingSMART/BCF-XML/issues/153) |
| 2.0 | [2014](https://github.com/buildingSMART/BCF-XML/releases) | reads it as 2.1 |
| 2.1 | 2017 | reads and writes it |
| 3.0 | 2021 | reads and writes it |

There is no later final version (December 2026). [Structure](structure.md#versions) lists the differences.

Version 3.0 is the most precise one, but some programs only read 2.1. Ask the receiver, or use
[2.1](context.md#which-version-programs-read).

## Glossary

| Term | German | Meaning | In the library |
| --- | --- | --- | --- |
| topic, issue | Thema, Issue | one problem, question or request | `Topic` |
| markup | | the file with the texts of a topic | |
| comment | Kommentar | a message about a topic | `Comment` |
| viewpoint | Ansichtspunkt | a view of the models | `Viewpoint` |
| snapshot | | the picture of a viewpoint | `Viewpoint.snapshot` |
| component | Bauteil | an object of a model, e.g. a wall | `Component` |
| clipping plane | Schnittebene | a plane that cuts off a part of the model | `ClippingPlane` |
| bitmap | | an image that is placed in the model | `Bitmap` |
| BIM snippet | | data for programs, e.g. a part of a model | `BimSnippet` |
| header | | list of the models that a topic is about | `Topic.model_files` |
| extensions | | the types, statuses and other values that a project uses | `Extensions` |
| stage | Projektphase | a stage of the project | `Topic.stage` |
| clash | Kollision | two objects in the same place | `Topic.topic_type` |

The German terms are not official.
