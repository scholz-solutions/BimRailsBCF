"""Several people work on copies of a file. README.md explains each test."""

import re
from collections import Counter
from datetime import datetime
from typing import Any, NamedTuple

import pytest
from bcf_drafts import drafts, right
from bcf_rules import FIELDS, VALUES, fields, is_empty, text_of
from bcf_xml import moment, tidy
from bimrails_bcf import (
    ArchiveFile,
    Camera,
    Difference,
    Document,
    Error,
    Viewpoint,
    Visibility,
    edit,
    find_all,
)
from hypothesis import assume, event, given, note
from hypothesis import strategies as st

KINDS = [Document, Viewpoint, Visibility, ArchiveFile, *FIELDS]
# The lists and fields whose parts are not mixed.
WHOLE = {"bim_snippet", "document_references", "documents", "files", "viewpoints"}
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


def _names(values: Any, others: Any) -> list[object]:
    """A name for each value of a list. Two parts belong together if they have the same name.

    Usually, the name is the identity. If several parts have the same one, those with the same
    content belong together, and then the others in their order.
    """
    identities = Counter(map(_identity, values)) | Counter(map(_identity, others))
    contents = Counter(repr(_filled(it)) for it in others)
    counts: Counter[object] = Counter()
    names: list[object] = []
    for value in values:
        name = _identity(value)
        # Parts with a GUID or path have a tuple.
        if isinstance(name, tuple) and identities[name] > 1:
            content = repr(_filled(value))
            counts[content, True] += 1
            if counts[content, True] <= contents[content]:
                names.append((name, content, counts[content, True]))
                continue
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


def _entries(document: Document, other: Document) -> dict[Place, Entry]:
    """All that a document says. Each entry has the same place as its partner in the other one."""
    found: dict[Place, Entry] = {}

    def add(value: Any, other: Any, place: Place, path: str, guid: str | None) -> None:
        if is_empty(value):
            return
        if isinstance(value, VALUES):
            text = None if isinstance(value, bytes) else _text(value)
            found[place] = Entry(path, guid, _value(value), text)
            return
        if isinstance(value, Camera):
            kind = type(value).__name__
            found[place] = Entry(path, guid, (kind,))
            other = getattr(other, "value", None)
            return add_fields(value.value, other, (*place, kind), path, guid)
        own = getattr(value, "guid", None)
        guid = guid if is_empty(own) else own
        found[place] = Entry(path, guid)
        add_fields(value, other, place, path, guid)

    def add_fields(
        value: Any, other: Any, place: Place, path: str, guid: str | None
    ) -> None:
        for field in fields(type(value)):
            own, twin = getattr(value, field), getattr(other, field, None)
            inner = f"{path}.{field}".removeprefix(".")
            if not isinstance(own, tuple):
                add(own, twin, (*place, field), inner, guid)
                continue
            twins = [it for it in twin or () if not is_empty(it)]
            filled = [(at, it) for at, it in enumerate(own) if not is_empty(it)]
            names = _names([it for _, it in filled], twins)
            partners = dict(
                zip(_names(twins, [it for _, it in filled]), twins, strict=True)
            )
            for name, (number, it) in zip(names, filled, strict=True):
                key = (*place, field, name)
                add(it, partners.get(name), key, f"{inner}[{number}]", guid)

    add(document, other, (), "", None)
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
    return sorted(map(repr, differences))


def _changed(data: st.DataObject, document: Document, donor: Document) -> Document:
    """The document with another value in one field of one part."""
    kinds = [it for it in KINDS if find_all(document, it)]
    kind: Any = data.draw(st.sampled_from(kinds))
    names = [it for it in fields(kind) if it != "version"]
    field = data.draw(st.sampled_from(names))
    own = find_all(document, kind)
    value = getattr(data.draw(st.sampled_from([*find_all(donor, kind), *own])), field)
    if isinstance(value, tuple):
        end = data.draw(st.integers(0, len(value)))
        value = data.draw(st.permutations(value))[:end]
    left = data.draw(st.integers(0, len(own) - 1))

    def change(part: Any) -> Any:
        nonlocal left
        left -= 1
        return part.__replace__(**{field: value}) if left == -1 else part

    return edit(document, kind, change)


def _answer(data: st.DataObject, document: Document, donor: Document) -> Document:
    """The document after a few changes."""
    for _ in range(data.draw(st.integers(0, 4))):
        document = _changed(data, document, donor)
    return document


@given(data=st.data())
def test_all_differences_are_found(data: st.DataObject):
    old = data.draw(drafts())
    new = _answer(data, old, data.draw(drafts()))
    found = old.compare(new)
    note(new)
    note("\n".join(map(str, found)))
    assert _sorted(found) == _sorted(
        _differences(_entries(old, new), _entries(new, old))
    )
    assert old.compare(old) == ()
    event(f"differences: {min(len(found), 3)}")


def _last_change(entries: dict[Place, Entry]) -> dict[Place, Any]:
    """The time of the last change of each topic and comment."""
    times = {}
    for place, entry in entries.items():
        if place and place[-1] in {"creation_date", "date", "modified_date"}:
            is_last = place[-1] == "modified_date"
            if is_last or place[:-1] not in times:
                times[place[:-1]] = entry.value
    return times


def _has_own_names(document: Document) -> bool:
    """Whether no two parts of a list have the same GUID or path."""
    return all(
        len({_identity(it) for it in own}) == len(own)
        for kind in KINDS
        for part in find_all(document, kind)
        for field in fields(kind)
        if isinstance(own := getattr(part, field), tuple)
        and any(hasattr(it, "guid") or hasattr(it, "path") for it in own)
    )


@given(data=st.data())
def test_copies_can_be_merged(data: st.DataObject):
    base = data.draw(right())
    donor = data.draw(right())
    ours = _answer(data, base, donor)
    theirs = _answer(data, base, donor)
    # The other test shows which parts belong together if a GUID or path is repeated.
    assume(_has_own_names(ours) and _has_own_names(theirs))
    note((ours, theirs))
    merged, conflicts = ours.merge(theirs)
    note("\n".join(map(str, conflicts)))

    entries, others = _entries(ours, theirs), _entries(theirs, ours)
    own_times, other_times = _last_change(entries), _last_change(others)
    ids = [it.project and it.project.project_id for it in (ours, theirs)]
    # Two projects are not mixed.
    whole_parts = WHOLE | ({"project"} if all(ids) and ids[0] != ids[1] else set())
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
        else:
            kept[place] = first.get(place) or second[place]
            lost[place] = second.get(place) or first[place]
    found = _entries(merged, merged)
    assert {it: own.value for it, own in found.items()} == {
        it: own.value for it, own in kept.items()
    }
    expected = _differences(lost, found)
    # What was left out has no place in the merged document.
    assert _sorted(map(_anywhere, conflicts)) == _sorted(map(_anywhere, expected))
    event(f"conflicts: {min(len(conflicts), 3)}")

    assert merged.merge(ours)[0].compare(merged) == ()
    same, conflicts = ours.merge(ours)
    assert (same.compare(ours), conflicts) == ((), ())
    other: Any = "2.1" if ours.version == "3.0" else "3.0"
    with pytest.raises(Error, match=r"^version: "):
        ours.merge(theirs.__replace__(version=other))


def _anywhere(difference: Difference) -> Difference:
    path = difference.path
    is_removed = difference.kind == "removed"
    path = re.sub(r"\d+", "", path) if is_removed else path
    return difference.__replace__(path=path)
