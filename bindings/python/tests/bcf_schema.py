"""The official schemas of BCF. README.md explains why the tests download them."""

import hashlib
import json
import posixpath
import urllib.request
from functools import cache
from pathlib import Path
from typing import Any

import xmlschema
from lxml import etree

URL = "https://raw.githubusercontent.com/buildingSMART"

# The folder of each version with its files and their checksums. `api` is version 3.0 of
# the BCF API, with the schemas of the objects that the library writes.
SOURCES = {
    "2.0": (
        "BCF-XML/1a5188478c7c60bceccdbd1f667395e785dbb7ac/Schemas",
        {
            "markup.xsd": "da630d463716b88473b4b5f7efdfe6698c39d6e2dd208b879bfa38b8fcd0a1f2",
            "project.xsd": "cbf7f571b09d55753d313f1420180a8a464474dd9354e0a02a7a8cd667fd0e41",
            "version.xsd": "bb1d108e349423fef4a69ecc1648797e7e73a18ee994bcdf98f978a6a3adf899",
            "visinfo.xsd": "ee19a8e8dcee1d67342751cbfe387d57433729bd0c3d852ae2bb24ce7eed764f",
        },
    ),
    "2.1": (
        "BCF-XML/92fdcf4bfaa8f0576e7562730f341fc7781e2065/Schemas",
        {
            "markup.xsd": "15e9af22065870d93ad45431147748adc5b32ef830d6dfe7b4eb10cf5e6c4441",
            "project.xsd": "a1b45e394cadf076209f22ec9f2225039932f580a50cd898c14c4cb9b1c9d5d2",
            "version.xsd": "bb1d108e349423fef4a69ecc1648797e7e73a18ee994bcdf98f978a6a3adf899",
            "visinfo.xsd": "ab11687511d9595fc136bcec57b4f640f0e8364d913f9b54c8dc267a13c6f247",
        },
    ),
    "3.0": (
        "BCF-XML/bc48611d0d7a1587f028a2b69677a1aafd5cd0a8/Schemas",
        {
            "documents.xsd": "105da6cd7452e6a7c9ea54a6f0ac2f0420e7d8c6fb8d2ac9f6f2075edae4178f",
            "extensions.xsd": "df9b49fc2368aba41cec8259fad266fe82d735b5319469834e7fe19bf0d83153",
            "markup.xsd": "6c80f1c566ace8b405ae0ab530438aec2014bf35dd14cfc3c4cf0c5aa0b9d169",
            "project.xsd": "44cf05c63fddcba335589cbbf5824458118561ffc23bb6c3e72a1f3217cce68a",
            "shared-types.xsd": "93d20dfcc6d7f451ae85a8277559b0347478c278218a42f0ef41dcc5550a2090",
            "version.xsd": "cef0dcc112239457776cab33a5adeed0cf61c344e05bb5c6c4674c2df3643fa6",
            "visinfo.xsd": "0855bc002310b4a9decd67b1b21631bd2e0368f0878183da8448e34d807e7418",
        },
    ),
    "api": (
        "BCF-API/701e5ceb3548b2feec73f4ec56f5a1d6112bd16f/Schemas",
        {
            "Collaboration/Action/comment_actions.json": "3c22e7ab406846710c6f485715f9bb1898f6bfe8bc6dd4dd8c44ba6cce63bedd",
            "Collaboration/Action/project_actions.json": "9842ab9c0024e10911d103cfcd8263a856327bd749c14866bb5b728cb7b5d884",
            "Collaboration/Action/topic_actions.json": "2c586cc1c5b3617c895798d2528a41e5b7945766c392e9bc61e3012f49332fe9",
            "Collaboration/Comment/comment_GET.json": "c13d28e9202c48089687ff4e33942f6eb6eaeac57bc8f4b9b48faae1f195bab5",
            "Collaboration/Document/document_GET.json": "b699243da65038ec313bade291f3bff561d3403d4791d2e5fe0eb01301e65e17",
            "Collaboration/DocumentReference/document_reference_GET.json": "82fdf4e12b267e218ebe8af19ffed983b1b75b659a787d6bd3194ab73e802073",
            "Collaboration/File/file_GET.json": "fdcca00e51eb341c918e82e3a2e41cd4dc1687c8e3e9b007cb35b72fb5bd848e",
            "Collaboration/Topic/bim_snippet.json": "55d8690a011228d1498d9268a4dc0cff82c70554835633341ffac18065835dea",
            "Collaboration/Topic/topic_GET.json": "a6685e9fb1302bec7dbf50f26f05664129b057360e8bf9fbcaf665f9003e979c",
            "Collaboration/Viewpoint/bitmap_POST.json": "aefcd8395c7a81d620b68c76d9a6f96c6dd308268cd84423270ae53a304220f6",
            "Collaboration/Viewpoint/clipping_plane.json": "35afb77e0ddec8501eb5d6b9d7292529b1ee71286c602aea86c5429beef0c7d6",
            "Collaboration/Viewpoint/coloring.json": "ced21cebac5c2bfe7772a6e33c967d00193cc698b6f927ad1a9efa6ce55e46e2",
            "Collaboration/Viewpoint/component.json": "6ad55a468f6d8069e4512fea1307a8d8cf2080d6ad1158cbefafc1ce0e1f6c88",
            "Collaboration/Viewpoint/component_list.json": "8370fedd603ace62e90861f24b363cbb1366f991dd8651c7b1d453f16c542b1d",
            "Collaboration/Viewpoint/components.json": "8fc8e937d7c7e67c66f1114b82ba235180df0fcd23d0f6e1cf562785a2cc91e0",
            "Collaboration/Viewpoint/direction.json": "a5b616c1fa53d7f57771c2982fac30d302d9bb4fe2fce536c98353c9e5acbce6",
            "Collaboration/Viewpoint/line.json": "4a17a91886f67352e063bbf75e385e1805e3f22c194446a874d56f77c81b6a8e",
            "Collaboration/Viewpoint/location.json": "1daf3b64dc7a908d41671009535d5b93f9de3c65baf786a1fa8b24f3f0c715f1",
            "Collaboration/Viewpoint/orthogonal_camera.json": "3e87e8badece4e35760e71e1bdee2e0f9630f273963a034375b230242d012468",
            "Collaboration/Viewpoint/perspective_camera.json": "a4c7f8acb7eebcbc9d13dd8bfc17fbb60c6dcbce7d9cde08e51f5fcd735fc082",
            "Collaboration/Viewpoint/point.json": "948a12f831357e029b82aa016699010709bcb52a13fab26364190f0a04afb3c7",
            "Collaboration/Viewpoint/snapshot_POST.json": "a634721cd5e1709020962185cf131f8aa8c7defd1eedb50c978a9131fa54da0a",
            "Collaboration/Viewpoint/view_setup_hints.json": "03618ae75fcb4b7a142a8bb12e9de1be50f9c4d6db97ac04e46a6cf796f37fe6",
            "Collaboration/Viewpoint/viewpoint_POST.json": "ae82016ebdd6c4def1027890c08ad21b32465c4aa9b3b9d8b6cad34bea1ca4ef",
            "Collaboration/Viewpoint/visibility.json": "b781595db725af91020f2981a24dde2f488f56bf5c89f21a9af5631b9b24a698",
            "Project/extensions_GET.json": "fd3fe7458111740844d9c31e9ebc1271bfc3caa97bcdbf0356147d47ba98859c",
            "Project/project_GET.json": "82b553a9c3a0f9a81e2f4eb534300c4c1bfc240c1f16f92c6fe80d48abb0937f",
        },
    ),
}

# The schema of an XML file by its root element.
FILES = {
    "DocumentInfo": "documents.xsd",
    "Extensions": "extensions.xsd",
    "Markup": "markup.xsd",
    "ProjectExtension": "project.xsd",
    "ProjectInfo": "project.xsd",
    "Version": "version.xsd",
    "VisualizationInfo": "visinfo.xsd",
}


def _download(url: str) -> bytes:
    attempts = 3
    for attempt in range(1, attempts + 1):
        try:
            with urllib.request.urlopen(url, timeout=60) as response:
                return response.read()
        except OSError:  # no connection, or it was too slow
            if attempt == attempts:
                raise
    raise AssertionError


def download_schemas(folder: Path) -> None:
    """Downloads the schemas that are not in `folder` yet."""
    for version, (source, files) in SOURCES.items():
        for name, sha256 in files.items():
            path = folder / version / name
            if (
                path.exists()
                and hashlib.sha256(path.read_bytes()).hexdigest() == sha256
            ):
                continue
            url = f"{URL}/{source}/{name}"
            data = _download(url)
            if hashlib.sha256(data).hexdigest() != sha256:
                msg = f"{url} has changed: unexpected checksum"
                raise ValueError(msg)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)


# The types of JSON in the schemas of the API.
TYPES = {
    "array": list,
    "boolean": bool,
    "integer": int,
    "null": type(None),
    "number": int | float,
    "object": dict,
    "string": str,
}
# What the schemas say besides these is only for people.
KEYWORDS = {"$ref", "enum", "items", "properties", "required", "type"}
KEYWORDS |= {"$schema", "default", "description", "format", "title"}


class Schemas:
    """The schemas of all versions, which decide what is valid."""

    def __init__(self, folder: Path) -> None:
        self._folder = folder
        self.root = cache(self._root)
        self._validator = cache(self._load_validator)
        self._json = cache(self._load_json)

    def _root(self, version: str, tag: str) -> Any:
        """The declaration of a root element, an `XsdElement`."""
        path = self._folder / version / FILES[tag]
        return xmlschema.XMLSchema10(path).elements[tag]

    def _load_validator(self, version: str, name: str) -> etree.XMLSchema:
        return etree.XMLSchema(etree.parse(self._folder / version / name))

    def _load_json(self, name: str) -> dict[str, Any]:
        return json.loads((self._folder / "api" / name).read_text("utf-8"))

    def is_valid(self, version: str, xml: bytes) -> bool:
        """Whether libxml2 accepts a file."""
        root = etree.fromstring(xml)
        return self._validator(version, FILES[str(root.tag)]).validate(root)

    def json_errors(self, name: str, value: Any, place: str = "") -> list[str]:
        """Why a JSON value does not follow a schema of the API.

        The schemas have the form of draft 3, in which `required` is part of a property.
        """
        return self._errors(name, self._json(name), value, place)

    def _errors(
        self, name: str, schema: dict[str, Any], value: Any, place: str
    ) -> list[str]:
        assert schema.keys() <= KEYWORDS
        if "$ref" in schema:
            other = posixpath.join(posixpath.dirname(name), schema["$ref"])
            return self.json_errors(posixpath.normpath(other), value, place)
        types = schema["type"]
        types = [types] if isinstance(types, str) else types
        is_right = any(isinstance(value, TYPES[it]) for it in types)
        # `True` is an `int` in Python.
        if not is_right or (isinstance(value, bool) and "boolean" not in types):
            return [f"{place}: {value!r} is none of {types}"]
        errors = []
        if value not in schema.get("enum", [value]):
            errors.append(f"{place}: {value!r} is none of {schema['enum']}")
        if isinstance(value, list):
            for number, it in enumerate(value):
                own = f"{place}[{number}]"
                errors += self._errors(name, schema["items"], it, own)
        elif isinstance(value, dict):
            for key, inner in schema["properties"].items():
                if key in value:
                    own = f"{place}.{key}"
                    errors += self._errors(name, inner, value[key], own)
                elif inner.get("required"):
                    errors.append(f"{place}.{key}: missing")
            unknown = value.keys() - schema["properties"].keys()
            errors += [f"{place}.{key}: unknown" for key in sorted(unknown)]
        return errors
