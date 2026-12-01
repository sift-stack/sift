"""Tests for SiftEnum: values from a newer server decode instead of raising."""

from __future__ import annotations

import asyncio
import threading
import warnings
from typing import TYPE_CHECKING, Iterator

import pytest
from pydantic import BaseModel, ValidationError
from sift.test_reports.v1 import test_reports_pb2

from sift_client._tests.util.sift_client_classes import iter_sift_client_classes
from sift_client.errors import SiftUnknownEnumValueWarning
from sift_client.sift_types import SiftEnum
from sift_client.sift_types._base import _unknown_members
from sift_client.sift_types.test_report import TestReport, TestStatus

if TYPE_CHECKING:
    from google.protobuf.descriptor import EnumDescriptor


def _next_int(enum_cls: type[SiftEnum]) -> int:
    return max(member.value for member in enum_cls) + 1


def _sift_enum_subclasses() -> list[type[SiftEnum]]:
    return [
        cls
        for cls in iter_sift_client_classes()
        if issubclass(cls, SiftEnum) and cls is not SiftEnum
    ]


@pytest.fixture
def enum_warnings() -> Iterator[list[warnings.WarningMessage]]:
    """Record the SiftUnknownEnumValueWarnings issued during the test."""
    # Forget unknown members from earlier tests so each test sees its first warning.
    _unknown_members.clear()
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        yield caught


def _unknown_value_warnings(caught: list[warnings.WarningMessage]) -> list[warnings.WarningMessage]:
    return [w for w in caught if w.category is SiftUnknownEnumValueWarning]


def test_unknown_value_decodes_to_a_member_that_keeps_it(
    enum_warnings: list[warnings.WarningMessage],
):
    value = _next_int(TestStatus)
    proto = test_reports_pb2.TestReport(test_report_id="t1", status=value)  # type: ignore[arg-type]

    report = TestReport._from_proto(proto)
    TestReport._from_proto(proto)

    status = report.status
    assert status.name == f"UNKNOWN_{value}"
    assert status.value == value
    assert status is TestStatus(value)
    assert status not in list(TestStatus)
    assert report._to_proto().status == value
    with pytest.raises(ValueError, match="TestStatus has no name for value"):
        status.to_filter_str()
    assert [str(w.message) for w in _unknown_value_warnings(enum_warnings)] == [
        f"TestStatus has no member for value {value}. The Sift server may be newer than "
        "this client. Upgrade sift-stack-py to decode this value."
    ]


def test_non_numbers_raise_and_are_not_cached():
    class Model(BaseModel):
        status: TestStatus

    before = len(_unknown_members)
    for value in ("PASSED", 1.5, None, b"x"):
        with pytest.raises(ValueError, match="is not a valid TestStatus"):
            TestStatus(value)
    with pytest.raises(ValidationError):
        Model(status="PASSED")  # type: ignore[arg-type]
    assert len(_unknown_members) == before


def test_warning_as_error_raises_on_every_lookup():
    _unknown_members.clear()
    value = _next_int(TestStatus)
    with warnings.catch_warnings():
        warnings.simplefilter("error", SiftUnknownEnumValueWarning)
        for _ in range(2):
            with pytest.raises(SiftUnknownEnumValueWarning):
                TestStatus(value)


def test_warning_points_at_the_caller(enum_warnings: list[warnings.WarningMessage]):
    # This test file is inside the SDK package, so run the lookup as code from outside it.
    user_code = compile("TestStatus(value)", "<user code>", "exec")
    exec(user_code, {"TestStatus": TestStatus, "value": _next_int(TestStatus)})

    # The sync client decodes on an event loop thread, where no caller frame exists.
    async def decode() -> None:
        TestStatus(_next_int(TestStatus) + 1)

    thread = threading.Thread(target=asyncio.run, args=(decode(),))
    thread.start()
    thread.join()

    filenames = [w.filename for w in _unknown_value_warnings(enum_warnings)]
    assert filenames == ["<user code>", __file__]


def test_proto_enum_is_required_and_can_be_inherited():
    with pytest.raises(TypeError, match="_NoProto must implement _proto_enum"):

        class _NoProto(SiftEnum):
            RED = 1

    class _Base(SiftEnum):
        @classmethod
        def _proto_enum(cls) -> EnumDescriptor:
            return test_reports_pb2.TestStatus.DESCRIPTOR

    class _Status(_Base):
        PASSED = 2

    assert _Status.PASSED.to_filter_str() == "TEST_STATUS_PASSED"


@pytest.mark.parametrize("enum_cls", _sift_enum_subclasses(), ids=lambda c: c.__name__)
def test_every_member_is_a_number_of_its_proto_enum(enum_cls: type[SiftEnum]):
    descriptor = enum_cls._proto_enum()
    for member in enum_cls:
        assert type(member.value) is int
        assert member.value in descriptor.values_by_number, (
            f"{member!r} is not in {descriptor.name}"
        )
