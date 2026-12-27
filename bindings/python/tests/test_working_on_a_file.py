"""A document is worked on until it is ready. README.md explains each test."""

import copy
import datetime as datetime_module
import pickle
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from typing import Any

import bimrails_bcf
import pytest
from bcf_documents import TEXT, VERSIONS, documents, pack
from bcf_drafts import drafts, right
from bcf_rules import FIELDS, VALUES, fields
from bcf_schema import Schemas
from bimrails_bcf import (
    ArchiveFile,
    Bitmap,
    Camera,
    Document,
    Notice,
    Topic,
    Viewpoint,
    Visibility,
    edit,
    find_all,
)
from hypothesis import event, given, note
from hypothesis import strategies as st

KINDS = [Document, Viewpoint, Visibility, Camera, ArchiveFile, *FIELDS]


def _parts(value: Any) -> Iterator[Any]:
    """A part of a document with all parts in it, which come before it."""
    if isinstance(value, tuple):
        for it in value:
            yield from _parts(it)
    elif value is not None and not isinstance(value, VALUES):
        for field in fields(type(value)):
            yield from _parts(getattr(value, field))
        yield value


def _rebuilt(value: Any, kind: type, change: Callable[[Any], Any]) -> Any:
    """The part with all changes, made from the inside out."""
    if isinstance(value, tuple):
        return tuple(_rebuilt(it, kind, change) for it in value)
    if value is None or isinstance(value, VALUES):
        return value
    parts = {it: getattr(value, it) for it in fields(type(value))}
    same = type(value)(**{it: _rebuilt(own, kind, change) for it, own in parts.items()})
    return change(same) if isinstance(value, kind) else same


@given(data=st.data())
def test_a_change_applies_everywhere_and_to_nothing_else(data: st.DataObject):
    document = data.draw(drafts())
    before = repr(document)
    part = data.draw(st.sampled_from([*_parts(document)]))
    kind = data.draw(st.sampled_from(KINDS))
    note(f"{kind} in {part}")
    found = find_all(part, kind)
    assert found == tuple(it for it in _parts(part) if isinstance(it, kind))
    event(f"found: {bool(found)}")

    # The change is one for this class. The number in the text shows the order.
    donor = data.draw(drafts())
    others = [it for it in _parts(donor) if isinstance(it, kind)] or [None]
    names = [it for it in fields(kind) if _is_text(kind, it)]
    text = data.draw(TEXT)

    def changes() -> Callable[[Any], Any]:
        count = 0

        def change(value: Any) -> Any:
            nonlocal count
            count += 1
            other = others[count % len(others)]
            if names and count % 3:
                return value.__replace__(
                    **{names[count % len(names)]: f"{text}{count}"}
                )
            return value if other is None else other

        return change

    assert edit(part, kind, changes()) == _rebuilt(part, kind, changes())
    assert repr(document) == before


def _is_text(kind: type, field: str) -> bool:
    """Whether a field takes any text."""
    if field == "version" or kind is Camera:
        return False
    try:
        kind(**{field: "a"})
    except TypeError:
        return False
    return True


@given(data=st.data())
def test_documents_behave_like_values(schemas: Schemas, data: st.DataObject):
    version = data.draw(st.sampled_from(VERSIONS))
    archive = pack(data.draw(documents(schemas, version)))
    # A `datetime` has fewer digits than a file can have, so new objects are made first.
    document, twin = (
        _rebuilt(Document.from_bcf(archive), Document, lambda it: it) for _ in range(2)
    )
    assert (document, hash(document)) == (twin, hash(twin))

    parts = [
        *_parts(document),
        *Document(version="3.0", topics=[Topic(title="a")]).notices(),
    ]
    kinds = sorted({type(it).__name__ for it in parts})
    kind = data.draw(st.sampled_from(kinds))
    values = [it for it in parts if type(it).__name__ == kind]
    value: Any = data.draw(st.sampled_from(values))
    note(value)
    own = {it: getattr(value, it) for it in fields(type(value))}
    for same in [
        copy.copy(value),
        copy.deepcopy(value),
        pickle.loads(pickle.dumps(value)),
        type(value)(**own),
    ]:
        assert (type(same), same, hash(same)) == (type(value), value, hash(value))
        assert {it: getattr(same, it) for it in own} == own

    text = repr(value)
    # Long lists and data are abbreviated.
    is_short = " values>" in text or " bytes>" in text
    if not is_short:
        assert eval(text, vars(bimrails_bcf) | {"datetime": datetime_module}) == value
    event(f"abbreviated: {is_short}")

    field = data.draw(st.sampled_from([*own]))
    with pytest.raises(AttributeError):
        setattr(value, field, own[field])
    if isinstance(value, Camera | Notice):
        return
    # A list replaces a tuple, and a camera of one kind stands for a camera.
    donor = getattr(data.draw(st.sampled_from(values)), field)
    short = [*donor] if isinstance(donor, tuple) else donor
    short = donor.value if isinstance(donor, Camera) else short
    changed = value.__replace__(**{field: short})
    assert {it: getattr(changed, it) for it in own} == own | {field: donor}
    assert (changed == value) == (donor == own[field])
    assert getattr(value, field) == own[field]


@given(data=st.data())
def test_mistakes_in_the_code_raise_a_type_error(data: st.DataObject):
    kind = data.draw(st.sampled_from([it for it in KINDS if it is not Camera]))
    field = data.draw(st.sampled_from(fields(kind)))
    document = Document(version="3.0", topics=[Topic(title="a")])
    known: dict[str, Any] = {"version": "3.0"} if kind is Document else {}
    calls: list[Callable[[], object]] = [
        lambda: kind(**known | {field: object()}),
        lambda: kind(**known, **{f"{field}s": None}),
        lambda: kind(object(), **known),
        # A text is also a sequence of texts.
        lambda: Topic(labels="Structure"),
        lambda: edit("0b9c2f5e", kind, lambda it: it),
        lambda: find_all([document], kind),
        lambda: find_all(document, Camera.Orthogonal),
        lambda: edit(document, str, str.upper),
        lambda: edit(document, Topic, lambda _: object()),
        lambda: Document.from_bcf("bcf"),  # ty: ignore[invalid-argument-type]
    ]
    for call in calls:
        with pytest.raises(TypeError):
            call()


@given(document=right())
def test_threads_can_share_a_document(document: Document):
    data = document.to_bcf()

    def work(_: int) -> tuple[object, ...]:
        same = Document.from_bcf(data)
        titled = edit(document, Topic, lambda it: it.__replace__(title="a"))
        return document.to_bcf(), same, titled, find_all(document, Bitmap), hash(same)

    with ThreadPoolExecutor(4) as pool:
        results = [*pool.map(work, range(8))]
    assert all(it == work(0) for it in results)
