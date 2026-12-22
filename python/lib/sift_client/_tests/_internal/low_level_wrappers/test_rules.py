"""Tests for the rules low-level wrapper's rule evaluation request."""

from datetime import datetime, timezone
from unittest.mock import AsyncMock, MagicMock

import pandas as pd
import pytest
from google.protobuf.timestamp_pb2 import Timestamp
from sift.common.type.v1.resource_identifier_pb2 import ResourceIdentifier
from sift.rule_evaluation.v1.rule_evaluation_pb2 import (
    EvaluateRulesPreviewRequest,
    EvaluateRulesPreviewResponse,
    EvaluateRulesResponse,
)
from sift.rule_evaluation.v1.rule_evaluation_pb2_grpc import RuleEvaluationServiceStub
from sift.rules.v1.rules_pb2 import DryRunAnnotation as DryRunAnnotationProto

from sift_client._internal.low_level_wrappers.rules import RulesLowLevelClient
from sift_client.sift_types import (
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RulePreviewAnnotation,
    RulePreviewResult,
)
from sift_client.sift_types.channel import ChannelReference

START = datetime(2026, 1, 1, tzinfo=timezone.utc)
END = datetime(2026, 1, 2, tzinfo=timezone.utc)


def _client_with_stub(stub: MagicMock) -> RulesLowLevelClient:
    grpc = MagicMock()
    grpc.get_stub.side_effect = {RuleEvaluationServiceStub: stub}.__getitem__
    return RulesLowLevelClient(grpc)


def _evaluate_stub() -> MagicMock:
    stub = MagicMock()
    stub.EvaluateRules = AsyncMock(return_value=EvaluateRulesResponse(created_annotation_count=0))
    return stub


class TestEvaluateRulesTimeRange:
    @pytest.mark.asyncio
    async def test_run_with_time_range_sends_run_time_range(self):
        stub = _evaluate_stub()
        client = _client_with_stub(stub)

        await client.evaluate_rules(
            run_id="run-1", start_time=START, end_time=END, all_applicable_rules=True
        )

        request = stub.EvaluateRules.call_args[0][0]
        assert request.WhichOneof("time") == "run_time_range"
        assert request.run_time_range.run.id == "run-1"
        assert request.run_time_range.start_time.ToDatetime(tzinfo=timezone.utc) == START
        assert request.run_time_range.end_time.ToDatetime(tzinfo=timezone.utc) == END

    @pytest.mark.asyncio
    async def test_assets_with_time_range_sends_assets_time_range(self):
        stub = _evaluate_stub()
        client = _client_with_stub(stub)

        await client.evaluate_rules(
            asset_ids=["asset-1", "asset-2"],
            start_time=START,
            end_time=END,
            all_applicable_rules=True,
        )

        request = stub.EvaluateRules.call_args[0][0]
        assert request.WhichOneof("time") == "assets"
        assert list(request.assets.assets.ids.ids) == ["asset-1", "asset-2"]
        assert request.assets.start_time.ToDatetime(tzinfo=timezone.utc) == START
        assert request.assets.end_time.ToDatetime(tzinfo=timezone.utc) == END

    @pytest.mark.asyncio
    async def test_run_without_time_range_sends_run(self):
        stub = _evaluate_stub()
        client = _client_with_stub(stub)

        await client.evaluate_rules(run_id="run-1", all_applicable_rules=True)

        request = stub.EvaluateRules.call_args[0][0]
        assert request.WhichOneof("time") == "run"
        assert request.run.id == "run-1"


@pytest.fixture
def preview_stub():
    # Any attempt to persist a rule, evaluate it, or fetch a job must fail.
    stub = MagicMock(spec_set=["EvaluateRulesPreview"])
    stub.EvaluateRulesPreview = AsyncMock(return_value=EvaluateRulesPreviewResponse())
    return stub


@pytest.mark.asyncio
class TestEvaluateRulesPreview:
    @pytest.mark.parametrize(
        ("selector", "mode"),
        [
            ({"rules": ["r1", "r2"]}, {"rules": {"rules": {"ids": {"ids": ["r1", "r2"]}}}}),
            ({"report_template_id": "t1"}, {"report_template": {"report_template": {"id": "t1"}}}),
        ],
    )
    async def test_saved_selectors(self, preview_stub, selector, mode):
        client = _client_with_stub(preview_stub)
        result = await client.evaluate_rules_preview(
            run_id="run-1", organization_id="org", **selector
        )

        preview_stub.EvaluateRulesPreview.assert_awaited_once_with(
            EvaluateRulesPreviewRequest(
                run=ResourceIdentifier(id="run-1"), organization_id="org", **mode
            )
        )
        assert result == RulePreviewResult(annotation_count=0, annotations=[])

    @pytest.mark.parametrize(
        ("start", "end"),
        [
            (START, END),
            (pd.Timestamp("2026-01-01T00:00:00.000000123Z"), None),
            (None, END),
            (0, None),
        ],
    )
    async def test_run_time_range(self, preview_stub, start, end):
        client = _client_with_stub(preview_stub)
        await client.evaluate_rules_preview(
            run_id="run-1", rules=["r1"], start_time=start, end_time=end
        )

        request = preview_stub.EvaluateRulesPreview.call_args.args[0]
        assert request.WhichOneof("time") == "run_time_range"
        window = request.run_time_range
        assert window.run.id == "run-1"
        for field, bound in (("start_time", start), ("end_time", end)):
            assert window.HasField(field) == (bound is not None)
            if bound is not None:
                assert getattr(window, field).ToNanoseconds() == pd.Timestamp(bound).value

    async def test_inline_config_without_creating_rule(self, preview_stub):
        client = _client_with_stub(preview_stub)
        draft = RuleCreate(
            name="Overheat",
            description="High temperature",
            expression="$1 > 90",
            asset_ids=["asset-1"],
            channel_references=[
                ChannelReference(channel_reference="$1", channel_identifier="temp")
            ],
            action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
            is_external=True,
        )
        await client.evaluate_rules_preview(run_id="run-1", rule_configs=[draft])

        preview_stub.EvaluateRulesPreview.assert_awaited_once()
        request = preview_stub.EvaluateRulesPreview.call_args.args[0]
        assert request.WhichOneof("mode") == "rule_configs"
        (config,) = request.rule_configs.configs
        assert config.name == draft.name
        assert not config.HasField("rule_id")
        assert list(config.asset_configuration.asset_ids) == ["asset-1"]
        assert config.is_external
        (condition,) = config.conditions
        expression = condition.expression.calculated_channel
        assert expression.expression == draft.expression
        assert expression.channel_references["$1"].name == "temp"
        assert (
            condition.actions[0].configuration.annotation.annotation_type
            == RuleAnnotationType.DATA_REVIEW.value
        )

    async def test_count_when_server_omits_annotation_details(self, preview_stub):
        client = _client_with_stub(preview_stub)
        preview_stub.EvaluateRulesPreview.return_value = EvaluateRulesPreviewResponse(
            created_annotation_count=100_000
        )
        result = await client.evaluate_rules_preview(run_id="run-1", rules=["r1"])

        assert result.annotation_count == 100_000
        assert result.annotations == []

    async def test_annotation_details(self, preview_stub):
        client = _client_with_stub(preview_stub)
        start = Timestamp(seconds=1, nanos=123)
        end = Timestamp(seconds=2, nanos=456)
        response = EvaluateRulesPreviewResponse(
            created_annotation_count=2,
            dry_run_annotations=[
                DryRunAnnotationProto(
                    name="Overheat",
                    start_time=start,
                    end_time=end,
                    condition_id="c1",
                    condition_version_id="v1",
                ),
                DryRunAnnotationProto(name="Low pressure", start_time=start, end_time=end),
            ],
        )
        preview_stub.EvaluateRulesPreview.return_value = response
        result = await client.evaluate_rules_preview(run_id="run-1", rules=["r1", "r2"])

        assert result.annotation_count == 2
        first, second = result.annotations
        assert isinstance(first, RulePreviewAnnotation)
        assert first.rule_name == "Overheat"
        assert first._proto is response.dry_run_annotations[0]
        assert "_proto" not in first.model_dump()
        assert isinstance(first.start_time, pd.Timestamp)
        assert isinstance(first.end_time, pd.Timestamp)
        assert first.start_time == pd.Timestamp("1970-01-01T00:00:01.000000123Z")
        assert first.end_time == pd.Timestamp("1970-01-01T00:00:02.000000456Z")
        assert second.rule_name == "Low pressure"
