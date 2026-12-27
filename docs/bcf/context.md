# Context

A BCF file goes back and forth between the people who make and check models. This page says who uses it when, and
what else is around it.

## Who uses a file, and when

The model of each discipline is checked alone and together with the others. What is found goes to the author of the
model, who corrects it. This is repeated until the models fit together. The guide of the city of Stuttgart
[describes this process](https://stuttgart.de/leben/bauen/building-information-modeling/index.php.media/418575/20241023_BIM-Leitfaden_V001.pdf)
(PDF, chapter 6.4). The columns "Who" and "BCF" are our reading:

| Step | Who | BCF |
| --- | --- | --- |
| Check | coordinator, or the program that checks the models | creates topics |
| Distribution | coordinator | sets the priority, the date and the person |
| Correction | author of a model | opens the viewpoint, changes the own model and answers with a comment |
| Next check | coordinator | closes the topic, or answers with another viewpoint |

The topics travel in one of two ways:

- **As a file:** one program exports it, and the other one imports it, often through a
  [common data environment](#related-documents-and-standards).
- **Through a server:** all programs read and write the topics of one server with the
  [BCF API](https://github.com/buildingSMART/BCF-API/tree/release_3_0). Nobody has to send anything.

Two copies of a file have no common state. If two people answer in their own copy, somebody has to put the answers
together. BCF has no rule for this ([one way to do it](../guide.md#merge-and-compare-files)).

## What the files are used for

| Use | Example | In BCF |
| --- | --- | --- |
| clashes between disciplines | A duct runs through a beam. | a viewpoint with both objects in `selection` |
| results of a check | A fire door has no fire rating. | one topic for each object or for each kind of error, with the objects in `selection` |
| questions and requests | Where can this pipe go through the wall? | a topic with a person in `assigned_to` |
| approval | An opening is not accepted. | a topic. In a [Bavarian guideline](https://www.bayika.de/bayika-wAssets/docs/aktuelles/2022/2022-07-27_Guideline-Modellbasierte-Schlitz-und-Durchbruchsplanung-in-der-openBIM-Methode_V09.pdf) (PDF, in German, chapter on approval), each opening without a comment is approved. |

The use of BCF is also proposed for the
[operation of buildings](https://ucm.buildingsmart.org/use-case-details/2518/en). The same page says that it is
mainly used in design.

One topic for each clash quickly results in thousands. Group them, e.g. one topic for all clashes of the same duct
(our reading). Some programs [limit the number](#which-version-programs-read) of topics in a file.

## Related documents and standards

| Name | What it is | Relation to BCF |
| --- | --- | --- |
| IFC, ISO 16739-1 | the format of the model | A topic names the files of the models and the GUIDs of their objects. BCF does not depend on a version of IFC. |
| [IDS](https://github.com/buildingSMART/IDS) | a format for requirements on the information in a model | A checker may save its results as BCF, but [IDS does not say how](https://github.com/buildingSMART/IDS/blob/development/Documentation/ImplementersDocumentation/developer-guide.md#checking-ids-against-ifc). |
| [BCF API](https://github.com/buildingSMART/BCF-API/tree/release_3_0) | an interface of servers for the same topics | It has the same content in JSON, with [differences](structure.md#file-and-api). |
| [Foundation API](https://github.com/buildingSMART/foundation-API) | the common part of the interfaces of buildingSMART, e.g. for signing in | The BCF API builds on it. |
| CDE (common data environment) | the platform on which a project stores its models and documents | Some have a BCF server. Otherwise, it stores BCF files like any other file. |
| EIR, German AIA (Auftraggeber-Informationsanforderungen) | says which information the client needs | It can demand BCF and [its fields](#germany). |
| BEP, German BAP (BIM-Abwicklungsplan) | describes how the contractor meets the EIR | It can say which types, statuses and labels the project uses, i.e. the `extensions` (our reading). |

BCF is a standard of buildingSMART.

## Germany

- The guide of the federal building authorities on
  [checking models](https://www.fib-bund.de/Inhalt/Themen/BIM_fuer_Bundesbauten/2023-06_BIM_AH_Modellpr%C3%BCfung.pdf)
  (PDF, chapters 4.1 and 6) documents clashes in BCF. The issues are exchanged by a connection between the systems, or
  as files through the CDE.
- Their [use cases](https://fib-bund.de/Inhalt/Themen/BIM_fuer_Bundesbauten/2024-07_BIM_AH_AwF-Steckbriefe_2.0.pdf)
  (PDF) name BCF as a result of the coordination and of the approval.
- Their [template of an AIA](https://fib-bund.de/Inhalt/Themen/BIM_fuer_Bundesbauten/BIM_AH_Muster-AIA.pdf) (PDF)
  demands that necessary changes are communicated in BCF, with the person responsible.
- The city of Stuttgart demands in its
  [template](https://www.stuttgart.de/leben/bauen/building-information-modeling/index.php.media/418565/LHS_Muster_AIA_STUTTGART-DE.docx)
  (Word file) that all issues are copied to the CDE at least at the end of each service phase.

The [template of Baden-Württemberg](https://vm.baden-wuerttemberg.de/fileadmin/redaktion/m-mvi/intern/Dateien/PDF/Rahmendokument_Projektvorbereitung_-_Muster-AIA_barrierefrei.pdf)
(PDF) lists what an issue has to contain. The fields are our reading:

| Content | Field |
| --- | --- |
| creator (Ersteller) | `creation_author` |
| editor (Bearbeiter) | `modified_author` |
| responsibility (Verantwortlichkeit) | `assigned_to` |
| object | a component in the `selection` of a viewpoint |
| problem (Problem) | `title` and `description` |
| solution (Lösung) | a comment, because there is no field for it |
| status (Status) | `topic_status` |
| due date (Fälligkeit) | `due_date` |
| viewpoint (Ansichtspunkt) | a viewpoint |

## Which version programs read

Some programs only import BCF 2.1. Some also limit the number of topics or the length of their texts, or want a
snapshot and an object of the model in each topic. So a file that is valid can still be rejected. Read the help of the
receiver's program, or ask the receiver. If you do not know the program, 2.1 is the safer choice.

The [example](../../examples/family_house/README.md) writes the same topics in both versions.
