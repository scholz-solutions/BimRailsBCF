"""Writes the BCF files for the house and prints what is in them."""

from pathlib import Path

import bimrails_bcf as bcf
from house import HOUSE, answered

OUTPUT = Path(__file__).parent / "output"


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
        path = OUTPUT / name
        path.write_bytes(document.to_bcf())
        print(f"\n{name} (BCF {document.version})")
        for topic in bcf.Document.from_bcf(path.read_bytes()).topics:
            print(f"  {topic.topic_status:<8}  {topic.assigned_to:<22}  {topic.title}")

    print("\nWhat the answer changes")
    for difference in HOUSE.compare(answer):
        print(f"  {difference}")
    print("\nWhat is different in BCF 2.1")
    for change in changes:
        print(f"  {change}")


if __name__ == "__main__":
    main()
