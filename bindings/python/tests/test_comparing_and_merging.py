"""Several people work on copies of a file. README.md explains each test."""

import re
from collections import Counter
from datetime import UTC, datetime, timedelta, timezone
from typing import Any, NamedTuple

import pytest
from bcf_documents import documents, pack
from bcf_model import (
    KINDS,
    VALUES,
    changed,
    example,
    fields,
    is_empty,
    rebuilt,
    text_of,
)
from bcf_schema import Schemas
from bcf_xml import moment, tidy
from bimrails_bcf import (
    Camera,
    Comment,
    Difference,
    Document,
    Error,
    Topic,
    edit,
    find_all,
)
from hypothesis import event, given, note
from hypothesis import strategies as st

# The lists and fields whose parts are not mixed.
WHOLE = {"bim_snippet", "document_references", "documents", "files", "viewpoints"}
# Every class except for the choice between two kinds of cameras.
PARTS = tuple(it for it in KINDS if it is not Camera)
GUID = "0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11"
LAST = ["modified_date", "modified_author"]


class Entry(NamedTuple):
    """A field or a part of a document."""

    path: str
    # The nearest GUID.
    guid: str | None
    # What can change: a value, or the kind of a camera.
    value: Any = None
    text: str | None = None


# The place of an entry: names of fields, and by what each value of a list is recognised.
Place = tuple[Any, ...]


def _identity(value: Any) -> object:
    """By what a value of a list is recognised."""
    if isinstance(value, VALUES):
        return value
    for field in ("guid", "path"):
        own: Any = getattr(value, field, None)
        if not is_empty(own):
            return field, tidy("Guid", own) if field == "guid" else own.strip().lower()
    return repr(_filled(value))


def _names(values: Any) -> list[object]:
    """A name for each value of a list. Equal values without a GUID or path are numbered."""
    counts: Counter[object] = Counter()
    names: list[object] = []
    for value in values:
        name = _identity(value)
        counts[name] += 1
        names.append((name, counts[name]))
    return names


def _text(value: Any) -> str:
    """The text of a value. Numbers have the form `60`, `1e-7` or `1e16`."""
    if not isinstance(value, float):
        return text_of(value)
    return re.sub(r"e\+?(-?)0*", r"e\1", str(value).removesuffix(".0")).replace(
        "nan", "NaN"
    )


def _value(value: Any) -> Any:
    """What a value says. The time zone of a date does not count."""
    if isinstance(value, datetime):
        return moment(text_of(value))
    return value if isinstance(value, bytes) else _text(value)


def _filled(value: Any) -> Any:
    """The content of a part without what is empty."""
    if isinstance(value, VALUES):
        return _value(value)
    if isinstance(value, tuple):
        return [_filled(it) for it in value if not is_empty(it)]
    parts = {it: getattr(value, it) for it in fields(type(value))}
    return {it: _filled(own) for it, own in parts.items() if not is_empty(own)}


def _entries(document: Document) -> dict[Place, Entry]:
    """All that a document says. The place of an entry does not depend on the order."""
    found: dict[Place, Entry] = {}

    def add(value: Any, place: Place, path: str, guid: str | None) -> None:
        if is_empty(value):
            return
        if isinstance(value, VALUES):
            text = None if isinstance(value, bytes) else _text(value)
            found[place] = Entry(path, guid, _value(value), text)
            return
        if isinstance(value, Camera):
            kind = type(value).__name__
            found[place] = Entry(path, guid, (kind,))
            return add_fields(value.value, (*place, kind), path, guid)
        own = getattr(value, "guid", None)
        guid = guid if is_empty(own) else own
        found[place] = Entry(path, guid)
        add_fields(value, place, path, guid)

    def add_fields(value: Any, place: Place, path: str, guid: str | None) -> None:
        for field in fields(type(value)):
            own = getattr(value, field)
            inner = f"{path}.{field}".removeprefix(".")
            if not isinstance(own, tuple):
                add(own, (*place, field), inner, guid)
                continue
            filled = [(at, it) for at, it in enumerate(own) if not is_empty(it)]
            names = _names([it for _, it in filled])
            for name, (number, it) in zip(names, filled, strict=True):
                add(it, (*place, field, name), f"{inner}[{number}]", guid)

    add(document, (), "", None)
    return found


def _differences(old: dict[Place, Entry], new: dict[Place, Entry]) -> list[Difference]:
    different: dict[Place, Difference] = {}
    for place in sorted({*old, *new}, key=len):
        before, after = old.get(place), new.get(place)
        if before and after and before.value == after.value:
            continue
        if any(place[:end] in different for end in range(len(place))):
            # The part around it was added or removed.
            continue
        kind: Any = "changed" if before and after else "added" if after else "removed"
        own = after or before
        assert own
        different[place] = Difference(
            path=own.path,
            guid=(before or own).guid,
            kind=kind,
            old=before.text if before else None,
            new=after.text if after else None,
        )
    return [*different.values()]


def _sorted(differences: Any) -> list[str]:
    """The differences in one order. How a GUID is written there does not matter."""
    return sorted(
        repr(it.__replace__(guid=it.guid and it.guid.lower())) for it in differences
    )


def _last_change(entries: dict[Place, Entry]) -> dict[Place, Any]:
    """The time of the last change of each topic and comment."""
    times = {}
    for place, entry in entries.items():
        if place and place[-1] in {"creation_date", "date", "modified_date"}:
            is_last = place[-1] == "modified_date"
            if is_last or place[:-1] not in times:
                times[place[:-1]] = entry.value
    return times


def _merged(
    entries: dict[Place, Entry], others: dict[Place, Entry]
) -> tuple[dict[Place, Entry], dict[Place, Entry]]:
    """What counts after a merge, and what each of these entries was in the other copy."""
    own_times, other_times = _last_change(entries), _last_change(others)
    own_id, other_id = (it.get(("project", "project_id")) for it in (entries, others))
    is_other = own_id and other_id and own_id.value != other_id.value
    # Two projects are not mixed.
    whole_parts = WHOLE | ({"project"} if is_other else set())
    kept: dict[Place, Entry] = {}
    lost: dict[Place, Entry] = {}
    for place in {*entries, *others}:
        around = [place[:end] for end in range(len(place), -1, -1)]
        # The topic or comment that it belongs to.
        owner = next(
            (it for it in around if it[-2:-1] in {("topics",), ("comments",)}), ()
        )
        first, second = entries, others
        own_time, other_time = own_times.get(owner), other_times.get(owner)
        is_later = other_time and (own_time is None or other_time > own_time)
        # Nobody may change a viewpoint that others have.
        if is_later and "viewpoints" not in place:
            first, second = second, first
        whole = [
            it
            for it in around
            if {*it[-2:]} & whole_parts and it in first and it in second
        ]
        if whole:
            kept |= {place: first[place]} if place in first else {}
            lost |= {place: second[place]} if place in second else {}
        elif place[-1:] and place[-1] in LAST:
            # The author belongs to the date.
            is_told = any((*place[:-1], it) in first for it in LAST)
            source = first if is_told else second
            both = {place: source[place]} if place in source else {}
            kept |= both
            lost |= both
        elif place[-1:] == ("guid",):
            # The GUIDs of two parts that belong together are the same.
            kept[place] = lost[place] = entries.get(place) or others[place]
        else:
            kept[place] = first.get(place) or second[place]
            lost[place] = second.get(place) or first[place]
    return kept, lost


@given(data=st.data())
def test_copies_are_compared_and_merged(schemas: Schemas, data: st.DataObject):
    version = data.draw(st.sampled_from(["2.1", "3.0"]))
    base, donor = (
        rebuilt(Document.from_bcf(pack(data.draw(documents(schemas, version)))))
        for _ in range(2)
    )
    # The copies have changes in the same few kinds of parts, so that these meet.
    kinds = [it for it in KINDS if find_all(base, it) and it is not Camera]
    some = data.draw(st.lists(st.sampled_from(kinds), min_size=1, max_size=2))
    ours = theirs = base
    for kind in some * 2:
        ours = data.draw(changed(ours, donor, kind))
        theirs = data.draw(changed(theirs, donor, kind))
    if data.draw(st.booleans()):
        last = datetime(9000, 1, 1, tzinfo=UTC)
        theirs = edit(theirs, Topic, lambda it: it.__replace__(modified_date=last))
    note((ours, theirs))
    entries, others = _entries(ours), _entries(theirs)
    found = ours.compare(theirs)
    note("\n".join(map(str, found)))
    assert _sorted(found) == _sorted(_differences(entries, others))
    event(f"differences: {min(len(found), 3)}")
    twins = edit(ours, Topic, lambda it: _with_twins(it, find_all(base, Comment)))
    assert twins.compare(rebuilt(twins, PARTS, _elsewhere)) == ()

    merged, conflicts = ours.merge(theirs)
    note("\n".join(map(str, conflicts)))
    kept, lost = _merged(entries, others)
    found = _entries(merged)
    assert {it: own.value for it, own in found.items()} == {
        it: own.value for it, own in kept.items()
    }
    expected = _differences(lost, found)
    # What was left out has no place in the merged document.
    assert _sorted(map(_anywhere, conflicts)) == _sorted(map(_anywhere, expected))
    event(f"conflicts: {min(len(conflicts), 3)}")

    assert merged.merge(ours)[0].compare(merged) == ()
    # A blank text says nothing, so it replaces nothing.
    assert ours.merge(rebuilt(ours, (Topic, Comment), _with_blanks)) == (ours, ())
    other: Any = "2.1" if ours.version == "3.0" else "3.0"
    with pytest.raises(Error, match=r"^version: "):
        ours.merge(theirs.__replace__(version=other))


def _with_twins(topic: Topic, comments: tuple[Comment, ...]) -> Topic:
    """The topic with several comments that have the same GUID."""
    comments = (*topic.comments, *comments)
    comments = tuple(it.__replace__(guid=GUID) for it in comments)
    return topic if is_empty(topic.guid) else topic.__replace__(comments=comments)


def _elsewhere(part: Any) -> Any:
    """The same with its dates in another time zone, and with its lists in another order."""
    changes: dict[str, Any] = {}
    for field in fields(type(part)):
        own = getattr(part, field)
        # In another time zone, the first or last day could be outside of the years 1 to 9999.
        if isinstance(own, datetime) and 1 < own.year < 9999:
            own = own if own.tzinfo else own.replace(tzinfo=UTC)
            changes[field] = own.astimezone(timezone(timedelta(hours=1)))
        elif isinstance(own, tuple):
            changes[field] = own[::-1]
    return part.__replace__(**changes)


def _with_blanks(part: Any) -> Any:
    """The part with a blank text in each field for a text that says nothing."""
    names = [it for it in fields(type(part)) if is_empty(getattr(part, it))]
    names = [it for it in names if isinstance(example(type(part), it), str)]
    return part.__replace__(**dict.fromkeys(names, "\t"))


def _anywhere(difference: Difference) -> Difference:
    path = difference.path
    is_removed = difference.kind == "removed"
    path = re.sub(r"\d+", "", path) if is_removed else path
    return difference.__replace__(path=path)
