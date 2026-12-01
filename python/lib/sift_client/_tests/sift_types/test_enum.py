"""Tests for SiftEnum: values from a newer server decode instead of raising."""

from __future__ import annotations

import asyncio
import threading
import warnings
from dataclasses import dataclass
from typing import Any, Callable, Iterator

import pytest
from pydantic import BaseModel, ValidationError
from sift.annotation_logs.v1 import annotation_logs_pb2
from sift.annotations.v1 import annotations_pb2
from sift.artifacts.v1 import artifacts_pb2
from sift.channels.v3 import channels_pb2
from sift.common.type.v1 import user_defined_functions_pb2
from sift.common.type.v1.channel_config_pb2 import ChannelConfig as ChannelConfigProto
from sift.data_imports.v2 import data_imports_pb2
from sift.jobs.v1 import jobs_pb2
from sift.principal_attributes.v1 import principal_attributes_pb2 as pa_pb
from sift.remote_files.v1 import remote_files_pb2
from sift.reports.v1 import reports_pb2
from sift.resource_attribute.v1 import resource_attribute_pb2 as ra_pb
from sift.rules.v1 import rules_pb2
from sift.test_reports.v1 import test_reports_pb2
from sift.webhooks.v1 import webhooks_pb2

from sift_client._tests.util.sift_client_classes import iter_sift_client_classes
from sift_client.errors import SiftUnknownEnumValueWarning
from sift_client.sift_types import SiftEnum
from sift_client.sift_types._base import _distribution_name, _unknown_members
from sift_client.sift_types.annotation import (
    Annotation,
    AnnotationLog,
    AnnotationLogKind,
    AnnotationLogState,
    AnnotationState,
    AnnotationType,
)
from sift_client.sift_types.artifact import (
    Artifact,
    ArtifactCreatedVia,
    ArtifactEntityType,
    ArtifactLink,
    ArtifactLinkRelation,
    ArtifactType,
    _artifact_link_to_proto,
)
from sift_client.sift_types.channel import Channel, ChannelDataType
from sift_client.sift_types.data_import import (
    DataImport,
    DataImportStatus,
    McapComplexTypesImportMode,
    McapImportConfig,
    ParquetComplexTypesImportMode,
    ParquetFlatDatasetImportConfig,
    ParquetTimeColumn,
    TdmsComplexComponent,
    TdmsFallbackMethod,
    TdmsImportConfig,
    TimeFormat,
)
from sift_client.sift_types.file_attachment import FileAttachment, RemoteFileEntityType
from sift_client.sift_types.job import Job, JobStatus, JobType
from sift_client.sift_types.principal_attribute import (
    PrincipalAttributeAssignment,
    PrincipalAttributeKey,
    PrincipalAttributeValueType,
    PrincipalType,
)
from sift_client.sift_types.report import ReportRuleStatus, ReportRuleSummary
from sift_client.sift_types.resource_attribute import (
    ResourceAttributeEntity,
    ResourceAttributeEntityType,
    ResourceAttributeKey,
    ResourceAttributeValueType,
)
from sift_client.sift_types.rule import RuleAction, RuleActionType, RuleAnnotationType
from sift_client.sift_types.test_report import (
    TestMeasurement,
    TestMeasurementType,
    TestReport,
    TestStatus,
    TestStep,
    TestStepType,
)
from sift_client.sift_types.user_defined_function import FunctionDataType, FunctionInput
from sift_client.sift_types.webhook import Webhook, WebhookEventType


def _next_int(enum_cls: type[SiftEnum]) -> int:
    return max(member.value for member in enum_cls) + 1


def _next_proto(proto_enum: Any) -> int:
    return max(proto_enum.values()) + 1


@dataclass
class Case:
    """How one SiftEnum decodes from, and encodes back to, its proto field.

    Attributes:
        enum_cls: The SiftEnum subclass.
        proto_value: An unknown proto number for the field.
        decode: Builds a proto that holds `proto_value` and returns the decoded member.
        encode: Encodes the decoded member back to its proto number.
    """

    enum_cls: type[SiftEnum]
    proto_value: int
    decode: Callable[[Any], Any]
    encode: Callable[[Any], int]

    @property
    def id(self) -> str:
        return self.enum_cls.__name__

    @property
    def expected_value(self) -> int | str:
        """The `.value` of the unknown member: a string enum holds the number as a string."""
        return str(self.proto_value) if issubclass(self.enum_cls, str) else self.proto_value


def _int_case(
    enum_cls: type[SiftEnum],
    decode: Callable[[Any], Any],
    encode: Callable[[Any], int] = lambda member: member.value,
) -> Case:
    return Case(enum_cls, _next_int(enum_cls), decode, encode)


def _annotation(**fields: Any) -> Annotation:
    return Annotation._from_proto(annotations_pb2.Annotation(annotation_id="a1", **fields))


def _annotation_log(**fields: Any) -> AnnotationLog:
    return AnnotationLog._from_proto(
        annotation_logs_pb2.AnnotationLogSearchResult(annotation_log_id="l1", **fields)
    )


def _artifact(**fields: Any) -> Artifact:
    return Artifact._from_proto(
        artifacts_pb2.ArtifactDetails(
            artifact=artifacts_pb2.Artifact(artifact_id="a1", **fields),
            artifact_version=artifacts_pb2.ArtifactVersion(artifact_version_id="v1"),
        )
    )


def _artifact_link(relation: Any, entity_type: Any) -> ArtifactLink:
    return ArtifactLink(relation=relation, entity_type=entity_type, entity_id="e1")  # type: ignore[arg-type]


def _job(job_type: Any, job_status: Any) -> Job:
    return Job._from_proto(jobs_pb2.Job(job_id="j1", job_type=job_type, job_status=job_status))


def _rule_action(action_type: Any, annotation_type: Any = 0) -> RuleAction:
    proto = rules_pb2.RuleAction(rule_action_id="r1", action_type=action_type)
    proto.configuration.annotation.annotation_type = annotation_type
    return RuleAction._from_proto(proto)


def _test_step(**fields: Any) -> TestStep:
    return TestStep._from_proto(
        test_reports_pb2.TestStep(test_step_id="s1", test_report_id="t1", **fields)
    )


def _test_report(status: Any) -> TestReport:
    return TestReport._from_proto(test_reports_pb2.TestReport(test_report_id="t1", status=status))


def _test_measurement(measurement_type: Any) -> TestMeasurement:
    return TestMeasurement._from_proto(
        test_reports_pb2.TestMeasurement(
            measurement_id="m1",
            test_step_id="s1",
            measurement_type=measurement_type,
        )
    )


def _resource_attribute_entity(entity_type: Any) -> ResourceAttributeEntity:
    return ResourceAttributeEntity._from_proto(
        ra_pb.ResourceAttributeEntityIdentifier(entity_id="e1", entity_type=entity_type)
    )


CASES = [
    _int_case(AnnotationType, lambda v: _annotation(annotation_type=v).annotation_type),
    _int_case(AnnotationState, lambda v: _annotation(state=v).state),
    _int_case(AnnotationLogKind, lambda v: _annotation_log(kind=v).kind),
    _int_case(
        AnnotationLogState,
        lambda v: _annotation_log(
            state_update=annotation_logs_pb2.AnnotationLogStateUpdateProperties(state=v)
        ).state,
    ),
    _int_case(ArtifactType, lambda v: _artifact(storage_class=v).artifact_type),
    _int_case(ArtifactCreatedVia, lambda v: _artifact(created_via=v).created_via),
    # Artifact links are write-only, so they decode only through the Pydantic field.
    _int_case(
        ArtifactLinkRelation,
        lambda v: _artifact_link(v, ArtifactEntityType.RUN.value),
        lambda link: _artifact_link_to_proto(**link.model_dump()).relation,
    ),
    _int_case(
        ArtifactEntityType,
        lambda v: _artifact_link(ArtifactLinkRelation.SOURCE.value, v),
        lambda link: _artifact_link_to_proto(**link.model_dump()).entity_type,
    ),
    _int_case(
        ChannelDataType,
        lambda v: Channel._from_proto(
            channels_pb2.Channel(channel_id="c1", name="ch", data_type=v)
        ).data_type,
    ),
    _int_case(
        FunctionDataType,
        lambda v: FunctionInput._from_proto(
            user_defined_functions_pb2.FunctionInput(identifier="$1", data_type=v)
        ).data_type,
    ),
    _int_case(
        PrincipalAttributeValueType,
        lambda v: PrincipalAttributeKey._from_proto(
            pa_pb.PrincipalAttributeKey(principal_attribute_key_id="k1", type=v)
        ).value_type,
    ),
    _int_case(
        PrincipalType,
        lambda v: PrincipalAttributeAssignment._from_proto(
            pa_pb.PrincipalAttributeValue(principal_attribute_value_id="p1", principal_type=v)
        ).principal_type,
    ),
    _int_case(
        ReportRuleStatus,
        lambda v: ReportRuleSummary._from_proto(
            reports_pb2.ReportRuleSummary(rule_id="r1", status=v)
        ),
        lambda summary: summary.to_proto().status,
    ),
    _int_case(
        ResourceAttributeEntityType,
        _resource_attribute_entity,
        lambda entity: entity._to_proto().entity_type,
    ),
    _int_case(
        ResourceAttributeValueType,
        lambda v: ResourceAttributeKey._from_proto(
            ra_pb.ResourceAttributeKey(resource_attribute_key_id="k1", type=v)
        ).value_type,
    ),
    _int_case(
        RemoteFileEntityType,
        lambda v: FileAttachment._from_proto(
            remote_files_pb2.RemoteFile(remote_file_id="f1", entity_type=v)
        ).entity_type,
    ),
    _int_case(RuleActionType, lambda v: _rule_action(v).action_type),
    _int_case(
        RuleAnnotationType,
        lambda v: _rule_action(RuleActionType.ANNOTATION.value, v).annotation_type,
    ),
    _int_case(TestStatus, _test_report, lambda report: report._to_proto().status),
    _int_case(
        TestStepType,
        lambda v: _test_step(step_type=v),
        lambda step: step._to_proto().step_type,
    ),
    _int_case(
        TestMeasurementType,
        _test_measurement,
        lambda measurement: measurement._to_proto().measurement_type,
    ),
    _int_case(
        TimeFormat,
        lambda v: ParquetTimeColumn._from_proto(
            data_imports_pb2.ParquetTimeColumn(path="t", format=v)
        ),
        lambda column: column._to_proto().format,
    ),
    _int_case(
        ParquetComplexTypesImportMode,
        lambda v: ParquetFlatDatasetImportConfig._from_proto(
            data_imports_pb2.ParquetConfig(
                flat_dataset=data_imports_pb2.ParquetFlatDatasetConfig(),
                complex_types_import_mode=v,
            )
        ).complex_types_import_mode,
    ),
    _int_case(
        McapComplexTypesImportMode,
        lambda v: McapImportConfig._from_proto(
            data_imports_pb2.McapConfig(complex_types_import_mode=v)
        ).complex_types_import_mode,
    ),
    _int_case(
        TdmsFallbackMethod,
        lambda v: TdmsImportConfig._from_proto(
            data_imports_pb2.TDMSConfig(fallback_method=v)
        ).fallback_method,
    ),
    _int_case(
        TdmsComplexComponent,
        lambda v: TdmsImportConfig._from_proto(
            data_imports_pb2.TDMSConfig(
                data=[
                    data_imports_pb2.TdmsDataConfig(
                        complex_component=v,
                        channel_config=ChannelConfigProto(data_type=ChannelDataType.DOUBLE.value),
                    )
                ]
            )
        )
        .data[0]
        .complex_component,
    ),
    _int_case(
        WebhookEventType,
        lambda v: Webhook._from_proto(
            webhooks_pb2.Webhook(webhook_id="w1", event_type=v)
        ).event_type,
    ),
    # String enums hold the proto number of an unknown value as a string.
    Case(
        JobType,
        _next_proto(jobs_pb2.JobType),
        lambda v: _job(v, jobs_pb2.JOB_STATUS_RUNNING).job_type,
        lambda member: member.to_proto(),
    ),
    Case(
        JobStatus,
        _next_proto(jobs_pb2.JobStatus),
        lambda v: _job(jobs_pb2.JOB_TYPE_DATA_IMPORT, v).job_status,
        lambda member: int(member.value),
    ),
    Case(
        DataImportStatus,
        _next_proto(data_imports_pb2.DataImportStatus),
        lambda v: DataImport._from_proto(
            data_imports_pb2.DataImport(data_import_id="d1", status=v)
        ).status,
        lambda member: int(member.value),
    ),
]


def _member(enum_cls: type[SiftEnum], decoded: Any) -> SiftEnum:
    """Find the enum member on a decoded object, or return the member itself."""
    if isinstance(decoded, enum_cls):
        return decoded
    for value in vars(decoded).values():
        if isinstance(value, enum_cls):
            return value
    raise AssertionError(f"no {enum_cls.__name__} on {decoded!r}")


@pytest.fixture
def enum_warnings() -> Iterator[list[warnings.WarningMessage]]:
    """Record every warning issued during the test."""
    # Forget unknown members from earlier tests so each test sees its first warning.
    _unknown_members.clear()
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        yield caught


def _unknown_value_messages(caught: list[warnings.WarningMessage]) -> list[str]:
    return [str(w.message) for w in caught if w.category is SiftUnknownEnumValueWarning]


class TestUnknownServerValues:
    def test_every_sift_enum_has_a_case(self):
        assert {case.enum_cls for case in CASES} == set(_sift_enum_subclasses())

    @pytest.mark.parametrize("case", CASES, ids=lambda case: case.id)
    def test_decode_keeps_raw_value_and_round_trips(
        self, case: Case, enum_warnings: list[warnings.WarningMessage]
    ):
        decoded = case.decode(case.proto_value)
        member = _member(case.enum_cls, decoded)

        assert type(member) is case.enum_cls
        assert member.value == case.expected_value
        assert member.name == f"UNKNOWN_{case.expected_value}"
        assert member is case.enum_cls(case.expected_value)
        assert case.encode(decoded) == case.proto_value

        case.decode(case.proto_value)
        assert _unknown_value_messages(enum_warnings) == [
            f"{case.enum_cls.__name__} has no member for value {case.expected_value!r}. "
            "The Sift server may be newer than this client. "
            "Upgrade sift-stack-py to decode this value."
        ]


class _Color(SiftEnum):
    RED = 1


class _Shape(str, SiftEnum):
    SQUARE = "SQUARE"


def test_warning_points_at_the_caller(enum_warnings: list[warnings.WarningMessage]):
    # This test file is inside the SDK package, so run the lookup as code from outside it.
    user_code = compile("TestStatus(value)", "<user code>", "exec")
    exec(user_code, {"TestStatus": TestStatus, "value": _next_int(TestStatus)})
    [warning] = [w for w in enum_warnings if w.category is SiftUnknownEnumValueWarning]
    assert warning.filename == "<user code>"


def test_warning_on_event_loop_thread_skips_asyncio_frames(
    enum_warnings: list[warnings.WarningMessage],
):
    # The sync client decodes on an event loop thread, where no caller frame exists.
    async def decode() -> None:
        TestStatus(_next_int(TestStatus))

    thread = threading.Thread(target=asyncio.run, args=(decode(),))
    thread.start()
    thread.join()
    [warning] = [w for w in enum_warnings if w.category is SiftUnknownEnumValueWarning]
    assert warning.filename == __file__


def test_warning_as_error_raises_on_every_lookup():
    _unknown_members.clear()
    value = _next_int(TestStatus)
    with warnings.catch_warnings():
        warnings.simplefilter("error", SiftUnknownEnumValueWarning)
        for _ in range(2):
            with pytest.raises(SiftUnknownEnumValueWarning):
                TestStatus(value)


def test_package_name_comes_from_the_installed_distribution():
    assert TestStatus._sift_package() == "sift-stack-py"


def test_package_name_falls_back_when_no_distribution_provides_the_module():
    assert _distribution_name("no_such_package.module") is None


class _PackageEnum(SiftEnum):
    @classmethod
    def _sift_package(cls) -> str:
        return "sift-stack-py-extended"


class _ExtendedColor(_PackageEnum):
    BLUE = 1


def test_subclass_names_its_package_in_the_warning(
    enum_warnings: list[warnings.WarningMessage],
):
    _ExtendedColor(5)
    assert _unknown_value_messages(enum_warnings) == [
        "_ExtendedColor has no member for value 5. The Sift server may be newer than "
        "this client. Upgrade sift-stack-py-extended to decode this value."
    ]


@pytest.mark.filterwarnings("ignore::sift_client.errors.SiftUnknownEnumValueWarning")
class TestToFilterStr:
    def test_uses_the_proto_value_name(self):
        assert AnnotationState.FAILED.to_filter_str() == "ANNOTATION_STATE_FLAGGED"

    def test_unknown_member_raises(self):
        with pytest.raises(ValueError, match="no name defined for value"):
            AnnotationState(_next_int(AnnotationState)).to_filter_str()

    def test_enum_without_a_proto_enum_raises(self):
        with pytest.raises(NotImplementedError, match="_Color has no proto enum"):
            _Color.RED.to_filter_str()


@pytest.mark.filterwarnings("ignore::sift_client.errors.SiftUnknownEnumValueWarning")
class TestSiftEnumBehavior:
    def test_known_value_returns_member(self):
        assert _Color(1) is _Color.RED

    def test_unknown_member_is_not_listed(self):
        _Color(40)
        assert list(_Color) == [_Color.RED]
        assert 40 not in [member.value for member in _Color]

    def test_str_mixin_unknown_proto_number_is_a_str(self):
        shape = _Shape("7")
        assert isinstance(shape, str)
        assert shape == "7"
        assert shape.value == "7"
        assert shape.name == "UNKNOWN_7"

    @pytest.mark.parametrize("value", ["CIRCLE", "square", "07", " 7", "7.0", ""])
    def test_str_mixin_rejects_strings_that_are_not_proto_numbers(self, value: str):
        before = len(_unknown_members)
        with pytest.raises(ValueError, match="is not a valid _Shape"):
            _Shape(value)
        assert len(_unknown_members) == before

    def test_str_mixin_pydantic_field_rejects_a_misspelled_name(self):
        class Model(BaseModel):
            status: JobStatus

        with pytest.raises(ValidationError):
            Model(status="finished")  # type: ignore[arg-type]
        assert Model(status="FINISHED").status is JobStatus.FINISHED  # type: ignore[arg-type]

    def test_str_mixin_decode_stays_tolerant(self):
        status = JobStatus.from_proto(99)
        assert status.name == "UNKNOWN_99"
        assert JobStatus("99") is status

    @pytest.mark.parametrize("value", [1.5, None, b"x", (1,)])
    def test_other_value_types_raise(self, value: object):
        with pytest.raises(ValueError, match="is not a valid _Color"):
            _Color(value)

    def test_value_of_other_type_raises_and_is_not_cached(self):
        before = len(_unknown_members)
        with pytest.raises(ValueError, match="is not a valid _Color"):
            _Color("RED")
        assert len(_unknown_members) == before

    def test_str_mixin_rejects_int(self):
        with pytest.raises(ValueError, match="is not a valid _Shape"):
            _Shape(3)  # type: ignore[arg-type]


def _sift_enum_subclasses() -> list[type[SiftEnum]]:
    return [
        cls
        for cls in iter_sift_client_classes()
        if issubclass(cls, SiftEnum) and cls is not SiftEnum
    ]
