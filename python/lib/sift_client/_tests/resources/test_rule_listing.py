from unittest.mock import AsyncMock, MagicMock

import pytest
from sift.rules.v1.rules_pb2 import ListRulesResponse, ListRuleVersionsResponse, Rule

from sift_client._internal.low_level_wrappers.base import DEFAULT_PAGE_SIZE
from sift_client.resources.rules import RulesAPIAsync


@pytest.fixture
def rules_api():
    client = MagicMock()
    return RulesAPIAsync(client), client.grpc_client.get_stub.return_value


@pytest.mark.asyncio
@pytest.mark.parametrize(("page_size", "expected"), [(None, DEFAULT_PAGE_SIZE), (25, 25)])
async def test_rule_page_size_is_independent_of_limit(rules_api, page_size, expected):
    api, stub = rules_api
    stub.ListRules = AsyncMock(return_value=ListRulesResponse())
    stub.ListRuleVersions = AsyncMock(return_value=ListRuleVersionsResponse())

    await api.list_(limit=DEFAULT_PAGE_SIZE + 1, page_size=page_size)
    await api.list_rule_versions("rule-1", limit=DEFAULT_PAGE_SIZE + 1, page_size=page_size)

    assert stub.ListRules.await_args.args[0].page_size == expected
    assert stub.ListRuleVersions.await_args.args[0].page_size == expected


@pytest.mark.asyncio
async def test_list_applies_limit_across_pages_with_incomplete_rules(rules_api):
    api, stub = rules_api
    no_actions = Rule(rule_id="2")
    no_actions.conditions.add()
    stub.ListRules = AsyncMock(
        side_effect=[
            ListRulesResponse(rules=[Rule(rule_id="1"), no_actions], next_page_token="next"),
            ListRulesResponse(rules=[Rule(rule_id="3"), Rule(rule_id="4")], next_page_token="more"),
        ]
    )

    rules = await api.list_(limit=3, page_size=2)

    assert [rule.id_ for rule in rules] == ["1", "2", "3"]
    assert stub.ListRules.await_args.args[0].page_token == "next"
