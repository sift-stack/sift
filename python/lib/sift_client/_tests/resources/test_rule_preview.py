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
    rule = Rule.model_construct(id_="rule-1", rule_version=None)
    result = sift_client.rules.preview(run=run, rules=[rule, "rule-2"], organization_id="org")

    assert isinstance(result, RulePreviewResult)
    preview_rpc.assert_awaited_once()
    request = preview_rpc.call_args.args[0]
    assert request.run.id == "run-1"
    assert request.organization_id == "org"
    assert list(request.rules.rules.ids.ids) == ["rule-1", "rule-2"]


def _loaded_rule(rule_id, version_id):
    version = RuleVersion.model_construct(rule_version_id=version_id, rule_id=rule_id)
    return Rule.model_construct(id_=rule_id, rule_version=version, current_version_id="v2")


def test_rule_preview_uses_loaded_version_and_window(sift_client, preview_rpc):
    rule = _loaded_rule("rule-1", "v1")
    rule._apply_client_to_instance(sift_client)
    preview_rpc.return_value = EvaluateRulesPreviewResponse(created_annotation_count=3)

    result = rule.preview(
        run=Run.model_construct(id_="run-1"), start_time=0, end_time=60, organization_id="org"
    )

    preview_rpc.assert_awaited_once()
    request = preview_rpc.call_args.args[0]
    assert list(request.rule_versions.rule_version_ids) == ["v1"]
    assert request.run_time_range.run.id == "run-1"
    assert request.run_time_range.HasField("start_time")
    assert request.run_time_range.start_time.seconds == 0
    assert request.run_time_range.end_time.seconds == 60
    assert request.organization_id == "org"
    assert result.annotation_count == 3


@pytest.mark.asyncio
async def test_preview_loaded_rule_uses_its_version(sift_client, preview_rpc):
    await sift_client.async_.rules.preview(run="run-1", rules=_loaded_rule("rule-1", "v1"))

    preview_rpc.assert_awaited_once()
    assert list(preview_rpc.call_args.args[0].rule_versions.rule_version_ids) == ["v1"]


def test_preview_separates_versions_of_the_same_rule(sift_client, preview_rpc):
    sift_client.rules.preview(
        run="run-1",
        rules=[
            _loaded_rule("rule-1", "v1"),
            _loaded_rule("rule-2", "v3"),
            _loaded_rule("rule-1", "v2"),
        ],
    )

    requests = [call.args[0] for call in preview_rpc.await_args_list]
    assert [list(req.rule_versions.rule_version_ids) for req in requests] == [["v1", "v3"], ["v2"]]


def test_preview_single_rule_id(sift_client, preview_rpc):
    sift_client.rules.preview(run="run-1", rules="rule-1")
    assert list(preview_rpc.call_args.args[0].rules.rules.ids.ids) == ["rule-1"]


def test_preview_mixed_rule_ids_and_loaded_versions(sift_client, preview_rpc):
    rule = _loaded_rule("rule-1", "v1")
    preview_rpc.side_effect = [
        EvaluateRulesPreviewResponse(created_annotation_count=3),
        EvaluateRulesPreviewResponse(
            created_annotation_count=1, dry_run_annotations=[DryRunAnnotationProto(name="Hot")]
        ),
    ]
    result = sift_client.rules.preview(run="run-1", rules=["rule-2", rule])

    current, loaded = [call.args[0] for call in preview_rpc.await_args_list]
    assert list(current.rules.rules.ids.ids) == ["rule-2"]
    assert list(loaded.rule_versions.rule_version_ids) == ["v1"]
    assert result.annotation_count == 4
    assert [a.rule_name for a in result.annotations] == ["Hot"]


def test_preview_report_template(sift_client, preview_rpc):
    sift_client.rules.preview(run="run-1", report_template=ReportTemplate.model_construct(id_="t1"))
    assert preview_rpc.call_args.args[0].report_template.report_template.id == "t1"


@pytest.fixture
def draft():
    return RuleCreate(
        name="Hot",
        description="Check temperature",
        expression="$1 > 90",
        channel_references=[ChannelReference(channel_reference="$1", channel_identifier="temp")],
        asset_ids=["a1"],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
    )


def test_preview_drafts_groups_by_asset_selection(sift_client, preview_rpc, draft):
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
    assert result.annotation_count == 3
    assert [a.rule_name for a in result.annotations] == ["Hot", "Cold", "Other"]


def test_preview_draft_with_only_asset_tags(sift_client, preview_rpc, draft):
    tagged = draft.model_copy(update={"asset_ids": None, "asset_tag_ids": ["tag-1"]})
    sift_client.rules.preview(run="run-1", rule_configs=[tagged])

    (config,) = preview_rpc.call_args.args[0].rule_configs.configs
    assert list(config.asset_configuration.tag_ids) == ["tag-1"]


@pytest.mark.parametrize("selection", [None, []])
def test_preview_validates_all_drafts_before_sending(sift_client, preview_rpc, draft, selection):
    unscoped = draft.model_copy(
        update={"name": "Unscoped", "asset_ids": selection, "asset_tag_ids": selection}
    )
    with pytest.raises(ValueError, match="Unscoped.*asset_ids or asset_tag_ids"):
        sift_client.rules.preview(run="run-1", rule_configs=[draft, unscoped])
    preview_rpc.assert_not_called()


@pytest.mark.parametrize(
    ("source", "message"),
    [
        ({}, "exactly one"),
        ({"rules": []}, "empty"),
        ({"rules": [""]}, "non-empty"),
        ({"rules": " "}, "non-empty"),
        ({"rules": [123]}, "non-empty"),
        ({"rule_configs": "draft"}, "sequence"),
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
