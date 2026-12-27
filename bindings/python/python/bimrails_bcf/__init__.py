"""Reads, edits and writes BCF, the format of buildingSMART for issues in IFC models.

`Document.from_bcf` turns the bytes of a file into a `Document`, and `Document.to_bcf` turns it
back into a file. Documents and everything in them are immutable: a change returns a new
document.

For example, to read a file and list its topics::

    document = Document.from_bcf(Path("walls.bcf").read_bytes())
    for topic in document.topics:
        print(topic.title, topic.topic_status)
"""

from collections.abc import Callable
from typing import TypeVar

from bimrails_bcf import _core
from bimrails_bcf._core import *

__all__: list[str] = ["Error", "edit", "find_all"]
__all__ += _core.__all__
# `edit` and `find_all` below wrap them.
__all__.remove("_edit")
__all__.remove("_find_all")

P = TypeVar("P")
T = TypeVar("T")


class Error(ValueError):
    """A document cannot be read or written.

    The text names the field, or else the file in the archive and, if it is known, the line.
    """


def edit(within: P, kind: type[T], change: Callable[[T], T]) -> P:
    """Changes every value of one class in a document or a part of it, at any depth.

    This includes `within` itself. For example, to close all topics of one person::

        def close(topic: Topic) -> Topic:
            if topic.creation_author != "anna@example.com":
                return topic
            return topic.__replace__(topic_status="Closed")

        document = edit(document, Topic, close)

    Args:
        within: The document, or any object of the model. It is not changed.
        kind: A class of the model, e.g. `Topic`.
        change: Takes a value and returns the new one.

    Raises:
        TypeError: `within` is no object of the model, `kind` is not a class of it, or
            `change` returns a value of another class.
    """
    return _core._edit(within, kind, change)


def find_all(within: object, kind: type[T]) -> tuple[T, ...]:
    """Returns all values of one class in a document or a part of it, at any depth.

    This includes `within` itself. For example, the IFC GUIDs of all components::

        {component.ifc_guid for component in find_all(document, Component)}

    Args:
        within: The document, or any object of the model, e.g. a `Topic`.
        kind: A class of the model, e.g. `Component`.

    Raises:
        TypeError: `within` is no object of the model, or `kind` is not a class of it.
    """
    return _core._find_all(within, kind)
