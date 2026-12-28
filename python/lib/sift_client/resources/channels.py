from __future__ import annotations

from typing import TYPE_CHECKING, Sequence

from sift_client._internal.low_level_wrappers.channels import ChannelsLowLevelClient
from sift_client._internal.low_level_wrappers.units import UnitsLowLevelClient
from sift_client.resources._base import ResourceBase
from sift_client.sift_types.asset import Asset
from sift_client.sift_types.calculated_channel import CalculatedChannel, CalculatedChannelCreate
from sift_client.sift_types.channel import Channel, ChannelUpdate
from sift_client.sift_types.run import Run
from sift_client.util import cel_utils as cel

if TYPE_CHECKING:
    import re
    from datetime import datetime

    import pandas as pd
    import pyarrow as pa

    from sift_client.client import SiftClient


def _channel_ids_from_list(items: list[str | Channel]) -> list[str]:
    """Resolve a list of channel IDs or Channel objects to a list of channel IDs.

    Args:
        items: List of channel IDs (str) or Channel objects.

    Returns:
        List of channel ID strings.

    Raises:
        ValueError: If any Channel object has no id set.
    """
    ids: list[str] = []
    for item in items:
        if isinstance(item, str):
            ids.append(item)
        else:
            try:
                ids.append(item._id_or_error)
            except ValueError:
                raise ValueError("One or more Channel objects have no id set.") from None
    return ids


class ChannelsAPIAsync(ResourceBase):
    """High-level API for interacting with channels.

    This class provides a Pythonic, notebook-friendly interface for interacting with the ChannelsAPI.
    It handles automatic handling of gRPC services, seamless type conversion, and clear error handling.

    All methods in this class use the Channel class from the low-level wrapper, which is a user-friendly
    representation of a channel using standard Python data structures and types.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ChannelsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        super().__init__(sift_client)
        self._low_level_client = ChannelsLowLevelClient(grpc_client=self.client.grpc_client)
        self._units_low_level_client = UnitsLowLevelClient(grpc_client=self.client.grpc_client)
        self._data_low_level_client = None

    async def get(
        self,
        *,
        channel_id: str,
    ) -> Channel:
        """Get a Channel.

        Args:
            channel_id: The ID of the channel.

        Returns:
            The Channel.
        """
        channel = await self._low_level_client.get_channel(channel_id=channel_id)
        return self._apply_client_to_instance(channel)

    async def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        # self ids
        channel_ids: list[str] | None = None,
        # created/modified ranges
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        # channel specific
        asset: Asset | str | None = None,
        assets: list[str | Asset] | None = None,
        run: Run | str | None = None,
        # common filters
        description_contains: str | None = None,
        archived: bool | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Channel]:
        """List channels with optional filtering.

        Args:
            name: Exact name of the channel.
            names: List of channel names to filter by.
            name_contains: Partial name of the channel.
            name_regex: Regular expression to filter channels by name.
            channel_ids: Filter to channels with any of these IDs.
            created_after: Filter channels created after this datetime. Note: This is related to the channel creation time, not the timestamp of the underlying data.
            created_before: Filter channels created before this datetime. Note: This is related to the channel creation time, not the timestamp of the underlying data.
            modified_after: Filter channels modified after this datetime.
            modified_before: Filter channels modified before this datetime.
            asset: Filter channels associated with this Asset or asset ID.
            assets: Filter channels associated with these Assets or asset IDs.
            run: Filter channels associated with this Run or run ID.
            description_contains: Partial description of the channel.
            archived: If True, searches for archived channels.
            filter_query: Explicit CEL query to filter channels.
            order_by: Field and direction to order results by.
            limit: Maximum number of channels to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Channels that matches the filter criteria.
        """
        filter_parts = [
            *self._build_name_cel_filters(
                name=name, names=names, name_contains=name_contains, name_regex=name_regex
            ),
            *self._build_time_cel_filters(
                created_after=created_after,
                created_before=created_before,
                modified_after=modified_after,
                modified_before=modified_before,
            ),
            *self._build_common_cel_filters(
                description_contains=description_contains,
                filter_query=filter_query,
            ),
        ]
        if channel_ids:
            filter_parts.append(cel.in_("channel_id", channel_ids))
        if asset is not None:
            asset_id = asset._id_or_error if isinstance(asset, Asset) else asset
            filter_parts.append(cel.equals("asset_id", asset_id))
        if assets:
            asset_ids = [
                asset._id_or_error if isinstance(asset, Asset) else asset for asset in assets
            ]
            filter_parts.append(cel.in_("asset_id", asset_ids))
        if run is not None:
            run_id = run.id_ if isinstance(run, Run) else run
            filter_parts.append(cel.equals("run_id", run_id))

        # This is opposite of usual archived state
        if archived is not None:
            filter_parts.append(cel.equals("active", not archived))

        query_filter = cel.and_(*filter_parts)

        channels = await self._low_level_client.list_all_channels(
            query_filter=query_filter or None,
            order_by=order_by,
            max_results=limit,
            **({"page_size": page_size} if page_size is not None else {}),
        )
        return self._apply_client_to_instances(channels)

    async def find(self, **kwargs) -> Channel | None:
        """Find a single channel matching the given query. Takes the same arguments as `list`. If more than one channel is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Channel found or None.
        """
        channels = await self.list_(**kwargs)
        if len(channels) > 1:
            raise ValueError(f"Multiple ({len(channels)}) channels found for query")
        elif len(channels) == 1:
            return channels[0]
        return None

    async def update(
        self,
        channel: str | Channel,
        update: ChannelUpdate | dict,
    ) -> Channel:
        """Update a Channel.

        Args:
            channel: The Channel or channel ID to update.
            update: Updates to apply to the Channel. See ChannelUpdate for the updatable fields
                (description, unit, metadata, and archived status).

        Returns:
            The updated Channel.
        """
        channel_id = channel._id_or_error if isinstance(channel, Channel) else channel
        if isinstance(update, dict):
            update = ChannelUpdate.model_validate(update)
        # Resolve the caller's unit name to a unit id for the update.
        if update.unit:
            unit = await self._units_low_level_client.create_unit(update.unit)
            update = update.model_copy(update={"unit": unit.unit_id})
        update.resource_id = channel_id
        updated_channel = await self._low_level_client.update_channel(update=update)
        return self._apply_client_to_instance(updated_channel)

    async def archive(self, channels: list[str | Channel]) -> None:
        """Batch archive channels by setting active to false.

        Args:
            channels: List of channel IDs or Channel objects to archive. If a Channel
                has no id set, raises ValueError.
        """
        channel_ids = _channel_ids_from_list(channels)
        await self._low_level_client.batch_archive_channels(channel_ids)

    async def unarchive(self, channels: list[str | Channel]) -> None:
        """Batch unarchive channels by setting active to true.

        Args:
            channels: List of channel IDs or Channel objects to unarchive. If a Channel
                has no id set, raises ValueError.
        """
        channel_ids = _channel_ids_from_list(channels)
        await self._low_level_client.batch_unarchive_channels(channel_ids)

    def _ensure_data_low_level_client(self):
        """Ensure that the data low level client is initialized. Separated out like this to not require large dependencies (pandas/pyarrow) for the client if not fetching data."""
        if self._data_low_level_client is None:
            from sift_client._internal.low_level_wrappers.data import (
                ChannelDataCache,
                DataLowLevelClient,
            )

            # The shared on-disk store lives on the client; we just wrap it
            # in the channel-side adapter. Cache configuration (enable /
            # disable / clear / path / max_bytes) is owned by
            # ``client.cache`` — there's no resource-level knob anymore.
            store = self.client._get_disk_cache()
            self._data_low_level_client = DataLowLevelClient(
                grpc_client=self.client.grpc_client,
                channel_cache=ChannelDataCache(store),
            )

    async def get_data(
        self,
        *,
        channels: Sequence[Channel | CalculatedChannel | CalculatedChannelCreate | dict],
        run: Run | str | None = None,
        start_time: pd.Timestamp | datetime | None = None,
        end_time: pd.Timestamp | datetime | None = None,
        limit: int | None = None,
        page_size: int | None = None,
        include_received_at: bool = False,
        ignore_cache: bool = False,
        show_progress: bool | None = None,
    ) -> dict[str, pd.DataFrame]:
        """Read ingested channels, calculated channels, or both.

        Calculations run on the server without saving drafts or caching their results.
        Each calculation must resolve to a single series with a unique name.
        If several assets or runs match, narrow the selection before reading.

        Args:
            channels: Any mix of ingested Channel objects, saved CalculatedChannel
                objects, and unsaved CalculatedChannelCreate objects or dictionaries.
                Reference inputs in draft expressions by channel name. Drafts default
                to the assets in the run. Without a run, specify the draft's
                asset_ids or tag_ids.
            run: The Run or run_id to get data for.
            start_time: The start time to get data for, inclusive. Pass a
                ``pd.Timestamp`` to bound the query at nanosecond
                resolution; a ``datetime`` bounds it at microseconds.
            end_time: The end time to get data for, exclusive. Same
                resolution rule as ``start_time``.
            limit: The maximum number of data points to return. Will be in increments of page_size or default page size defined by the call if no page_size is provided.
            page_size: Number of data points to fetch per request. Defaults to 100,000.
                The server caps this at 1,000,000; values above that are coerced down.
                Increase toward 1,000,000 to reduce round-trips on large datasets.
            include_received_at: Use a UTC MultiIndex with the sample's original
                ``timestamp`` and the time Sift received it (``received_at``).
                Missing arrival times are ``NaT``, including all samples from enum,
                bit-field, and calculated channels. This bypasses the cache and preserves
                samples that share a data timestamp across pages.
            ignore_cache: Whether to ignore cached data and fetch fresh data from the server.
            show_progress: If True, display a progress bar naming each channel as
                its data is fetched. Defaults to True for sync, False for async.
                Use ``sift_client.config.show_progress = False`` to disable globally.

        Returns:
            A dictionary mapping channel names to pandas DataFrames containing the channel data.

        Examples:
            Compare each sample's arrival time with its original timestamp.

            ```python
            data = client.channels.get_data(
                run=run, channels=[voltage], include_received_at=True
            )
            df = data[voltage.name]
            timestamps = df.index.get_level_values("timestamp")
            delay = df.index.get_level_values("received_at") - timestamps
            ```

            Read a calculated channel alongside an ingested channel.

            ```python
            draft = CalculatedChannelCreate(
                name="voltage_mv",
                expression="$1 * 1000",
                expression_channel_references=[
                    ChannelReference(channel_reference="$1", channel_identifier=voltage.name)
                ],
            )
            data = client.channels.get_data(run=run, channels=[voltage, draft])
            ```
        """
        ingested: list[Channel] = []
        calculations: list[CalculatedChannel | CalculatedChannelCreate] = []
        for channel in channels:
            if isinstance(channel, Channel):
                ingested.append(channel)
            elif isinstance(channel, (CalculatedChannel, CalculatedChannelCreate)):
                calculations.append(channel)
            elif isinstance(channel, dict):
                calculations.append(CalculatedChannelCreate.model_validate(channel))
            else:
                raise TypeError(
                    "Expected a Channel, CalculatedChannel, CalculatedChannelCreate, "
                    f"or draft dictionary, got {type(channel).__name__}."
                )

        if calculations:
            names = {ch.name for ch in ingested}
            for ch in ingested:
                names.update(f"{ch.name}.{el.name}" for el in ch.bit_field_elements)
            for cc in calculations:
                if not cc.name.strip() or cc.name in names:
                    raise ValueError(f"Expected a unique, nonempty channel name, got {cc.name!r}.")
                names.add(cc.name)
        self._ensure_data_low_level_client()

        if show_progress is None:
            show_progress = self._show_progress()

        # An empty run ID combines runs for calculated queries only. Omit it for both.
        run_id = run._id_or_error if isinstance(run, Run) else run or None
        return await self._data_low_level_client.get_channel_data(  # type: ignore
            channels=ingested,
            calculated_channels=calculations,
            run_id=run_id,
            start_time=start_time,
            end_time=end_time,
            max_results=limit,
            page_size=page_size,
            include_received_at=include_received_at,
            ignore_cache=ignore_cache,
            show_progress=show_progress,
        )

    async def get_data_as_arrow(
        self,
        *,
        channels: Sequence[Channel | CalculatedChannel | CalculatedChannelCreate | dict],
        run: Run | str | None = None,
        start_time: pd.Timestamp | datetime | None = None,
        end_time: pd.Timestamp | datetime | None = None,
        limit: int | None = None,
        page_size: int | None = None,
        include_received_at: bool = False,
        ignore_cache: bool = False,
        show_progress: bool | None = None,
    ) -> dict[str, pa.Table]:
        """Read ingested and calculated channels as PyArrow tables. See `get_data` for options.

        With ``include_received_at=True``, ``table.to_pandas()`` restores the
        ``timestamp`` and ``received_at`` index levels.
        """
        from pyarrow import Table as ArrowTable

        data = await self.get_data(
            channels=channels,
            run=run,
            start_time=start_time,
            end_time=end_time,
            limit=limit,
            page_size=page_size,
            include_received_at=include_received_at,
            ignore_cache=ignore_cache,
            show_progress=show_progress,
        )
        return {k: ArrowTable.from_pandas(v) for k, v in data.items()}
