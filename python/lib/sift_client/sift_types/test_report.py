from __future__ import annotations

import warnings
from datetime import datetime, timezone
from typing import TYPE_CHECKING, ClassVar

import pandas as pd  # noqa: TC002
from pydantic import ConfigDict, field_validator
from sift.test_reports.v1.test_reports_pb2 import (
    CreateTestReportRequest as CreateTestReportRequestProto,
)
from sift.test_reports.v1.test_reports_pb2 import (
    ErrorInfo as ErrorInfoProto,
)
from sift.test_reports.v1.test_reports_pb2 import (
    NumericBounds as NumericBoundsProto,
)
from sift.test_reports.v1.test_reports_pb2 import (
    StringBounds as StringBoundsProto,
)
from sift.test_reports.v1.test_reports_pb2 import (
    TestMeasurement as TestMeasurementProto,
)
from sift.test_reports.v1.test_reports_pb2 import TestMeasurementType as TestMeasurementTypeProto
from sift.test_reports.v1.test_reports_pb2 import (
    TestReport as TestReportProto,
)
from sift.test_reports.v1.test_reports_pb2 import TestStatus as TestStatusProto
from sift.test_reports.v1.test_reports_pb2 import (
    TestStep as TestStepProto,
)
from sift.test_reports.v1.test_reports_pb2 import TestStepType as TestStepTypeProto

from sift_client._internal.time import to_timestamp_nanos
from sift_client.sift_types._base import (
    BaseType,
    MappingHelper,
    ModelCreate,
    ModelCreateUpdateBase,
    ModelUpdate,
    SiftEnum,
)
from sift_client.sift_types._mixins.file_attachments import FileAttachmentsMixin
from sift_client.sift_types._mixins.simulated import SimulatedMixin
from sift_client.sift_types.channel import Channel
from sift_client.util.metadata import metadata_dict_to_proto, metadata_proto_to_dict

_MEASUREMENT_DESCRIPTION_MAX_LEN = 2000

if TYPE_CHECKING:
    from pathlib import Path

    from google.protobuf.descriptor import EnumDescriptor

    from sift_client.client import SiftClient


class TestStatus(SiftEnum):
    """TestStatus enum."""

    UNSPECIFIED = 0
    DRAFT = 1
    PASSED = 2
    FAILED = 3
    ABORTED = 4
    ERROR = 5
    IN_PROGRESS = 6
    SKIPPED = 7

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return TestStatusProto.DESCRIPTOR


class TestStepType(SiftEnum):
    """TestStepType enum."""

    UNSPECIFIED = 0
    SEQUENCE = 1
    GROUP = 2
    ACTION = 3
    FLOW_CONTROL = 4

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return TestStepTypeProto.DESCRIPTOR


class TestMeasurementType(SiftEnum):
    """TestMeasurementType enum."""

    UNSPECIFIED = 0
    DOUBLE = 1
    STRING = 3
    BOOLEAN = 4
    LIMIT = 5

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return TestMeasurementTypeProto.DESCRIPTOR


class TestStepBase(ModelCreateUpdateBase):
    """Base model for TestStepUpdate and TestStepCreate. Contains shared fields for all test steps. Update and create models differ mostly in what fields are required vs optional."""

    parent_step_id: str | None = None
    description: str | None = None
    error_info: ErrorInfo | None = None
    metadata: dict[str, str | float | bool] | None = None

    _to_proto_helpers: ClassVar[dict[str, MappingHelper]] = {
        "metadata": MappingHelper(
            proto_attr_path="metadata", update_field="metadata", converter=metadata_dict_to_proto
        ),
    }

    def _get_proto_class(self) -> type[TestStepProto]:
        return TestStepProto


class TestStepUpdate(TestStepBase, ModelUpdate[TestStepProto]):
    """Update model for TestStep."""

    name: str | None = None
    step_type: TestStepType | None = None
    step_path: str | None = None
    status: TestStatus | None = None
    start_time: datetime | None = None
    end_time: datetime | None = None

    def _add_resource_id_to_proto(self, proto_msg: TestStepProto):
        if self._resource_id is None:
            raise ValueError("Resource ID must be set before adding to proto")
        proto_msg.test_step_id = self._resource_id


class TestStepCreate(TestStepBase, ModelCreate[TestStepProto]):
    """Create model for TestStep."""

    test_report_id: str
    name: str
    step_type: TestStepType
    step_path: str
    status: TestStatus
    start_time: datetime
    end_time: datetime

    def to_proto(self) -> TestStepProto:
        """Convert to protobuf message with custom logic."""
        proto = TestStepProto(
            test_report_id=self.test_report_id,
            name=self.name,
            step_type=self.step_type.value,  # type: ignore
            step_path=self.step_path,
            status=self.status.value,  # type: ignore
        )

        proto.start_time.FromDatetime(self.start_time)
        proto.end_time.FromDatetime(self.end_time)

        if self.parent_step_id:
            proto.parent_step_id = self.parent_step_id

        if self.description:
            proto.description = self.description

        if self.error_info:
            proto.error_info.CopyFrom(self.error_info._to_proto())

        if self.metadata:
            proto.metadata.extend(metadata_dict_to_proto(self.metadata))

        return proto


class TestStep(BaseType[TestStepProto, "TestStep"], FileAttachmentsMixin, SimulatedMixin):
    """TestStep model representing a step in a test.

    ``start_time`` and ``end_time`` are nanosecond timestamps, the same
    resolution as channel data from ``get_data``.
    """

    # pandas.Timestamp has no pydantic schema, so it is validated with isinstance.
    model_config = ConfigDict(arbitrary_types_allowed=True)

    test_report_id: str
    parent_step_id: str | None = None
    name: str
    description: str | None = None
    step_type: TestStepType
    step_path: str
    status: TestStatus
    start_time: pd.Timestamp | datetime
    end_time: pd.Timestamp | datetime
    error_info: ErrorInfo | None = None
    # NOTE: update() replaces this map wholesale. See TODO(metadata-mixin) in
    # sift_types/_mixins/metadata.py before adding keys at runtime.
    metadata: dict[str, str | float | bool] | None = None
    # Set by the resource layer when this instance was produced from a logging-mode call
    _log_file: str | Path | None = None
    # Set by the low-level wrapper when this instance came from the simulate path
    _simulated: bool = False

    @classmethod
    def _from_proto(cls, proto: TestStepProto, sift_client: SiftClient | None = None) -> TestStep:
        return cls(
            proto=proto,
            id_=proto.test_step_id,
            test_report_id=proto.test_report_id,
            parent_step_id=proto.parent_step_id if proto.parent_step_id else None,
            name=proto.name,
            description=proto.description if proto.description else None,
            step_type=TestStepType(proto.step_type),
            step_path=proto.step_path,
            status=TestStatus(proto.status),
            start_time=to_timestamp_nanos(proto.start_time),
            end_time=to_timestamp_nanos(proto.end_time),
            error_info=ErrorInfo._from_proto(proto.error_info, sift_client)
            if proto.HasField("error_info")
            else None,
            metadata=metadata_proto_to_dict(proto.metadata) if proto.metadata else None,  # type: ignore[arg-type]
            _client=sift_client,
        )

    def _to_proto(self) -> TestStepProto:
        """Convert to protobuf message."""
        proto = TestStepProto(
            test_step_id=self.id_ or "",
            test_report_id=self.test_report_id,
            name=self.name,
            step_type=self.step_type.value,  # type: ignore
            step_path=self.step_path,
            status=self.status.value,  # type: ignore
        )

        proto.start_time.FromDatetime(self.start_time)
        proto.end_time.FromDatetime(self.end_time)

        if self.parent_step_id:
            proto.parent_step_id = self.parent_step_id

        if self.description:
            proto.description = self.description

        if self.error_info:
            proto.error_info.CopyFrom(self.error_info._to_proto())

        if self.metadata:
            proto.metadata.extend(metadata_dict_to_proto(self.metadata))

        return proto

    def update(
        self,
        update: TestStepUpdate | dict,
        log_file: str | Path | None = None,
    ) -> TestStep:
        """Update the TestStep.

        If `log_file` is omitted, the resource layer falls back to the value
        cached on `self` from the create call (offline/logging mode).
        """
        updated_test_step = self.client.test_results.update_step(
            test_step=self, update=update, log_file=log_file
        )
        self._update(updated_test_step)
        return self

    @property
    def measurements(self) -> list[TestMeasurement]:  # type: ignore
        """Get the TestMeasurements for the TestStep."""
        return self.client.test_results.list_measurements(test_steps=[self])  # type: ignore


class NumericBounds(BaseType[NumericBoundsProto, "NumericBounds"]):
    """NumericBounds model representing numeric bounds for test measurements."""

    min: float | None = None
    max: float | None = None

    @classmethod
    def _from_proto(
        cls, proto: NumericBoundsProto, sift_client: SiftClient | None = None
    ) -> NumericBounds:
        return cls(
            proto=proto,
            min=proto.min if proto.HasField("min") else None,
            max=proto.max if proto.HasField("max") else None,
            _client=sift_client,
        )

    def _to_proto(self) -> NumericBoundsProto:
        """Convert to protobuf message."""
        return NumericBoundsProto(min=self.min, max=self.max)

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, NumericBounds):
            return False
        return self.min == other.min and self.max == other.max


class TestMeasurementBase(ModelCreateUpdateBase):
    """Base model for TestMeasurementUpdate and TestMeasurementCreate. Contains shared fields for all test measurements. Update and create models differ mostly in what fields are required vs optional."""

    numeric_value: float | None = None
    string_value: str | None = None
    boolean_value: bool | None = None
    unit: str | None = None
    numeric_bounds: NumericBounds | None = None
    string_expected_value: str | None = None
    measurement_type: TestMeasurementType | None = None
    description: str | None = None
    metadata: dict[str, str | float | bool] | None = None
    channel_names: list[str] | list[Channel] | None = None

    _to_proto_helpers: ClassVar[dict[str, MappingHelper]] = {
        "string_expected_value": MappingHelper(
            proto_attr_path="string_bounds.expected_value", update_field="string_bounds"
        ),
        "unit": MappingHelper(proto_attr_path="unit.abbreviated_name", update_field="unit"),
        "metadata": MappingHelper(
            proto_attr_path="metadata", update_field="metadata", converter=metadata_dict_to_proto
        ),
    }

    def _get_proto_class(self) -> type[TestMeasurementProto]:
        return TestMeasurementProto

    def _resolve_measurement_type(self) -> TestMeasurementType:
        if self.numeric_value is not None:
            return TestMeasurementType.DOUBLE
        elif self.string_value is not None:
            return TestMeasurementType.STRING
        elif self.boolean_value is not None:
            return TestMeasurementType.BOOLEAN
        else:
            raise ValueError("No measurement value provided")

    @field_validator("description", mode="after")
    @classmethod
    def _truncate_description(cls, value: str | None) -> str | None:
        if value is None or len(value) <= _MEASUREMENT_DESCRIPTION_MAX_LEN:
            return value
        warnings.warn(
            f"TestMeasurement description exceeds {_MEASUREMENT_DESCRIPTION_MAX_LEN} "
            f"characters ({len(value)}); truncating to fit the server limit.",
            stacklevel=2,
        )
        return value[:_MEASUREMENT_DESCRIPTION_MAX_LEN]


class TestMeasurementUpdate(TestMeasurementBase, ModelUpdate[TestMeasurementProto]):
    """Update model for TestMeasurement."""

    name: str | None = None
    passed: bool | None = None
    timestamp: datetime | None = None

    def _add_resource_id_to_proto(self, proto_msg: TestMeasurementProto):
        if self._resource_id is None:
            raise ValueError("Resource ID must be set before adding to proto")
        proto_msg.measurement_id = self._resource_id


class TestMeasurementCreate(TestMeasurementBase, ModelCreate[TestMeasurementProto]):
    """Create model for TestMeasurement."""

    name: str
    test_step_id: str
    passed: bool
    timestamp: datetime

    def to_proto(self) -> TestMeasurementProto:
        """Convert to protobuf message with custom logic."""
        proto = TestMeasurementProto(
            measurement_type=self.measurement_type.value
            if self.measurement_type
            else self._resolve_measurement_type().value,  # type: ignore
            name=self.name,
            test_step_id=self.test_step_id,
            passed=self.passed,
        )

        proto.timestamp.FromDatetime(self.timestamp)

        if self.unit:
            proto.unit.abbreviated_name = self.unit
        if self.numeric_value is not None:
            proto.numeric_value = self.numeric_value
        elif self.string_value is not None:
            proto.string_value = self.string_value
        elif self.boolean_value is not None:
            proto.boolean_value = self.boolean_value

        if self.numeric_bounds:
            proto.numeric_bounds.CopyFrom(self.numeric_bounds._to_proto())

        if self.string_expected_value:
            proto.string_bounds.CopyFrom(
                StringBoundsProto(expected_value=self.string_expected_value)
            )

        if self.description:
            proto.description = self.description

        if self.metadata:
            proto.metadata.extend(metadata_dict_to_proto(self.metadata))

        if self.channel_names:
            proto.channel_names.extend(
                c.name if isinstance(c, Channel) else c for c in self.channel_names
            )

        return proto


class TestMeasurement(BaseType[TestMeasurementProto, "TestMeasurement"], SimulatedMixin):
    """TestMeasurement model representing a measurement in a test."""

    measurement_type: TestMeasurementType
    name: str
    test_step_id: str
    test_report_id: str | None = None  # Read only
    numeric_value: float | None = None
    string_value: str | None = None
    boolean_value: bool | None = None
    unit: str | None = None
    numeric_bounds: NumericBounds | None = None
    string_expected_value: str | None = None
    passed: bool
    timestamp: datetime
    description: str | None = None
    # NOTE: update() replaces this map wholesale. See TODO(metadata-mixin) in
    # sift_types/_mixins/metadata.py before adding keys at runtime.
    metadata: dict[str, str | float | bool] | None = None
    channel_names: list[str] | None = None

    # Set by the resource layer when this instance was produced from a logging-mode call
    _log_file: str | Path | None = None
    # Set by the low-level wrapper when this instance came from the simulate path
    _simulated: bool = False

    def __str__(self) -> str:
        """Human-readable form: ``[STATUS] name = value [unit] (bounds)``.

        Used for failure messages, logs, and the REPL. The string omits whichever
        parts aren't set (no unit, no bounds), and falls back to ``?`` if no
        value type is populated. The status prefix reflects ``self.passed``.
        """
        status = "PASSED" if self.passed else "FAILED"
        if self.numeric_value is not None:
            value = f"{self.numeric_value}"
            if self.unit:
                value += f" {self.unit}"
        elif self.string_value is not None:
            value = repr(self.string_value)
        elif self.boolean_value is not None:
            value = str(self.boolean_value).lower()
        else:
            value = "?"
        bounds = ""
        nb = self.numeric_bounds
        if nb is not None:
            parts: list[str] = []
            if nb.min is not None:
                parts.append(f"min {nb.min}")
            if nb.max is not None:
                parts.append(f"max {nb.max}")
            if parts:
                bounds = f" ({', '.join(parts)})"
        elif self.string_expected_value:
            bounds = f" (expected {self.string_expected_value!r})"
        return f"[{status}] {self.name} = {value}{bounds}"

    @classmethod
    def _from_proto(
        cls, proto: TestMeasurementProto, sift_client: SiftClient | None = None
    ) -> TestMeasurement:
        numeric_value = None
        string_value = None
        boolean_value = None

        if proto.HasField("numeric_value"):
            numeric_value = proto.numeric_value
        elif proto.HasField("string_value"):
            string_value = proto.string_value
        elif proto.HasField("boolean_value"):
            boolean_value = proto.boolean_value

        return cls(
            proto=proto,
            id_=proto.measurement_id,
            measurement_type=TestMeasurementType(proto.measurement_type),
            name=proto.name,
            test_step_id=proto.test_step_id,
            test_report_id=proto.test_report_id,
            numeric_value=numeric_value,
            string_value=string_value,
            boolean_value=boolean_value,
            unit=proto.unit.abbreviated_name if proto.HasField("unit") else None,
            numeric_bounds=NumericBounds._from_proto(proto.numeric_bounds, sift_client)
            if proto.HasField("numeric_bounds")
            else None,
            string_expected_value=proto.string_bounds.expected_value
            if proto.HasField("string_bounds")
            else None,
            passed=proto.passed,
            timestamp=proto.timestamp.ToDatetime(tzinfo=timezone.utc),
            description=proto.description if proto.description else None,
            metadata=metadata_proto_to_dict(proto.metadata) if proto.metadata else None,  # type: ignore[arg-type]
            channel_names=list(proto.channel_names) if proto.channel_names else None,
            _client=sift_client,
        )

    def _to_proto(self) -> TestMeasurementProto:
        """Convert to protobuf message."""
        proto = TestMeasurementProto(
            measurement_id=self.id_ or "",
            measurement_type=self.measurement_type.value,  # type: ignore
            name=self.name,
            test_step_id=self.test_step_id,
            passed=self.passed,
        )

        proto.timestamp.FromDatetime(self.timestamp)

        if self.numeric_value is not None:
            proto.numeric_value = self.numeric_value
        elif self.string_value is not None:
            proto.string_value = self.string_value
        elif self.boolean_value is not None:
            proto.boolean_value = self.boolean_value

        if self.numeric_bounds:
            proto.numeric_bounds.CopyFrom(self.numeric_bounds._to_proto())

        if self.string_expected_value:
            proto.string_bounds.CopyFrom(
                StringBoundsProto(expected_value=self.string_expected_value)
            )

        if self.description:
            proto.description = self.description

        if self.metadata:
            proto.metadata.extend(metadata_dict_to_proto(self.metadata))

        if self.channel_names:
            proto.channel_names.extend(self.channel_names)

        return proto

    def update(
        self,
        update: TestMeasurementUpdate | dict,
        update_step: bool = False,
        log_file: str | Path | None = None,
    ) -> TestMeasurement:
        """Update the TestMeasurement.

        Args:
            update: The update to apply to the TestMeasurement.
            update_step: Whether to update the TestStep's status to failed if the TestMeasurement is being updated to failed.
            log_file: If set, log the request to this file instead of making an API call.

        Returns:
            The updated TestMeasurement.
        """
        updated_test_measurement = self.client.test_results.update_measurement(
            test_measurement=self, update=update, update_step=update_step, log_file=log_file
        )
        self._update(updated_test_measurement)
        return self


class TestReportBase(ModelCreateUpdateBase):
    """Base model for TestReportUpdate and TestReportCreate. Contains shared fields for all test reports. Update and create models differ mostly in what fields are required vs optional."""

    status: TestStatus | None = None
    metadata: dict[str, str | float | bool] | None = None
    serial_number: str | None = None
    part_number: str | None = None
    system_operator: str | None = None
    run_id: str | None = None

    _to_proto_helpers: ClassVar[dict[str, MappingHelper]] = {
        "metadata": MappingHelper(
            proto_attr_path="metadata", update_field="metadata", converter=metadata_dict_to_proto
        ),
    }


class TestReportUpdate(TestReportBase, ModelUpdate[TestReportProto]):
    """Update model for TestReport."""

    name: str | None = None
    test_system_name: str | None = None
    test_case: str | None = None
    start_time: datetime | None = None
    end_time: datetime | None = None

    is_archived: bool | None = None

    def _get_proto_class(self) -> type[TestReportProto]:
        return TestReportProto

    def _add_resource_id_to_proto(self, proto_msg: TestReportProto):
        if self._resource_id is None:
            raise ValueError("Resource ID must be set before adding to proto")
        proto_msg.test_report_id = self._resource_id


class TestReportCreate(TestReportBase, ModelCreate[CreateTestReportRequestProto]):
    """Create model for TestReport."""

    name: str
    test_system_name: str
    test_case: str
    start_time: datetime
    end_time: datetime

    def _get_proto_class(self) -> type[CreateTestReportRequestProto]:
        return CreateTestReportRequestProto

    def to_proto(self) -> CreateTestReportRequestProto:
        """Convert to protobuf message with custom logic."""
        proto = CreateTestReportRequestProto(
            status=self.status.value,  # type: ignore
            name=self.name or "",
            test_system_name=self.test_system_name or "",
            test_case=self.test_case or "",
            serial_number=self.serial_number or "",
            part_number=self.part_number or "",
            system_operator=self.system_operator or "",
            run_id=self.run_id if self.run_id else "",
            metadata=metadata_dict_to_proto(self.metadata) if self.metadata else {},
        )

        proto.start_time.FromDatetime(self.start_time)
        proto.end_time.FromDatetime(self.end_time)

        return proto


class ErrorInfo(BaseType[ErrorInfoProto, "ErrorInfo"]):
    """ErrorInfo model representing error information in a test step."""

    error_code: int
    error_message: str

    @classmethod
    def _from_proto(cls, proto: ErrorInfoProto, sift_client: SiftClient | None = None) -> ErrorInfo:
        return cls(
            proto=proto,
            id_=None,
            error_code=proto.error_code,
            error_message=proto.error_message,
            _client=sift_client,
        )

    def _to_proto(self) -> ErrorInfoProto:
        """Convert to protobuf message."""
        return ErrorInfoProto(
            error_code=self.error_code,
            error_message=self.error_message,
        )


class TestReport(BaseType[TestReportProto, "TestReport"], FileAttachmentsMixin, SimulatedMixin):
    """TestReport model representing a test report."""

    status: TestStatus
    name: str
    test_system_name: str
    test_case: str
    start_time: datetime
    end_time: datetime
    # NOTE: update() replaces this map wholesale. See TODO(metadata-mixin) in
    # sift_types/_mixins/metadata.py before adding keys at runtime.
    metadata: dict[str, str | float | bool]
    serial_number: str | None = None
    part_number: str | None = None
    system_operator: str | None = None
    run_id: str | None = None
    archived_date: datetime | None = None
    is_archived: bool
    # Set by the resource layer when this instance was produced from a logging-mode call
    _log_file: str | Path | None = None
    # Set by the low-level wrapper when this instance came from the simulate path
    _simulated: bool = False

    @classmethod
    def _from_proto(
        cls, proto: TestReportProto, sift_client: SiftClient | None = None
    ) -> TestReport:
        return cls(
            proto=proto,
            id_=proto.test_report_id,
            status=TestStatus(proto.status),
            name=proto.name,
            test_system_name=proto.test_system_name,
            test_case=proto.test_case,
            start_time=proto.start_time.ToDatetime(tzinfo=timezone.utc),
            end_time=proto.end_time.ToDatetime(tzinfo=timezone.utc),
            metadata=metadata_proto_to_dict(proto.metadata),  # type: ignore
            serial_number=proto.serial_number if proto.serial_number else None,
            part_number=proto.part_number if proto.part_number else None,
            system_operator=proto.system_operator if proto.system_operator else None,
            run_id=proto.run_id if proto.run_id else None,
            archived_date=proto.archived_date.ToDatetime(tzinfo=timezone.utc)
            if proto.HasField("archived_date")
            else None,
            is_archived=proto.is_archived,
            _client=sift_client,
        )

    def _to_proto(self) -> TestReportProto:
        """Convert to protobuf message."""
        proto = TestReportProto(
            test_report_id=self.id_ or "",
            status=self.status.value,  # type: ignore
            name=self.name,
            test_system_name=self.test_system_name,
            test_case=self.test_case,
            metadata=metadata_dict_to_proto(self.metadata),
            is_archived=self.is_archived,
        )

        proto.start_time.FromDatetime(self.start_time)
        proto.end_time.FromDatetime(self.end_time)

        if self.serial_number:
            proto.serial_number = self.serial_number

        if self.part_number:
            proto.part_number = self.part_number

        if self.system_operator:
            proto.system_operator = self.system_operator

        if self.run_id:
            proto.run_id = self.run_id

        if self.archived_date:
            proto.archived_date.FromDatetime(self.archived_date)

        return proto

    def update(
        self,
        update: TestReportUpdate | dict,
        log_file: str | Path | None = None,
    ) -> TestReport:
        """Update the TestReport.

        If `log_file` is omitted, the resource layer falls back to the value
        cached on `self` from the create call (offline/logging mode).
        """
        updated_test_report = self.client.test_results.update(
            test_report=self, update=update, log_file=log_file
        )
        self._update(updated_test_report)
        return self

    def archive(self) -> TestReport:
        """Archive the TestReport."""
        updated_test_report = self.client.test_results.archive(test_report=self)
        self._update(updated_test_report)
        return self

    def unarchive(self) -> TestReport:
        """Unarchive the TestReport."""
        updated_test_report = self.client.test_results.unarchive(test_report=self)
        self._update(updated_test_report)
        return self

    @property
    def steps(self) -> list[TestStep]:  # type: ignore
        """Get the TestSteps for the TestReport."""
        return self.client.test_results.list_steps(test_reports=[self])  # type: ignore
