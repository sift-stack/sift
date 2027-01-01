from unittest.mock import AsyncMock, MagicMock

import pytest
from sift.rules.v1.rules_pb2 import BatchUpdateRulesResponse

from sift_client.resources.rules import RulesAPIAsync
from sift_client.sift_types import Rule, RuleCreate, RuleUpdate


@pytest.mark.asyncio
async def test_create_with_existing_client_key():
    api = RulesAPIAsync(MagicMock())
    api._low_level_client.batch_update_rules = AsyncMock(
        return_value=BatchUpdateRulesResponse(success=True, rules_updated_count=1)
    )
    saved = Rule.model_construct(id_="rule-1", client_key="hot")
    api._low_level_client.batch_get_rules = AsyncMock(return_value=[saved])

    result = await api.create(RuleCreate.model_construct(client_key="hot"))

    assert result is saved
    assert result.client is api.client
    api._low_level_client.batch_get_rules.assert_awaited_once_with(rule_ids=[], client_keys=["hot"])


@pytest.mark.asyncio
async def test_mixed_batch_returns_rules_in_input_order():
    api = RulesAPIAsync(MagicMock())
    update = RuleUpdate(description="Updated")
    update.resource_id = "update"
    existing = Rule.model_construct(id_="old", client_key="hot")
    new = Rule.model_construct(id_="new", client_key="cold")
    external = Rule.model_construct(id_="external", client_key=None)
    updated = Rule.model_construct(id_="update", client_key="other")
    api._low_level_client.batch_update_rules = AsyncMock(
        return_value=BatchUpdateRulesResponse(
            success=True,
            rules_created_count=2,
            rules_updated_count=2,
            created_rule_identifiers=[
                BatchUpdateRulesResponse.RuleIdentifiers(rule_id="new", client_key="cold"),
                BatchUpdateRulesResponse.RuleIdentifiers(rule_id="external"),
            ],
        )
    )
    api._low_level_client.batch_get_rules = AsyncMock(
        return_value=[updated, external, new, existing]
    )

    result = await api.batch_update_or_create_rules(
        [
            RuleCreate.model_construct(client_key="hot"),
            update,
            RuleCreate.model_construct(client_key="cold"),
            RuleCreate.model_construct(is_external=True),
        ]
    )

    assert result == [existing, updated, new, external]
    api._low_level_client.batch_get_rules.assert_awaited_once_with(
        rule_ids=["update", "external"], client_keys=["hot", "cold"]
    )
