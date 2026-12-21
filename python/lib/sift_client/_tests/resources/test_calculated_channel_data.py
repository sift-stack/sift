"""Exercise calculated data reads through the public API with packed gRPC responses."""

from unittest.mock import AsyncMock

import pandas as pd
import pytest
from sift.calculated_channels.v2 import calculated_channels_pb2 as cc
from sift.channels.v3.channels_pb2 import Channel as ChannelProto
from sift.common.type.v1.channel_data_type_pb2 import CHANNEL_DATA_TYPE_DOUBLE
from sift.data.v2.data_pb2 import DoubleValues, GetDataResponse

from sift_client import SiftClient
from sift_client.sift_types import (
    CalculatedChannel,
    CalculatedChannelCreate,
    Channel,
    ChannelReference,
)

pytestmark = pytest.mark.asyncio


def _draft(name="double", expression="$1 * 2"):
    return CalculatedChannelCreate(
        name=name,
        asset_ids=["asset"],
        expression=expression,
        expression_channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="voltage")
        ],
    )


def _saved(name="double", expression="$1 * 2"):
    draft = _draft(name, expression).to_proto()
    return cc.CalculatedChannel(
        calculated_channel_id=f"{name}-id",
        version_id=f"{name}-v1",
        version=1,
        name=name,
        calculated_channel_configuration=draft.calculated_channel_configuration,
    )


def _resolved(expression="$1 * 2"):
    result = cc.ResolveCalculatedChannelResponse()
    request = result.resolved.add(asset_id="asset").expression_request
    request.expression = expression
    request.expression_channel_references.add(channel_reference="$1", channel_id="raw-id")
    return result


def _page(key, value, *, name="", second=1, run="run", token=""):
    series = DoubleValues()
    series.metadata.channel.channel_id = key
    series.metadata.channel.name = name
    series.metadata.run.run_id = run
    series.metadata.asset.asset_id = "asset"
    series.values.add(value=value).timestamp.seconds = second
    response = GetDataResponse(next_page_token=token)
    # GetData uses the bare message name as the Any type URL.
    response.data.add(type_url=series.DESCRIPTOR.full_name, value=series.SerializeToString())
    return response


@pytest.fixture
def reader(monkeypatch):
    client = SiftClient(api_key="test", grpc_url="localhost:50051", rest_url="localhost:8080")
    stub = AsyncMock()
    monkeypatch.setattr(client.grpc_client, "get_stub", lambda _: stub)
    stub.BatchResolveCalculatedChannels.return_value = cc.BatchResolveCalculatedChannelsResponse(
        responses=[_resolved()]
    )
    yield client.async_.channels, stub
    client.grpc_client.close_sync()


@pytest.fixture
def voltage():
    return Channel._from_proto(
        ChannelProto(
            channel_id="raw-id",
            name="voltage",
            asset_id="asset",
            data_type=CHANNEL_DATA_TYPE_DOUBLE,
        )
    )


async def test_ingested_read_skips_calculation_resolution(reader, voltage):
    api, stub = reader
    stub.GetData.return_value = _page("raw-id", 3, name="voltage")
    frames = await api.get_data(channels=[voltage], ignore_cache=True)
    assert frames["voltage"]["voltage"].tolist() == [3]
    stub.BatchResolveCalculatedChannels.assert_not_called()


async def test_mixed_read_paginates_saved_calculation_and_only_caches_raw(reader, voltage):
    api, stub = reader
    saved = CalculatedChannel._from_proto(_saved())

    def get_data(request):
        (query,) = request.queries
        assert request.page_size == 1
        if query.HasField("channel"):
            assert query.channel.channel_id == voltage.id_
            return _page("raw-id", 3, name="voltage")
        calc = query.calculated_channel
        assert calc.run_id == "run"
        assert calc.expression == _resolved().resolved[0].expression_request
        if request.page_token == "next":
            return _page(calc.channel_key, 8, second=2)
        return _page(calc.channel_key, 6, token="next")

    stub.GetData.side_effect = get_data
    for _ in range(2):
        frames = await api.get_data(
            channels=[voltage, saved],
            run="run",
            start_time=pd.Timestamp(1, unit="s", tz="UTC"),
            end_time=pd.Timestamp(3, unit="s", tz="UTC"),
            page_size=1,
        )
        assert frames["voltage"]["voltage"].tolist() == [3]
        assert frames["double"]["double"].tolist() == [6, 8]
    assert stub.GetData.await_count == 5  # One raw fetch plus two calculated pages per read.
    stub.GetCalculatedChannelVersions.assert_not_called()


async def test_deserialized_channels_use_their_saved_versions(reader):
    api, stub = reader
    double, offset = _saved(), _saved("offset", "$1 + 1")
    double.function_dependencies.add(user_defined_function_version_id="function-v1")
    channels = [
        CalculatedChannel.model_validate_json(
            CalculatedChannel._from_proto(proto).model_dump_json()
        )
        for proto in (double, offset)
    ]
    stub.GetCalculatedChannelVersions.return_value = cc.GetCalculatedChannelVersionsResponse(
        calculated_channels=[offset, double]
    )
    stub.BatchResolveCalculatedChannels.return_value = cc.BatchResolveCalculatedChannelsResponse(
        responses=[_resolved(), _resolved("$1 + 1")]
    )
    stub.GetData.return_value = GetDataResponse()

    await api.get_data(channels=channels)

    stub.GetCalculatedChannelVersions.assert_awaited_once_with(
        cc.GetCalculatedChannelVersionsRequest(
            calculated_channel_version_ids=["double-v1", "offset-v1"]
        )
    )
    requests = stub.BatchResolveCalculatedChannels.call_args.args[0].requests
    assert [r.calculated_channel_configuration for r in requests] == [
        double.calculated_channel_configuration,
        offset.calculated_channel_configuration,
    ]
    queries = [call.args[0].queries[0].calculated_channel for call in stub.GetData.call_args_list]
    expressions = {q.channel_key: q.expression for q in queries}
    assert expressions["double"].function_dependencies == double.function_dependencies
    assert not expressions["offset"].function_dependencies


async def test_missing_saved_version_does_not_fall_back_to_latest(reader):
    api, stub = reader
    saved = CalculatedChannel._from_proto(_saved()).model_copy(update={"proto": None})
    stub.GetCalculatedChannelVersions.return_value = cc.GetCalculatedChannelVersionsResponse()
    with pytest.raises(ValueError, match="double-v1"):
        await api.get_data(channels=[saved])
    stub.BatchResolveCalculatedChannels.assert_not_called()
    stub.GetData.assert_not_called()


async def test_draft_and_dict_return_distinct_arrow_tables(reader):
    pytest.importorskip("pyarrow")
    api, stub = reader
    stub.BatchResolveCalculatedChannels.return_value = cc.BatchResolveCalculatedChannelsResponse(
        responses=[_resolved(), _resolved("$1 + 1")]
    )

    def get_data(request):
        calc = request.queries[0].calculated_channel
        assert not calc.HasField("run_id")
        return _page(calc.channel_key, 6 if calc.expression.expression == "$1 * 2" else 4)

    stub.GetData.side_effect = get_data
    tables = await api.get_data_as_arrow(
        channels=[_draft(), _draft("offset", "$1 + 1").model_dump()]
    )
    assert tables["double"]["double"].to_pylist() == [6]
    assert tables["offset"]["offset"].to_pylist() == [4]
    stub.CreateCalculatedChannel.assert_not_called()


async def test_run_scopes_a_draft_without_mutating_it(reader):
    api, stub = reader
    draft = _draft().model_copy(update={"asset_ids": None})
    stub.GetData.return_value = GetDataResponse()
    assert await api.get_data(run="run", channels=[draft]) == {}
    (request,) = stub.BatchResolveCalculatedChannels.call_args.args[0].requests
    assert request.run.id == "run"
    assert request.calculated_channel_configuration.asset_configuration.all_assets
    assert draft.all_assets is None


async def test_draft_with_metadata_can_be_read_twice_then_saved(reader):
    api, stub = reader
    draft = _draft()
    draft.metadata = {"source": "bench"}
    stub.GetData.return_value = _page("double", 6)
    stub.CreateCalculatedChannel.return_value = cc.CreateCalculatedChannelResponse(
        calculated_channel=_saved()
    )

    for _ in range(2):
        frames = await api.get_data(channels=[draft])
        assert frames["double"]["double"].tolist() == [6]
    await api.client.async_.calculated_channels.create(draft)
    (metadata,) = stub.CreateCalculatedChannel.call_args.args[0].metadata
    assert metadata.key.name == "source"
    assert metadata.string_value == "bench"


async def test_unresolved_calculation_reports_name_and_reason(reader):
    api, stub = reader
    response = cc.ResolveCalculatedChannelResponse()
    response.unresolved.add(asset_name="motor", error_message="missing voltage")
    stub.BatchResolveCalculatedChannels.return_value = cc.BatchResolveCalculatedChannelsResponse(
        responses=[response]
    )
    with pytest.raises(ValueError, match="missing voltage") as exc:
        await api.get_data(channels=[_draft()])
    assert "double" in str(exc.value)
    stub.GetData.assert_not_called()


async def test_duplicate_names_do_not_overwrite_results(reader):
    api, stub = reader
    with pytest.raises(ValueError, match="(?i)double|duplicate"):
        await api.get_data(channels=[_draft(), _draft(expression="$1 + 1")])
    stub.GetData.assert_not_called()


async def test_draft_name_cannot_shadow_ingested_channel(reader, voltage):
    api, stub = reader
    with pytest.raises(ValueError, match="voltage"):
        await api.get_data(channels=[_draft("voltage"), voltage])
    stub.BatchResolveCalculatedChannels.assert_not_called()
    stub.GetData.assert_not_called()


async def test_ambiguous_asset_scope_requires_narrowing(reader):
    api, stub = reader
    response = stub.BatchResolveCalculatedChannels.return_value.responses[0]
    response.resolved.add(
        asset_id="other", expression_request=response.resolved[0].expression_request
    )
    with pytest.raises(ValueError, match="(?i)asset"):
        await api.get_data(channels=[_draft().model_copy(update={"asset_ids": ["asset", "other"]})])
    stub.GetData.assert_not_called()


async def test_overlapping_runs_do_not_merge_at_the_same_timestamp(reader):
    api, stub = reader
    stub.GetData.side_effect = [_page("double", 6, token="next"), _page("double", 8, run="other")]
    with pytest.raises(ValueError, match="run="):
        await api.get_data(channels=[_draft()])
