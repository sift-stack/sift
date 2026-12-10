"""Tests for the rules low-level wrapper's rule evaluation request."""

from datetime import datetime, timezone
from unittest.mock import AsyncMock, MagicMock

import pytest
from sift.rule_evaluation.v1.rule_evaluation_pb2 import EvaluateRulesResponse

from sift_client._internal.low_level_wrappers.rules import RulesLowLevelClient

START = datetime(2026, 1, 1, tzinfo=timezone.utc)
END = datetime(2026, 1, 2, tzinfo=timezone.utc)


def _client_with_stub(stub: MagicMock) -> RulesLowLevelClient:
    grpc = MagicMock()
    grpc.get_stub.return_value = stub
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
