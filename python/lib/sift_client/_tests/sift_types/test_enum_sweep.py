"""Decode every enum field of every `_from_proto` with a value a newer server could send.

The test finds each class in `sift_client` that defines `_from_proto`, reads the proto
message it takes, and walks the message descriptor for enum fields, including nested,
repeated, and map fields. For each field it sets the highest defined value + 1 and
checks that `_from_proto` does not raise. A new type or enum field is covered without
a change to this test.
"""

from __future__ import annotations

import inspect
import sys
from typing import Any, Callable

import pytest
from sift.rules.v1.rules_pb2 import Rule as RuleProto

from sift_client._tests.util.sift_client_classes import iter_sift_client_classes

pytestmark = pytest.mark.filterwarnings("ignore::sift_client.errors.SiftUnknownEnumValueWarning")

# Nested messages deeper than this are not walked. The cycle guard stops recursive
# messages first.
MAX_DEPTH = 5

# Classes whose `_from_proto` takes no resolvable proto message type.
NO_PROTO_TYPE = {
    # Generic base class.
    "sift_client.sift_types._base.BaseType",
    # Takes an untyped reference; CalculatedChannel decodes it from a nested field.
    "sift_client.sift_types.channel.ChannelReference",
}


def _rule_seed() -> RuleProto:
    proto = RuleProto()
    proto.conditions.add().actions.add()
    return proto


# A starting proto for decoders that reject an empty message for reasons unrelated
# to enums.
SEEDS: dict[str, Callable[[], Any]] = {
    "sift_client.sift_types.rule.Rule": _rule_seed,
}


def _qualname(cls: type) -> str:
    return f"{cls.__module__}.{cls.__qualname__}"


def _decoders() -> tuple[list[tuple[type, Any]], list[str]]:
    """Return (class, proto class) for each `_from_proto`, and the unresolved classes."""
    found: list[tuple[type, Any]] = []
    unresolved: list[str] = []
    for cls in iter_sift_client_classes():
        if "_from_proto" not in vars(cls):
            continue
        first = next(iter(inspect.signature(cls._from_proto).parameters.values()))  # type: ignore[attr-defined]
        annotation = first.annotation
        if isinstance(annotation, str):
            try:
                annotation = eval(annotation, vars(sys.modules[cls.__module__]))
            except Exception:
                annotation = None
        if getattr(annotation, "DESCRIPTOR", None) is None:
            unresolved.append(_qualname(cls))
            continue
        found.append((cls, annotation))
    return found, unresolved


DECODERS, UNRESOLVED = _decoders()


def _is_map(field: Any) -> bool:
    return field.message_type is not None and field.message_type.GetOptions().map_entry


def _is_repeated(field: Any) -> bool:
    # `label` is deprecated in newer protobuf releases.
    is_repeated = getattr(field, "is_repeated", None)
    if is_repeated is not None:
        return bool(is_repeated)
    return bool(field.label == field.LABEL_REPEATED)


def _target(field: Any) -> Any:
    """Return the field that holds the data: the value field of a map, else the field."""
    return field.message_type.fields_by_name["value"] if _is_map(field) else field


def _enum_paths(descriptor: Any, depth: int = 0, seen: tuple[str, ...] = ()) -> list[list[Any]]:
    """Return the field paths from a message to each enum field it can reach."""
    if depth > MAX_DEPTH or descriptor.full_name in seen:
        return []
    seen = (*seen, descriptor.full_name)
    paths: list[list[Any]] = []
    for field in descriptor.fields:
        target = _target(field)
        if target.enum_type is not None:
            # Well-known types such as google.protobuf.NullValue are closed.
            if not target.enum_type.full_name.startswith("google."):
                paths.append([field])
        elif target.message_type is not None:
            paths.extend(
                [field, *rest] for rest in _enum_paths(target.message_type, depth + 1, seen)
            )
    return paths


def _map_key(field: Any) -> Any:
    key = field.message_type.fields_by_name["key"]
    if key.type == key.TYPE_STRING:
        return "key"
    if key.type == key.TYPE_BOOL:
        return True
    return 1


def _set_path(message: Any, path: list[Any], number: int) -> None:
    """Set the enum field at the end of `path` to `number`, creating parents."""
    field, rest = path[0], path[1:]
    container = getattr(message, field.name)
    if not rest:
        if _is_map(field):
            container[_map_key(field)] = number
        elif _is_repeated(field):
            container.append(number)
        else:
            setattr(message, field.name, number)
        return
    if _is_map(field):
        child = container[_map_key(field)]
    elif _is_repeated(field):
        child = container.add()
    else:
        child = container
    _set_path(child, rest, number)


def _cases() -> list[Any]:
    return [
        pytest.param(
            cls,
            proto_class,
            path,
            id=f"{cls.__name__}.{'.'.join(field.name for field in path)}",
        )
        for cls, proto_class in DECODERS
        for path in _enum_paths(proto_class.DESCRIPTOR)
    ]


def _seed(cls: type, proto_class: type) -> Any:
    seed = SEEDS.get(_qualname(cls))
    return seed() if seed else proto_class()


def test_every_from_proto_has_a_proto_type():
    assert sorted(set(UNRESOLVED) - NO_PROTO_TYPE) == []


@pytest.mark.parametrize(
    ("cls", "proto_class"), DECODERS, ids=[cls.__name__ for cls, _ in DECODERS]
)
def test_from_proto_decodes_its_seed(cls: type, proto_class: type):
    """A decoder that rejects an empty proto needs an entry in SEEDS."""
    cls._from_proto(_seed(cls, proto_class))  # type: ignore[attr-defined]


@pytest.mark.parametrize(("cls", "proto_class", "path"), _cases())
def test_from_proto_decodes_unknown_enum_value(cls: type, proto_class: type, path: list[Any]):
    proto = _seed(cls, proto_class)
    unknown = max(value.number for value in _target(path[-1]).enum_type.values) + 1
    _set_path(proto, path, unknown)
    cls._from_proto(proto)  # type: ignore[attr-defined]
