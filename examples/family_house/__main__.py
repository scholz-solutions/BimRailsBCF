"""Writes the BCF files for the house and checks them with the schemas of buildingSMART."""

import io
import zipfile
from pathlib import Path

import bimrails_bcf as bcf
import xmlschema
from house import HOUSE, answered

OUTPUT = Path(__file__).parent / "output"
SCHEMAS = "https://raw.githubusercontent.com/buildingSMART/BCF-XML/{}/Schemas/{}.xsd"
# The commits of the branches `release_2_1` and `release_3_0`.
COMMITS = {
    "2.1": "92fdcf4bfaa8f0576e7562730f341fc7781e2065",
    "3.0": "bc48611d0d7a1587f028a2b69677a1aafd5cd0a8",
}
# The schemas of the files in an archive by the ends of their names.
KINDS = {
    "bcf.version": "version",
    "project.bcfp": "project",
    "extensions.xml": "extensions",
    "documents.xml": "documents",
    "markup.bcf": "markup",
    ".bcfv": "visinfo",
}
# These are no part of a document.
OTHERS = {"Difference", "Error", "Notice", "edit", "find_all"}


def main() -> None:
    answer = answered(HOUSE)
    for_old_programs, changes = answer.convert("2.1")
    documents = {
        "house.bcf": HOUSE,
        "house-answered.bcf": answer,
        "house-answered-2.1.bcf": for_old_programs,
    }
    OUTPUT.mkdir(exist_ok=True)
    schemas: dict[str, xmlschema.XMLSchema10] = {}
    for name, document in documents.items():
        if notices := document.notices():
            raise RuntimeError(f"{name}: {'; '.join(map(str, notices))}")
        path = OUTPUT / name
        path.write_bytes(document.to_bcf())
        validate(path, document.version, schemas)
        if bcf.Document.from_bcf(path.read_bytes()) != document:
            raise RuntimeError(f"{name}: has another content after reading it")
        print(f"\n{name} (BCF {document.version})")
        for topic in document.topics:
            print(f"  {topic.topic_status:<8}  {topic.assigned_to:<22}  {topic.title}")

    print("\nWhat the answer changes")
    for difference in HOUSE.compare(answer):
        print(f"  {difference}")
    print("\nWhat is different in BCF 2.1")
    for change in changes:
        print(f"  {change}")

    for name in set(bcf.__all__) - OTHERS:
        if not bcf.find_all(HOUSE, getattr(bcf, name)):
            raise RuntimeError(f"{name}: not used")


def validate(
    path: Path, version: str, schemas: dict[str, xmlschema.XMLSchema10]
) -> None:
    """Checks all XML files in an archive, except for `extensions.xsd`, which is a schema
    itself. Downloads each schema once.
    """
    with zipfile.ZipFile(path) as archive:
        for name in archive.namelist():
            kind = next((it for end, it in KINDS.items() if name.endswith(end)), None)
            if kind is None:
                continue
            address = SCHEMAS.format(COMMITS[version], kind)
            if address not in schemas:
                schemas[address] = xmlschema.XMLSchema10(address)
            schemas[address].validate(io.BytesIO(archive.read(name)))


if __name__ == "__main__":
    main()
