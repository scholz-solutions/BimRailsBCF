"""Before a file goes to a partner, it is checked. README.md explains each test."""

import re

import pytest
from bcf_drafts import drafts
from bcf_rules import Rules, is_empty, place_of
from bcf_schema import Schemas
from bcf_xml import contents, unpack
from bimrails_bcf import Camera, Document, Error
from hypothesis import event, given, note, settings

# There are many rules to break, and the documents are small.
many = settings(max_examples=10 * settings().max_examples)


def _field(document: Document, path: str) -> object:
    """What the path of a notice leads to. A path does not name the kind of a camera."""
    value: object = document
    for name, number in re.findall(r"(\w+)(?:\[(\d+)\])?", path):
        value = getattr(value.value if isinstance(value, Camera) else value, name)
        if number:
            assert isinstance(value, tuple)
            value = value[int(number)]
    return value


@many
@given(document=drafts())
def test_notices_find_all_that_is_wrong(schemas: Schemas, document: Document):
    notices = document.notices()
    rules = Rules(document, schemas)
    wrong = [it for it in notices if it.prevents_writing]
    values = {it.path for it in wrong if it.kind in {"malformed", "repeated"}}
    assert values == rules.values
    places = {place_of(it.path) for it in wrong if it.path not in values}
    assert places == rules.places
    assert {it.path for it in notices if not it.prevents_writing} == rules.hints
    assert len({(it.path, it.kind) for it in notices}) == len(notices)
    for it in notices:
        is_missing = it.kind == "missing"
        assert is_empty(_field(document, it.path)) == is_missing, it

    event("wrong" if wrong else "right")
    if wrong:
        # A wrong file never leaves the program.
        with pytest.raises(Error, match=f"^{re.escape(str(wrong[0]))}$"):
            document.to_bcf()
        return
    data = document.to_bcf()
    written = unpack(data)
    note(written)
    assert contents(written) == contents(rules.files)
    assert Document.from_bcf(data).to_bcf() == data
