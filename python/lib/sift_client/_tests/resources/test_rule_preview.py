"""Exercise both public rule preview APIs with only the transport mocked."""

from unittest.mock import AsyncMock, MagicMock

import pytest
from sift.rule_evaluation.v1.rule_evaluation_pb2 import EvaluateRulesPreviewResponse
from sift.rules.v1.rules_pb2 import DryRunAnnotation as DryRunAnnotationProto

from sift_client.sift_types import (
    ChannelReference,
    ReportTemplate,
    Rule,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RulePreviewResult,
    RuleVersion,
    Run,
)


@pytest.fixture
def preview_rpc(sift_client, monkeypatch):
    stub = MagicMock(spec_set=["EvaluateRulesPreview"])
    stub.EvaluateRulesPreview = AsyncMock(return_value=EvaluateRulesPreviewResponse())
    monkeypatch.setattr(sift_client.grpc_client, "get_stub", MagicMock(return_value=stub))
    return stub.EvaluateRulesPreview


def test_preview_saved_rules(sift_client, preview_rpc):
    run = Run.model_construct(id_="run-1")
    rule = Rule.model_construct(id_="rule-1")
    result = sift_client.rules.preview(run=run, rules=[rule, "rule-2"], organization_id="org")

    assert isinstance(result, RulePreviewResult)
    preview_rpc.assert_awaited_once()
    request = preview_rpc.call_args.args[0]
    assert request.run.id == "run-1"
    assert request.organization_id == "org"
    assert list(request.rules.rules.ids.ids) == ["rule-1", "rule-2"]


@pytest.mark.asyncio
async def test_preview_saved_sources(sift_client, preview_rpc):
    preview = sift_client.async_.rules.preview
    version = RuleVersion.model_construct(rule_version_id="v1", rule_id="rule-1")
    await preview(run="run-1", rule_versions=[version, "v2"])
    assert list(preview_rpc.call_args.args[0].rule_versions.rule_version_ids) == ["v1", "v2"]

    await preview(run="run-1", rule_client_keys=["key"])
    assert list(preview_rpc.call_args.args[0].rules.rules.client_keys.client_keys) == ["key"]

    await preview(run="run-1", report_template=ReportTemplate.model_construct(id_="t1"))
    assert preview_rpc.call_args.args[0].report_template.report_template.id == "t1"


def test_preview_drafts_groups_by_asset_selection(sift_client, preview_rpc):
    draft = RuleCreate(
        name="Hot",
        description="Check temperature",
        expression="$1 > 90",
        channel_references=[ChannelReference(channel_reference="$1", channel_identifier="temp")],
        asset_ids=["a1"],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
    )
    cold = dict(draft.model_dump(), name="Cold", expression="$1 < 5")
    other = dict(draft.model_dump(), name="Other", asset_ids=["a2"])
    preview_rpc.side_effect = [
        EvaluateRulesPreviewResponse(
            created_annotation_count=2,
            dry_run_annotations=[
                DryRunAnnotationProto(name="Hot"),
                DryRunAnnotationProto(name="Cold"),
            ],
        ),
        EvaluateRulesPreviewResponse(
            created_annotation_count=1, dry_run_annotations=[DryRunAnnotationProto(name="Other")]
        ),
    ]
    result = sift_client.rules.preview(
        run="run-1",
        rule_configs=[draft, cold, other],
        end_time="2026-01-01T00:00:00+00:00",
    )

    requests = [call.args[0] for call in preview_rpc.await_args_list]
    assert [[c.name for c in req.rule_configs.configs] for req in requests] == [
        ["Hot", "Cold"],
        ["Other"],
    ]
    for request in requests:
        assert request.run_time_range.run.id == "run-1"
        assert request.run_time_range.HasField("end_time")
    assert result.created_annotation_count == 3
    assert [a.name for a in result.dry_run_annotations] == ["Hot", "Cold", "Other"]


@pytest.mark.parametrize(
    ("source", "message"),
    [
        ({}, "exactly one"),
        ({"rules": []}, "empty"),
        ({"rules": [""]}, "non-empty"),
        ({"rules": "rule-1"}, "sequence"),
        ({"rule_client_keys": []}, "empty"),
        ({"rule_versions": []}, "empty"),
        ({"report_template": ""}, "empty"),
        ({"report_template": " "}, "non-empty"),
        ({"rule_configs": []}, "empty"),
        ({"rule_configs": [{}]}, "expression"),
        ({"rules": ["rule-1"], "rule_configs": []}, "exactly one"),
        ({"rules": ["rule-1"], "report_template": "t1"}, "exactly one"),
    ],
)
def test_preview_rejects_invalid_sources(sift_client, preview_rpc, source, message):
    with pytest.raises(ValueError, match=message):
        sift_client.rules.preview(run="run-1", **source)
    preview_rpc.assert_not_called()


def test_preview_requires_run(sift_client, preview_rpc):
    with pytest.raises(ValueError, match="run"):
        sift_client.rules.preview(run="", rules=["rule-1"])
    preview_rpc.assert_not_called()
