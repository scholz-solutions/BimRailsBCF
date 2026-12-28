"""The classes of the library as plain fields and values, and changes to them."""

import inspect
import math
import re
from collections.abc import Iterator
from contextlib import suppress
from datetime import UTC, datetime, timedelta, timezone
from functools import cache
from typing import Any

import bimrails_bcf
from bcf_xml import is_blank
from bimrails_bcf import Camera, Difference, Document, Notice, edit, find_all
from hypothesis import strategies as st

# The classes of the model.
KINDS: list[type] = [
    it
    for it in vars(bimrails_bcf).values()
    if hasattr(it, "__replace__") and it not in {Difference, Notice}
] + [Camera]
# The types of the values that are no parts of the model.
VALUES = str | bytes | bool | int | float | datetime


@cache
def fields(kind: type) -> list[str]:
    """The names of the fields of a class of the model, in their order."""
    return [*inspect.signature(kind).parameters]


def is_empty(value: Any) -> bool:
    """Whether a value says nothing, so that it is missing in a file."""
    if value is None or isinstance(value, bool | int | float | datetime):
        return value is None
    if isinstance(value, str):
        return is_blank(value)
    if isinstance(value, bytes):
        return not value
    if isinstance(value, tuple):
        return all(map(is_empty, value))
    return all(is_empty(getattr(value, it)) for it in fields(type(value)))


def walk(value: Any, path: str = "") -> Iterator[tuple[str, Any, str, Any]]:
    """The parts in a part of a document, each with its path, field and value."""
    for field in fields(type(value)):
        own = getattr(value, field)
        inner = f"{path}.{field}".removeprefix(".")
        if isinstance(own, Camera):
            own = own.value
        is_list = isinstance(own, tuple)
        for number, it in enumerate(own if is_list else (own,)):
            place = f"{inner}[{number}]" if is_list else inner
            yield place, value, field, it
            if not isinstance(it, VALUES | None):
                yield from walk(it, place)


def at(document: Document, path: str) -> Any:
    """What a path leads to, if it exists. A path does not name the kind of a camera."""
    value: Any = document
    for name, number in re.findall(r"(\w+)(?:\[(\d+)\])?", path):
        value = getattr(value.value if isinstance(value, Camera) else value, name)
        value = value[int(number) :][:1] if number else value
        value = next(iter(value), None) if number else value
    return value


def put(value: Any, path: str, new: Any) -> Any:
    """The part of a document with another value at a path."""
    if not path:
        return new
    if isinstance(value, Camera):
        return type(value)(put(value.value, path, new))
    found = re.match(r"(\w+)(?:\[(\d+)\])?\.?", path)
    assert found
    own = getattr(value, found[1])
    rest = path[found.end() :]
    if found[2]:
        number = int(found[2])
        inner = put(own[number], rest, new)
        return value.__replace__(
            **{found[1]: [*own[:number], inner, *own[number + 1 :]]}
        )
    return value.__replace__(**{found[1]: put(own, rest, new)})


def rebuilt(value: Any, kind: Any = (), change: Any = None) -> Any:
    """The part made from its fields again, with all changes from the inside out."""
    if isinstance(value, tuple):
        return tuple(rebuilt(it, kind, change) for it in value)
    if value is None or isinstance(value, VALUES):
        return value
    parts = {it: getattr(value, it) for it in fields(type(value))}
    same = type(value)(**{it: rebuilt(own, kind, change) for it, own in parts.items()})
    return change(same) if isinstance(value, kind) else same


def image_type(data: bytes) -> str | None:
    """The type of an image by its first bytes. BCF only allows these two."""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    return "jpg" if data.startswith(b"\xff\xd8\xff") else None


def text_of(value: str | bool | float | datetime) -> str:
    """The text of a value in XML."""
    if isinstance(value, str):
        return value
    if isinstance(value, datetime):
        offset = value.utcoffset()
        # XML has no seconds in the difference to UTC.
        is_whole = offset is None or offset.total_seconds() % 60 == 0
        text = (value if is_whole else value.astimezone(UTC)).isoformat()
        text = re.sub(r"(\.\d+?)0+(?=[+-]|$)", r"\1", text)
        return text.replace("+00:00", "Z")
    if isinstance(value, float) and not math.isfinite(value):
        return str(value).upper().replace("NAN", "NaN")
    return str(value).lower()


# Values that programs of users set. They are few, so that two of them are often equal, or differ
# only in what does not count.
ZONES = [timezone(timedelta(minutes=it)) for it in (0, 60, -14 * 60)]
ZONES += [timezone(timedelta(hours=1, seconds=7))]
DATES = [
    datetime(2026, 1, 1, 12, tzinfo=UTC),
    datetime.fromisoformat("2026-01-01T13:00:00.05"),
]
SPECIAL = {
    str: st.sampled_from(["", " \n", "a", "A", "a ", "0 "]),
    float: st.sampled_from([0.0, -0.0, 1.0, 1e-7, 1e16, 1e300, math.nan, math.inf]),
    int: st.integers(-1, 1),
    bool: st.booleans(),
    bytes: st.sampled_from([b"", b"GIF89a", b"\xff\xd8\xff"]),
    datetime: st.sampled_from([DATES[0].astimezone(it) for it in ZONES] + DATES),
}


@cache
def example(kind: type, field: str) -> Any:
    """A value that the field can have, or nothing if it contains parts."""
    known = {"version": "3.0"} if kind is Document else {}
    for value in [DATES[0], b"a", "a", True, 1, 1.5, ["a"]]:
        with suppress(TypeError):
            return getattr(kind(**known, **{field: value}), field)
    return None


@st.composite
def changed(
    draw: st.DrawFn, document: Document, donor: Document, kind: Any
) -> Document:
    """The document with another value in one field of one part of a kind."""
    field = draw(st.sampled_from([it for it in fields(kind) if it != "version"]))
    parts = find_all(document, kind)
    if not parts:
        return document
    left = draw(st.integers(0, len(parts) - 1))
    own = getattr(parts[left], field)
    values = [getattr(it, field) for it in (*parts, *find_all(donor, kind))]
    value = draw(st.sampled_from(values))
    known = example(kind, field)
    if field in {"guid", "path"}:
        # Two parts with the same one would be the same part.
        value = draw(st.sampled_from([None, (own or "").upper()]))
    elif isinstance(value, tuple):
        end = draw(st.integers(0, len(value)))
        value = [*draw(st.permutations(value))[:end]]
        value += draw(st.lists(SPECIAL[str], max_size=2)) if known else []
    elif known is not None and draw(st.booleans()):
        value = draw(st.none() | SPECIAL[type(known)])

    def change(part: Any) -> Any:
        nonlocal left
        left -= 1
        return part.__replace__(**{field: value}) if left == -1 else part

    return edit(document, kind, change)
