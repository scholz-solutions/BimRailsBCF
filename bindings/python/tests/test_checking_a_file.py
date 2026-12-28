"""Before a file goes to a partner, it is checked. README.md explains each test."""

import re

import pytest
from bcf_documents import documents
from bcf_model import at, is_empty
from bcf_rules import broken, by_documentation, mistaken
from bcf_schema import Schemas
from bimrails_bcf import Document, Error
from hypothesis import event, given, note, settings
from hypothesis import strategies as st

# There are many rules to break.
many = settings(max_examples=5 * settings().max_examples)


@pytest.mark.parametrize("version", ["2.1", "3.0"])
@many
@given(data=st.data())
def test_notices_find_all_that_is_wrong(
    schemas: Schemas, version: str, data: st.DataObject
):
    files = data.draw(documents(schemas, version))
    found, by_schema = data.draw(broken(schemas, version, files))
    document, wrong = data.draw(mistaken(found, by_schema))
    note(document)
    rules = by_documentation(document)
    wrong |= by_schema.wrong | rules.wrong
    notices = document.notices()
    serious = [it for it in notices if it.prevents_writing]
    event("wrong" if serious else "right")
    assert {it.path for it in serious} == wrong
    odd = {it.path: it.kind for it in notices if not it.prevents_writing}
    expected = by_schema.odd | rules.odd
    assert expected <= {*odd}
    # Where BCF 2.1 allows an empty text, the valid file can also have some.
    more = {odd[it] for it in {*odd} - expected}
    assert more <= ({"missing"} if version == "2.1" else set())
    assert len({(it.path, it.kind) for it in notices}) == len(notices)
    for it in notices:
        assert is_empty(at(document, it.path)) == (it.kind == "missing"), it

    if serious:
        # A wrong file never leaves the program.
        with pytest.raises(Error, match=f"^{re.escape(str(serious[0]))}$"):
            document.to_bcf()
    else:
        saved = Document.from_bcf(document.to_bcf())
        for it in document.compare(saved):
            # GUIDs and paths get the form that BCF asks for.
            assert (it.old or "").strip().lower() == it.new
