"""Writes the BCF files for the house and prints what is in them."""

from pathlib import Path

import bimrails_bcf as bcf
from house import HOUSE, answered

OUTPUT = Path(__file__).parent / "output"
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
    for name, document in documents.items():
        if notices := document.notices():
            raise RuntimeError(f"{name}: {'; '.join(map(str, notices))}")
        path = OUTPUT / name
        path.write_bytes(document.to_bcf())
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


if __name__ == "__main__":
    main()
