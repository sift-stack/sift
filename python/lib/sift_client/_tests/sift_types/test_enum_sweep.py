"""Decode every enum field of every `_from_proto` with a value a newer server could send.

The test finds each class in `sift_client` that defines `_from_proto`, reads the proto
message it takes, and walks the message descriptor for enum fields, including nested,
repeated, and map fields. For each field it sets the highest defined value + 1 and
checks that `_from_proto` does not raise. A new type or enum field is covered without
a change to this test.
"""

from __future__ import annotations

import importlib
import inspect
import logging
import pkgutil
import sys
from typing import Any, Callable, Iterator

import pytest
from sift.annotation_logs.v1.annotation_logs_pb2 import AnnotationCommentBodyElement
from sift.rules.v1.rules_pb2 import Rule as RuleProto

import sift_client
from sift_client.sift_types._base import logger as enum_logger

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
    "sift_client.sift_types.annotation.AnnotationCommentElement": lambda: (
        AnnotationCommentBodyElement(text="x")
    ),
    "sift_client.sift_types.rule.Rule": _rule_seed,
}


def _qualname(cls: type) -> str:
    return f"{cls.__module__}.{cls.__qualname__}"


def _decoders() -> tuple[list[tuple[type, Any]], list[str]]:
    """Return (class, proto class) for each `_from_proto`, and the unresolved classes."""
    found: list[tuple[type, Any]] = []
    unresolved: list[str] = []
    for info in pkgutil.walk_packages(sift_client.__path__, "sift_client."):
        if "._tests" in info.name:
            continue
        module = importlib.import_module(info.name)
        for cls in vars(module).values():
            if (
                not inspect.isclass(cls)
                or cls.__module__ != module.__name__
                or "_from_proto" not in vars(cls)
            ):
                continue
            first = next(iter(inspect.signature(cls._from_proto).parameters.values()))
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


def _is_map(field: Any) -> bool:
    return field.message_type is not None and field.message_type.GetOptions().map_entry


def _is_repeated(field: Any) -> bool:
    # `label` is deprecated in newer protobuf releases.
    is_repeated = getattr(field, "is_repeated", None)
    if is_repeated is not None:
        return bool(is_repeated)
    return bool(field.label == field.LABEL_REPEATED)


def _leaf_enum(field: Any) -> Any:
    if _is_map(field):
        return field.message_type.fields_by_name["value"].enum_type
    return field.enum_type


def _enum_paths(descriptor: Any, depth: int = 0, seen: tuple[str, ...] = ()) -> list[list[Any]]:
    """Return the field paths from a message to each enum field it can reach."""
    if depth > MAX_DEPTH or descriptor.full_name in seen:
        return []
    seen = (*seen, descriptor.full_name)
    paths: list[list[Any]] = []
    for field in descriptor.fields:
        if _is_map(field):
            value = field.message_type.fields_by_name["value"]
            if value.enum_type is not None:
                paths.append([field])
            elif value.message_type is not None:
                paths.extend(
                    [field, *rest] for rest in _enum_paths(value.message_type, depth + 1, seen)
                )
        elif field.enum_type is not None:
            paths.append([field])
        elif field.message_type is not None:
            paths.extend(
                [field, *rest] for rest in _enum_paths(field.message_type, depth + 1, seen)
            )
    # Well-known types such as google.protobuf.NullValue are closed.
    return [path for path in paths if not _leaf_enum(path[-1]).full_name.startswith("google.")]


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


def _cases() -> Iterator[Any]:
    decoders, _ = _decoders()
    for cls, proto_class in decoders:
        for path in _enum_paths(proto_class.DESCRIPTOR):
            field_path = ".".join(field.name for field in path)
            yield pytest.param(cls, proto_class, path, id=f"{cls.__name__}.{field_path}")


@pytest.fixture(autouse=True)
def _quiet_enum_warnings() -> Iterator[None]:
    previous = enum_logger.level
    enum_logger.setLevel(logging.ERROR)
    try:
        yield
    finally:
        enum_logger.setLevel(previous)


def _seed(cls: type, proto_class: type) -> Any:
    seed = SEEDS.get(_qualname(cls))
    return seed() if seed else proto_class()


def test_every_from_proto_has_a_proto_type():
    _, unresolved = _decoders()
    assert sorted(set(unresolved) - NO_PROTO_TYPE) == []


@pytest.mark.parametrize("cls", [cls for cls, _ in _decoders()[0]], ids=lambda c: c.__name__)
def test_from_proto_decodes_its_seed(cls: type):
    """A decoder that rejects an empty proto needs an entry in SEEDS."""
    proto_class = dict(_decoders()[0])[cls]
    cls._from_proto(_seed(cls, proto_class))  # type: ignore[attr-defined]


@pytest.mark.parametrize(("cls", "proto_class", "path"), list(_cases()))
def test_from_proto_decodes_unknown_enum_value(cls: type, proto_class: type, path: list[Any]):
    proto = _seed(cls, proto_class)
    unknown = max(value.number for value in _leaf_enum(path[-1]).values) + 1
    _set_path(proto, path, unknown)
    cls._from_proto(proto)  # type: ignore[attr-defined]
