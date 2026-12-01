from __future__ import annotations

import difflib
import functools
import re
import threading
import warnings
from abc import ABC, abstractmethod
from datetime import datetime
from enum import Enum
from typing import (
    TYPE_CHECKING,
    Any,
    Callable,
    ClassVar,
    Generic,
    Mapping,
    Protocol,
    TypeVar,
)

from google.protobuf import field_mask_pb2, message
from pydantic import BaseModel, ConfigDict, Field, PrivateAttr, model_validator

from sift_client._internal.util.util import caller_stacklevel
from sift_client.errors import SiftIgnoredInputWarning, SiftUnknownEnumValueWarning

if TYPE_CHECKING:
    from sift_client.client import SiftClient


_unknown_members: dict[tuple[type[Enum], int | str], Enum] = {}
_unknown_members_lock = threading.Lock()

ProtoT = TypeVar("ProtoT", bound=message.Message)
SelfT = TypeVar("SelfT", bound="BaseType")
SiftEnumT = TypeVar("SiftEnumT", bound="SiftEnum")


class BaseTypeProtocol(Protocol):
    """Protocol for defining public properties for types that inherit from BaseType."""

    @property
    def client(self) -> SiftClient: ...

    @property
    def id_(self) -> str | None: ...

    @property
    def _id_or_error(self) -> str: ...


class BaseType(BaseModel, Generic[ProtoT, SelfT], ABC):
    model_config = ConfigDict(frozen=True)

    id_: str | None = None
    proto: Any | None = Field(default=None, exclude=True)  # For user reference only
    _client: SiftClient | None = None

    @property
    def client(self) -> SiftClient:
        if self._client is None:
            raise AttributeError(
                "Sift client not set. Please retrieve with the SiftClient to use this method."
            )
        return self._client

    @property
    def _id_or_error(self) -> str:
        """Get the ID of this instance or raise an error if it's not set for type safe usage."""
        if self.id_ is None:
            raise ValueError("ID is not set")
        return self.id_

    @classmethod
    @abstractmethod
    def _from_proto(cls, proto: ProtoT, sift_client: SiftClient | None = None) -> SelfT: ...

    def _apply_client_to_instance(self, client: SiftClient) -> None:
        # This bypasses the frozen status of the model
        self.__dict__["_client"] = client

    def _update(self, other: BaseType[ProtoT, SelfT]) -> BaseType[ProtoT, SelfT]:
        """Update this instance with the values from another instance."""
        # This bypasses the frozen status of the model
        for key in other.__class__.model_fields.keys():
            if key in self.__class__.model_fields:
                self.__dict__.update({key: getattr(other, key)})

        # Make sure we also update the proto since it is excluded
        self.__dict__["proto"] = other.proto

        return self

    @model_validator(mode="after")
    def _validate_timezones(self):
        """Validate datetime fiels have timezone information."""
        for field_name in self.__class__.model_fields.keys():
            val = getattr(self, field_name)
            if isinstance(val, datetime) and val.tzinfo is None:
                raise ValueError(f"{field_name} must have timezone information")

        return self


class MappingHelper(BaseModel):
    """Helper class for mapping fields to proto attributes and update fields
    Args:
        proto_attr_path: The path to the proto attribute to update
        update_field: The optional field to set in the update mask
        converter: The optional proto class or function to use for converting the value of associated field.
    """

    proto_attr_path: str
    update_field: str | None = None
    converter: type[Any] | Callable[[Any], Any] | None = None


class ModelCreateUpdateBase(BaseModel, ABC):
    """Base class for Pydantic models that generate proto messages."""

    model_config = ConfigDict(frozen=False)
    _to_proto_helpers: ClassVar[dict[str, MappingHelper]] = {}
    _field_helpers_called: set[str] = set()

    def __init__(self, **data: Any):
        super().__init__(**data)

    @model_validator(mode="before")
    @classmethod
    def _warn_on_unknown_keys(cls, data: Any) -> Any:
        """Warn for input keys that are not fields of this model.

        Pydantic's default ``extra="ignore"`` drops an unrecognized key in
        silence. A create then omits that field, and an update carries an empty
        field mask, which the API rejects.

        Warn rather than raise, since a reporting mistake must not fail a test
        run in progress. ``filterwarnings`` promotes it to an error. A model that
        sets ``extra="forbid"`` raises on its own and is left alone; that is what
        ``PhaseCreate`` does, and forbidding here instead would abort a live test
        run over a dropped field.
        """
        if not isinstance(data, dict) or cls.model_config.get("extra") == "forbid":
            return data
        unknown = [key for key in data if key not in cls.model_fields]
        if not unknown:
            return data
        known = sorted(cls.model_fields)
        for key in unknown:
            close = difflib.get_close_matches(str(key), known, n=1, cutoff=0.6)
            hint = f" (did you mean `{close[0]}`?)" if close else ""
            warnings.warn(
                f"Unknown field `{key}` for {cls.__name__}{hint}; ignored.",
                SiftIgnoredInputWarning,
                stacklevel=caller_stacklevel(),
            )
        return data

    @model_validator(mode="after")
    def _check_mapping_helpers(self):
        if self._to_proto_helpers:
            data = self.model_dump()
            for expected_field in self._to_proto_helpers.keys():
                if expected_field not in data:
                    raise ValueError(
                        f"MappingHelper created for {expected_field} but {self.__class__.__name__} has no matching variable names."
                    )
        return self

    def __init_subclass__(cls, **kwargs):
        super().__init_subclass__(**kwargs)
        required_annotation = "ClassVar[dict[str, MappingHelper]]"
        annotation = cls.__annotations__.get("_to_proto_helpers")
        # Check for correct annotation otherwise pydantic will not populate this properly
        if annotation and annotation != required_annotation:
            raise TypeError(
                f"{cls.__name__} must define _to_proto_helpers type as: {required_annotation}"
            )

    def _build_proto_and_paths(
        self, proto_msg, data, prefix="", already_setting_path_override=False
    ) -> list[str]:
        """Recursively build proto message and collect field paths
        Args:
            proto_msg: The proto message to build
            data: The data to build the proto message with
            prefix: The prefix to add to the field path
            already_setting_path_override: If true, skips path helper handling for this field.This ensures we don't get stuck in a loop if the expanded path includes the field name we're overriding.
        """
        paths = []
        for field_name, value in data.items():
            path = f"{prefix}.{field_name}" if prefix else field_name

            if not already_setting_path_override and field_name in self._to_proto_helpers:
                mapping_helper = self._to_proto_helpers[field_name]
                # Convert scalars here, dict and list values convert in the branches below
                if mapping_helper.converter is not None and not isinstance(value, (dict, list)):
                    value = mapping_helper.converter(value)
                # Expand the proto path to a dictionary and parse recursively
                for layer in reversed(mapping_helper.proto_attr_path.split(".")):
                    temp = {}
                    temp[layer] = value
                    value = temp
                sub_paths = self._build_proto_and_paths(
                    proto_msg, value, "", already_setting_path_override=True
                )
                if mapping_helper.update_field:
                    paths.append(mapping_helper.update_field)
            elif isinstance(value, dict):
                if (
                    field_name in self.__class__._to_proto_helpers
                    and not field_name in self._field_helpers_called
                ):
                    self._field_helpers_called.add(field_name)
                    if (
                        self.__class__._to_proto_helpers.get(field_name)
                        and self.__class__._to_proto_helpers[field_name].converter
                    ):
                        value = self.__class__._to_proto_helpers[field_name].converter(value)  # type: ignore[misc]
                    sub_paths = self._build_proto_and_paths(
                        proto_msg,
                        {field_name: value},
                        "",
                        already_setting_path_override=True,
                    )
                    paths.extend(sub_paths)
                else:
                    # Get the submessage
                    sub_msg = getattr(proto_msg, field_name)
                    # Recursively process nested fields
                    sub_paths = self._build_proto_and_paths(
                        sub_msg,
                        value,
                        path,
                        already_setting_path_override=already_setting_path_override,
                    )
                    paths.extend(sub_paths)
            elif isinstance(value, list):
                repeated_field = getattr(proto_msg, field_name)
                del repeated_field[:]  # Remove all existing items
                try:
                    repeated_field.extend(value)  # Add all new values
                except TypeError:
                    if field_name in self.__class__._to_proto_helpers:
                        assert self.__class__._to_proto_helpers[field_name].converter, (
                            f"Expecting to run a coverter given a helper was defined for: {field_name}"
                        )
                        self._field_helpers_called.add(field_name)
                        for item in value:
                            repeated_field.append(
                                self.__class__._to_proto_helpers[field_name].converter(**item)  # type: ignore
                            )
                    else:
                        raise
                paths.append(path)

            else:
                try:
                    if isinstance(value, Enum):
                        value = value.value
                    setattr(proto_msg, field_name, value)
                    paths.append(path)
                except (TypeError, AttributeError) as e:
                    raise TypeError(
                        f"Can't set {field_name} to {value} on {proto_msg.__class__.__name__}"
                    ) from e

        return paths


class ModelCreate(ModelCreateUpdateBase, Generic[ProtoT], ABC):
    """Base class for Pydantic models that generate proto messages for creation."""

    @abstractmethod
    def _get_proto_class(self) -> type[ProtoT]:
        """Get the corresponding proto class - override in subclasses since typing is not strict."""
        raise NotImplementedError("Subclasses must implement this")

    def to_proto(self) -> ProtoT:
        """Convert to proto."""
        # Get the corresponding proto class
        proto_cls: type[ProtoT] = self._get_proto_class()
        proto_msg = proto_cls()

        # Get all fields
        data = self.model_dump(exclude_unset=True, exclude_none=True)
        self._build_proto_and_paths(proto_msg, data)

        return proto_msg


class ModelUpdate(ModelCreateUpdateBase, Generic[ProtoT], ABC):
    """Base class for Pydantic models that generate proto patches with field masks."""

    _resource_id: str | None = PrivateAttr(default=None)

    @property
    def resource_id(self):
        return self._resource_id

    @resource_id.setter
    def resource_id(self, value):
        self._resource_id = value

    def to_proto_with_mask(self) -> tuple[ProtoT, field_mask_pb2.FieldMask]:
        """Convert to proto with field mask."""
        # Get the corresponding proto class
        proto_cls: type[ProtoT] = self._get_proto_class()
        proto_msg = proto_cls()

        # Get only explicitly set fields
        data = self.model_dump(exclude_unset=True, exclude_none=True)
        paths = self._build_proto_and_paths(proto_msg, data)

        self._add_resource_id_to_proto(proto_msg)
        mask = field_mask_pb2.FieldMask(paths=paths)
        return proto_msg, mask

    @abstractmethod
    def _get_proto_class(self) -> type[ProtoT]:
        """Get the corresponding proto class - override in subclasses since typing is not strict."""
        raise NotImplementedError("Subclasses must implement this")

    @abstractmethod
    def _add_resource_id_to_proto(self, proto_msg: ProtoT):
        """Assigns a resource ID (such as Asset ID) to the proto message."""
        raise NotImplementedError("Subclasses must implement this")


@functools.lru_cache(maxsize=None)
def _distribution_name(module: str) -> str | None:
    """Return the installed distribution that provides `module`, such as "sift-stack-py".

    None on Python 3.8 and 3.9, which lack `packages_distributions`, or when no
    installed distribution provides the module.
    """
    try:
        from importlib.metadata import packages_distributions  # type: ignore[attr-defined]
    except ImportError:
        return None
    names = packages_distributions().get(module.partition(".")[0])
    if not names:
        return None
    return re.sub(r"[-_.]+", "-", names[0]).lower()


def _is_proto_number(value: str) -> bool:
    """Return True if `value` is an integer in canonical string form, such as "7"."""
    try:
        return str(int(value)) == value
    except ValueError:
        return False


class SiftEnum(Enum):
    """Base for enums that mirror a Sift API proto enum.

    A value this client does not know, such as one a newer server added, decodes to an
    `UNKNOWN_<value>` member that keeps the raw value, so an update sends it back
    unchanged. Each enum and value issues one `SiftUnknownEnumValueWarning`.

    Example:
        ```python
        status = TestStatus(99)
        status.name  # "UNKNOWN_99"
        status.value  # 99
        status is TestStatus(99)  # True
        ```
    """

    @classmethod
    def _sift_package(cls) -> str:
        """Return the package that the unknown-value warning tells the user to upgrade.

        This is the installed distribution that provides the subclass's module. Where
        that lookup finds nothing, as on Python 3.8 and 3.9, it is "sift-stack-py", so a
        subclass in another package should override this to name its package.
        """
        return _distribution_name(cls.__module__) or "sift-stack-py"

    @classmethod
    def _proto_enum(cls) -> Any:
        """Return the generated proto enum that this enum mirrors, if `to_filter_str` uses it."""
        return None

    def to_filter_str(self) -> str:
        """Return the proto value name used in CEL filters, such as `ANNOTATION_STATE_FLAGGED`.

        Raises:
            ValueError: If this is an `UNKNOWN_<value>` member.
            NotImplementedError: If the enum does not name its proto enum.
        """
        proto_enum = type(self)._proto_enum()
        if proto_enum is None:
            raise NotImplementedError(f"{type(self).__name__} has no proto enum for filters.")
        return proto_enum.Name(self.value)

    @classmethod
    def _missing_(cls, value: object) -> Any:
        # bool is an int subclass, but True and False are not proto enum values.
        if isinstance(value, bool) or not isinstance(value, (int, str)):
            return None
        # Take only the members' value type (int, or str for a `(str, SiftEnum)`), so a
        # bad value of another type raises instead of adding a member to the cache.
        if not any(isinstance(value, type(member.value)) for member in cls):
            return None
        # A string enum takes only a proto number in string form, which is how
        # `_from_proto_value` passes an unknown value. Any other string is user input,
        # such as a misspelled name, and must match a member.
        if isinstance(value, str) and not _is_proto_number(value):
            return None
        key = (cls, value)
        with _unknown_members_lock:
            member = _unknown_members.get(key)
        if member is not None:
            return member
        # Warn before the member is cached. When warnings are errors, every lookup of
        # the value then raises, instead of only the first.
        warnings.warn(
            f"{cls.__name__} has no member for value {value!r}. The Sift server may be "
            f"newer than this client. Upgrade {cls._sift_package()} to decode this value.",
            SiftUnknownEnumValueWarning,
            stacklevel=caller_stacklevel(),
        )
        with _unknown_members_lock:
            member = _unknown_members.get(key)
            if member is None:
                member_type: Any = cls._member_type_  # type: ignore[attr-defined]
                if member_type is object:
                    member = object.__new__(cls)
                else:
                    member = member_type.__new__(cls, value)
                member._value_ = value
                member._name_ = f"UNKNOWN_{value}"
                _unknown_members[key] = member
        return member

    @classmethod
    def _from_proto_or_none(cls: type[SiftEnumT], value: int) -> SiftEnumT | None:
        """Map a proto number to a member, or to None for the unspecified value 0."""
        return cls(value) if value else None

    @classmethod
    def _from_proto_value(
        cls: type[SiftEnumT], mapping: Mapping[int, SiftEnumT], value: int
    ) -> SiftEnumT:
        """Map a proto number through `mapping`, else to an unknown member holding it as a string."""
        if value in mapping:
            return mapping[value]
        return cls(str(value))

    def _to_proto_value(self: SiftEnumT, mapping: Mapping[SiftEnumT, int]) -> int:
        """Map a member to its proto number. The reverse of `_from_proto_value`."""
        if self in mapping:
            return mapping[self]
        return int(self.value)
