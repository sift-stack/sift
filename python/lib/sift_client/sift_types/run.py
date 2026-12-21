from __future__ import annotations

from datetime import datetime, timedelta, timezone
from typing import TYPE_CHECKING, ClassVar

import pandas as pd  # noqa: TC002
from pydantic import ConfigDict, model_validator
from sift.runs.v2.runs_pb2 import CreateRunRequest as CreateRunRequestProto
from sift.runs.v2.runs_pb2 import Run as RunProto

from sift_client._internal.time import to_timestamp_nanos
from sift_client.sift_types._base import (
    BaseType,
    MappingHelper,
    ModelCreate,
    ModelCreateUpdateBase,
    ModelUpdate,
)
from sift_client.sift_types._mixins.file_attachments import FileAttachmentsMixin
from sift_client.sift_types.tag import Tag
from sift_client.util.metadata import metadata_dict_to_proto, metadata_proto_to_dict

if TYPE_CHECKING:
    from pathlib import Path
    from typing import Literal, Mapping, Sequence

    from sift_stream_bindings import RunFormPy

    from sift_client.client import SiftClient
    from sift_client.sift_types.annotation import Annotation
    from sift_client.sift_types.asset import Asset
    from sift_client.sift_types.data_import import DataImport, DataTypeKey, ImportConfig
    from sift_client.sift_types.job import Job


class Run(BaseType[RunProto, "Run"], FileAttachmentsMixin):
    """Run model representing a data collection run.

    ``start_time`` and ``stop_time`` are nanosecond ``pandas.Timestamp``
    values, the same resolution as channel data from ``get_data``. A time
    axis built from these lines up with that data when both are read as
    integers.
    """

    # pandas.Timestamp has no pydantic schema, so it is validated with isinstance.
    model_config = ConfigDict(arbitrary_types_allowed=True)

    # Required fields
    name: str
    description: str
    created_date: datetime
    modified_date: datetime
    created_by_user_id: str
    modified_by_user_id: str
    organization_id: str
    # NOTE: update() replaces this map wholesale. See TODO(metadata-mixin) in
    # sift_types/_mixins/metadata.py before adding keys at runtime.
    metadata: dict[str, str | float | bool]
    tags: list[str]
    asset_ids: list[str]
    is_adhoc: bool
    is_archived: bool

    # Optional fields
    start_time: pd.Timestamp | datetime | None
    stop_time: pd.Timestamp | datetime | None
    duration: timedelta | None
    default_report_id: str | None
    client_key: str | None
    archived_date: datetime | None

    @classmethod
    def _from_proto(cls, proto: RunProto, sift_client: SiftClient | None = None) -> Run:
        return cls(
            proto=proto,
            id_=proto.run_id,
            created_date=proto.created_date.ToDatetime(tzinfo=timezone.utc),
            modified_date=proto.modified_date.ToDatetime(tzinfo=timezone.utc),
            created_by_user_id=proto.created_by_user_id,
            modified_by_user_id=proto.modified_by_user_id,
            organization_id=proto.organization_id,
            start_time=(
                to_timestamp_nanos(proto.start_time) if proto.HasField("start_time") else None
            ),
            stop_time=(
                to_timestamp_nanos(proto.stop_time) if proto.HasField("stop_time") else None
            ),
            duration=(proto.duration.ToTimedelta() if proto.HasField("duration") else None),
            name=proto.name,
            description=proto.description,
            tags=list(proto.tags),
            default_report_id=proto.default_report_id,
            client_key=proto.client_key if proto.HasField("client_key") else None,
            metadata=metadata_proto_to_dict(proto.metadata),  # type: ignore
            asset_ids=list(proto.asset_ids),
            archived_date=(
                proto.archived_date.ToDatetime(tzinfo=timezone.utc)
                if proto.HasField("archived_date")
                else None
            ),
            is_archived=proto.is_archived,
            is_adhoc=proto.is_adhoc,
            _client=sift_client,
        )

    @property
    def assets(self) -> list[Asset]:
        """Return all assets associated with this run."""
        if not self.asset_ids:
            return []
        return self.client.assets.list_(asset_ids=self.asset_ids)

    @property
    def annotations(self) -> list[Annotation]:
        """Fetch the Annotations on this run."""
        return self.client.annotations.list_(runs=[self])

    @property
    def data_imports(self) -> list[DataImport]:
        """Return all data imports that ingested into this run."""
        return self.client.data_import.list_(runs=[self._id_or_error])

    def archive(self) -> Run:
        """Archive the run."""
        updated_run = self.client.runs.archive(run=self)
        self._update(updated_run)
        return self

    def unarchive(self) -> Run:
        """Unarchive the run."""
        updated_run = self.client.runs.unarchive(run=self)
        self._update(updated_run)
        return self

    def update(self, update: RunUpdate | dict) -> Run:
        """Update the Run.

        Args:
            update: The update to apply to the run. See RunUpdate for more updatable fields.

        Returns:
            The updated run.
        """
        updated_run = self.client.runs.update(run=self, update=update)
        self._update(updated_run)
        return self

    def stop(self) -> Run:
        """Stop the run."""
        self.client.runs.stop(run=self)
        updated_run = self.client.runs.get(run_id=self.id_)
        self._update(updated_run)
        return self

    def import_data(
        self,
        file_path: str | Path | Sequence[str | Path],
        *,
        asset: Asset | str | None = None,
        config: ImportConfig | Mapping[str | Path, ImportConfig] | None = None,
        data_type: DataTypeKey | None = None,
        show_progress: bool | None = None,
        leave_run_open: bool = False,
        compression: Literal["gzip"] | None = None,
    ) -> Job:
        """Import data from a file, or a list of files, into this run.

        Convenience method that calls ``client.data_import.import_from_path``
        with this run pre-filled. If the run has exactly one asset,
        ``asset`` is inferred automatically.

        If you have more than one file for this run, pass the paths in one
        call. That is one import. A finished import stops this run unless
        ``leave_run_open`` is true. Set that when more files are still
        coming, then call ``stop`` after the last import.

        Args:
            file_path: Path to the local file to import, or a list of paths.
                Pass every file in one call when they belong together. Two
                or more paths are uploaded as one zip.
            asset: Asset object or asset name to import data into.
            config: Import configuration for one file, or a mapping of path
                to configuration. A file with no entry is detected.
                Auto-detected when omitted.
            data_type: Explicit data type key for ambiguous formats.
            show_progress: Display progress bars for gzip compression and upload.
            leave_run_open: If true, the import does not mark this run
                stopped, so run-stop automations do not fire. Defaults to
                false.
            compression: Use ``"gzip"`` to upload a temporary compressed copy.
                Off by default. Ignored for ZIP files and multi-file imports.

        Returns:
            A ``Job`` handle for the pending import.
        """
        if asset is None and len(self.asset_ids) == 1:
            asset = self.client.assets.get(asset_id=self.asset_ids[0])

        return self.client.data_import.import_from_path(
            file_path,
            asset=asset,
            config=config,
            data_type=data_type,
            run=self,
            show_progress=show_progress,
            leave_run_open=leave_run_open,
            compression=compression,
        )


class RunBase(ModelCreateUpdateBase):
    """Base class for Run create and update models with shared fields and validation."""

    description: str | None = None
    start_time: datetime | None = None
    stop_time: datetime | None = None
    tags: list[str] | list[Tag] | None = None
    metadata: dict[str, str | float | bool] | None = None

    _to_proto_helpers: ClassVar[dict[str, MappingHelper]] = {
        "metadata": MappingHelper(
            proto_attr_path="metadata",
            update_field="metadata",
            converter=metadata_dict_to_proto,
        ),
        "tags": MappingHelper(
            proto_attr_path="tags",
            update_field="tags",
            converter=lambda tags: [tag.name if isinstance(tag, Tag) else tag for tag in tags],
        ),
    }

    @model_validator(mode="after")
    def _validate_time_fields(self):
        """Validate time-related fields after initialization."""
        if self.stop_time is not None and self.start_time is None:
            raise ValueError("start_time must be provided if stop_time is provided")

        if self.start_time is not None and self.stop_time is not None:
            if self.start_time >= self.stop_time:
                raise ValueError("start_time must be before stop_time")

        return self


class RunCreate(RunBase, ModelCreate[CreateRunRequestProto]):
    """Create model for Run."""

    name: str
    client_key: str | None = None
    organization_id: str | None = None

    def _get_proto_class(self) -> type[CreateRunRequestProto]:
        return CreateRunRequestProto

    def _to_rust_form(self) -> RunFormPy:
        # Importing here to allow sift_stream_bindings to be an optional dependancy for non-ingestion users
        from sift_stream_bindings import MetadataPy, MetadataValuePy, RunFormPy

        if self.client_key:
            client_key = self.client_key
        else:
            client_key = self.name

        if self.tags:
            tags = [tag.name if isinstance(tag, Tag) else tag for tag in self.tags]
        else:
            tags = None

        if self.metadata:
            metadata = []
            for key, value in self.metadata.items():
                metadata.append(MetadataPy(key=key, value=MetadataValuePy(value)))
        else:
            metadata = None

        return RunFormPy(
            name=self.name,
            client_key=client_key,
            description=self.description,
            tags=tags,
            metadata=metadata,
        )


class RunUpdate(RunBase, ModelUpdate[RunProto]):
    """Update model for Run."""

    name: str | None = None
    is_archived: bool | None = None

    def _get_proto_class(self) -> type[RunProto]:
        return RunProto

    def _add_resource_id_to_proto(self, proto_msg: RunProto):
        if self._resource_id is None:
            raise ValueError("Resource ID must be set before adding to proto")
        proto_msg.run_id = self._resource_id
