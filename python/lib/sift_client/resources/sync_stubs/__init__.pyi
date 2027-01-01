# Auto-generated stub

from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    import re
    from collections.abc import Iterable, Mapping
    from datetime import datetime, timedelta
    from pathlib import Path
    from typing import TYPE_CHECKING, Any, BinaryIO, Literal, Sequence

    import pandas as pd
    import pyarrow as pa

    from sift_client._internal.low_level_wrappers.test_results import (
        ReplayResult,
    )
    from sift_client.client import SiftClient
    from sift_client.sift_types.annotation import (
        Annotation,
        AnnotationCommentElement,
        AnnotationCreateBase,
        AnnotationLog,
        AnnotationLogKind,
        AnnotationState,
        AnnotationType,
        AnnotationUpdate,
    )
    from sift_client.sift_types.artifact import (
        Artifact,
        ArtifactCreate,
        ArtifactCreatedVia,
        ArtifactType,
        ArtifactUpdate,
        ArtifactVersion,
    )
    from sift_client.sift_types.asset import Asset, AssetUpdate
    from sift_client.sift_types.calculated_channel import (
        CalculatedChannel,
        CalculatedChannelCreate,
        CalculatedChannelUpdate,
    )
    from sift_client.sift_types.campaign import (
        Campaign,
        CampaignCreate,
        CampaignReportSummary,
        CampaignUpdate,
    )
    from sift_client.sift_types.channel import Channel, ChannelUpdate
    from sift_client.sift_types.data_import import (
        DataImport,
        DataImportStatus,
        DataTypeKey,
        ImportConfig,
        TimeFormat,
    )
    from sift_client.sift_types.export import ExportOutputFormat
    from sift_client.sift_types.file_attachment import (
        FileAttachment,
        FileAttachmentUpdate,
        RemoteFileEntityType,
    )
    from sift_client.sift_types.job import (
        Job,
        JobStatus,
        JobType,
    )
    from sift_client.sift_types.principal_attribute import (
        PrincipalAttributeAssignment,
        PrincipalAttributeEnumValue,
        PrincipalAttributeKey,
        PrincipalAttributeKeyUpdate,
        PrincipalAttributeValueLike,
        PrincipalAttributeValueType,
        PrincipalRef,
        PrincipalType,
    )
    from sift_client.sift_types.report import Report, ReportUpdate
    from sift_client.sift_types.report_template import (
        ReportTemplate,
        ReportTemplateCreate,
        ReportTemplateUpdate,
    )
    from sift_client.sift_types.resource_attribute import (
        ResourceAttributeAssignment,
        ResourceAttributeEntity,
        ResourceAttributeEnumValue,
        ResourceAttributeKey,
        ResourceAttributeKeyUpdate,
        ResourceAttributeValueLike,
        ResourceAttributeValueType,
    )
    from sift_client.sift_types.rule import (
        Rule,
        RuleCreate,
        RulePreviewResult,
        RuleUpdate,
        RuleVersion,
    )
    from sift_client.sift_types.run import Run, RunCreate, RunUpdate
    from sift_client.sift_types.tag import Tag, TagUpdate
    from sift_client.sift_types.test_report import (
        TestMeasurement,
        TestMeasurementCreate,
        TestMeasurementType,
        TestMeasurementUpdate,
        TestReport,
        TestReportCreate,
        TestReportUpdate,
        TestStatus,
        TestStep,
        TestStepCreate,
        TestStepType,
        TestStepUpdate,
    )
    from sift_client.sift_types.user import User
    from sift_client.sift_types.user_defined_function import (
        FunctionInput,
        FunctionUsage,
        UserDefinedFunction,
        UserDefinedFunctionCreate,
        UserDefinedFunctionUpdate,
        UserDefinedFunctionValidation,
        UserDefinedFunctionVersion,
    )
    from sift_client.sift_types.webhook import (
        Webhook,
        WebhookCreate,
        WebhookEventType,
        WebhookTest,
        WebhookUpdate,
    )

class AnnotationLogsAPI:
    """Sync counterpart to `AnnotationLogsAPIAsync`.

    High-level API for an annotation's history.

    Each log records one event: an assignment, a state change, or a comment.
    Reachable as `client.annotations.logs`.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the AnnotationLogsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def add_comment(
        self, annotation: str | Annotation, text: str | list[AnnotationCommentElement]
    ) -> AnnotationLog:
        """Add a comment to an annotation.

        Args:
            annotation: The Annotation or annotation ID to comment on.
            text: Plain text, or a list of elements to mix text with user mentions.

        Returns:
            The created AnnotationLog.

        Raises:
            ValueError: If an element sets both or neither of `text` and `user_id`.
        """
        ...

    def list_(
        self,
        *,
        annotation: str | Annotation,
        annotation_logs: list[str | AnnotationLog] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        kind: AnnotationLogKind | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[AnnotationLog]:
        """List annotation logs.

        Args:
            annotation: The Annotation or annotation ID whose history to list.
            annotation_logs: Filter to these AnnotationLogs or log IDs.
            created_after: Filter logs created after this datetime.
            created_before: Filter logs created before this datetime.
            modified_after: Filter logs modified after this datetime.
            modified_before: Filter logs modified before this datetime.
            created_by: Filter logs created by this user ID.
            kind: Filter to comments, state updates, or assignments.
            filter_query: Explicit CEL query to filter logs.
            order_by: Field and direction to order results by.
            limit: Maximum number of logs to return. If None, returns all matches.
            page_size: Number of results to fetch per request.

        Returns:
            A list of AnnotationLog objects that match the filter criteria.
        """
        ...

class AnnotationsAPI:
    """Sync counterpart to `AnnotationsAPIAsync`.

    High-level API for interacting with annotations.

    An annotation marks a time range on one or more assets. A data review annotation
    carries a review state and an assignee. A phase annotation marks a segment of a run
    and carries no state.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the AnnotationsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, annotation: str | Annotation) -> Annotation:
        """Archive an annotation.

        Args:
            annotation: The Annotation or annotation ID to archive.

        Returns:
            The archived Annotation.
        """
        ...

    def assign_to_user(self, annotation: str | Annotation, user: str | User) -> Annotation:
        """Assign an annotation to a user for review.

        Args:
            annotation: The Annotation or annotation ID to assign.
            user: The User or user ID to assign to.

        Returns:
            The updated Annotation.
        """
        ...

    def batch_archive(self, annotations: list[str | Annotation]) -> list[Annotation]:
        """Archive many annotations, one call per `BATCH_LIMIT` of them.

        Args:
            annotations: The Annotations or annotation IDs to archive.

        Returns:
            The archived Annotations.
        """
        ...

    def batch_unarchive(self, annotations: list[str | Annotation]) -> list[Annotation]:
        """Unarchive many annotations, one call per `BATCH_LIMIT` of them.

        Args:
            annotations: The Annotations or annotation IDs to unarchive.

        Returns:
            The unarchived Annotations.
        """
        ...

    def create(self, create: AnnotationCreateBase | dict) -> Annotation:
        """Create an annotation.

        Pass an `AnnotationCreate` for a data review or a `PhaseCreate` for a phase. A
        dict picks the model from its `annotation_type`, which may be a name or a number.

        Args:
            create: The annotation definition. `assets` takes Assets or asset IDs,
                `tags` takes Tags or tag names.

        Returns:
            The created Annotation.
        """
        ...

    def find(self, **kwargs) -> Annotation | None:
        """Find one annotation. Takes the same arguments as `list_`.

        Raises if more than one matches.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Annotation found or None.
        """
        ...

    def get(self, *, annotation_id: str) -> Annotation:
        """Get an Annotation.

        Args:
            annotation_id: The ID of the annotation.

        Returns:
            The Annotation.
        """
        ...

    def list_(
        self,
        *,
        name: str | Iterable[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        annotation_ids: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        tags: list[str] | list[Tag] | None = None,
        metadata: dict[str, Any] | None = None,
        annotation_type: AnnotationType | None = None,
        state: AnnotationState | None = None,
        assigned_to: Any | str | None = None,
        pending: bool | None = None,
        assets: list[Asset] | list[str] | None = None,
        runs: list[Run] | list[str] | None = None,
        rules: list[str | Rule] | None = None,
        reports: list[str | Report] | None = None,
        start_time_after: datetime | None = None,
        start_time_before: datetime | None = None,
        end_time_after: datetime | None = None,
        end_time_before: datetime | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Annotation]:
        """List annotations.

        Args:
            name: Exact name, or any iterable of names to match against.
            name_contains: Partial name of the annotation.
            name_regex: Regular expression to filter annotations by name.
            annotation_ids: Filter to annotations with any of these IDs.
            created_after: Filter annotations created after this datetime.
            created_before: Filter annotations created before this datetime.
            modified_after: Filter annotations modified after this datetime.
            modified_before: Filter annotations modified before this datetime.
            created_by: Filter annotations created by this user ID.
            modified_by: Filter annotations last modified by this user ID.
            tags: Filter annotations with any of these Tags or tag names.
            metadata: Filter annotations by metadata criteria.
            annotation_type: Filter to DATA_REVIEW or PHASE annotations.
            state: Filter to a review state.
            assigned_to: Filter to annotations assigned to this user's name.
            pending: Filter to annotations from an ongoing rule violation.
            rules: Filter to annotations created by any of these Rules or rule IDs.
            reports: Filter to annotations in any of these Reports or report IDs.
            assets: Filter annotations on any of these Assets or asset IDs.
            runs: Filter annotations on any of these Runs or run IDs.
            start_time_after: Filter annotations that start after this datetime.
            start_time_before: Filter annotations that start before this datetime.
            end_time_after: Filter annotations that end after this datetime.
            end_time_before: Filter annotations that end before this datetime.
            description_contains: Partial description of the annotation.
            include_archived: If True, include archived annotations in results.
            filter_query: Explicit CEL query to filter annotations.
            order_by: Field and direction to order results by.
            limit: Maximum number of annotations to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Annotation objects that match the filter criteria.
        """
        ...

    def set_accepted(self, annotation: str | Annotation) -> Annotation:
        """Set the review state to Accepted.

        Args:
            annotation: The Annotation or annotation ID.

        Returns:
            The updated Annotation.
        """
        ...

    def set_failed(self, annotation: str | Annotation) -> Annotation:
        """Set the review state to Failed.

        Args:
            annotation: The Annotation or annotation ID.

        Returns:
            The updated Annotation.
        """
        ...

    def set_open(self, annotation: str | Annotation) -> Annotation:
        """Set the review state to Open.

        Args:
            annotation: The Annotation or annotation ID.

        Returns:
            The updated Annotation.
        """
        ...

    def unarchive(self, annotation: str | Annotation) -> Annotation:
        """Unarchive an annotation.

        Args:
            annotation: The Annotation or annotation ID to unarchive.

        Returns:
            The unarchived Annotation.
        """
        ...

    def update(self, annotation: str | Annotation, update: AnnotationUpdate | dict) -> Annotation:
        """Update an Annotation.

        `tags`, `linked_channels`, and `metadata` are replaced, not merged.

        Args:
            annotation: The Annotation or annotation ID to update.
            update: Updates to apply to the Annotation.

        Returns:
            The updated Annotation.
        """
        ...
    @property
    def logs(self) -> AnnotationLogsAPI:
        """Nested AnnotationLogsAPI for making synchronous requests."""
        ...

class ArtifactVersionsAPI:
    """Sync counterpart to `ArtifactVersionsAPIAsync`.

    High-level API for an artifact's version history.

    Every create or update writes a new version. Reachable as `client.artifacts.versions`.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ArtifactVersionsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def list_(
        self,
        *,
        artifact: str | Artifact | None = None,
        title: str | None = None,
        titles: list[str] | None = None,
        title_contains: str | None = None,
        artifact_ids: list[str] | list[Artifact] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        created_by: User | str | None = None,
        metadata: dict[str, str | float | bool] | None = None,
        sources: list[Run | Asset] | None = None,
        derived_from: list[Artifact | str] | None = None,
        related_to: list[Run | Asset | Artifact] | None = None,
        file_name: str | None = None,
        created_via: ArtifactCreatedVia | None = None,
        artifact_type: ArtifactType | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[ArtifactVersion]:
        """List artifact versions, newest first by default.

        Takes the same filters as `ArtifactsAPI.list_`, evaluated against each version, so a
        filter can match an earlier version that the latest no longer matches.
        `ArtifactVersion.is_current` marks each artifact's current version.

        Args:
            artifact: Only this Artifact or artifact ID's versions. If None, searches the
                versions of every artifact.
            title: Exact title of the version.
            titles: Filter to versions with any of these titles.
            title_contains: Partial title of the version.
            artifact_ids: Filter to versions of these Artifacts or artifact IDs.
            created_after: Filter to versions of artifacts created after this datetime.
            created_before: Filter to versions of artifacts created before this datetime.
            created_by: Filter to versions of artifacts created by this User or user ID.
            metadata: Filter to versions whose metadata has all of these key-value pairs.
            sources: Filter to versions produced from any of these Runs or Assets.
            derived_from: Filter to versions derived from any of these Artifacts or
                artifact IDs.
            related_to: Filter to versions linked to any of these Runs, Assets, or
                Artifacts, by any relation.
            file_name: Exact file name of the version.
            created_via: Filter to versions of artifacts written by this surface.
            artifact_type: Filter to versions of artifacts of this type.
            include_archived: If True, include versions of archived artifacts. A named
                `artifact` lists its versions even when it is archived.
            filter_query: Explicit CEL query with the `ArtifactsAPI.list_` fields,
                evaluated against each version.
            order_by: Field and direction to order results by, over `created_date`,
                `version`, and `title`. The service default is `created_date desc`.
            limit: Maximum number of versions to return. If None, returns all matches.
            page_size: Number of results to fetch per request.

        Returns:
            A list of ArtifactVersion objects that match the filter criteria.
        """
        ...

    def promote(self, *, version: ArtifactVersion) -> Artifact:
        """Write a new latest version that copies an earlier version.

        Copies the title, summary, metadata, file, and `SOURCE` and `DERIVED_FROM` links of
        `version`. `ATTACHED_TO` links stay as on the latest version. Only the artifact's
        creator can promote, and promoting the latest version fails.

        Args:
            version: The ArtifactVersion to promote.

        Returns:
            The Artifact, resolved to the version the promotion wrote.
        """
        ...

class ArtifactsAPI:
    """Sync counterpart to `ArtifactsAPIAsync`.

    High-level API for interacting with artifacts.

    An artifact is a versioned file, such as a plot or a report, that Sift stores and
    shows in the app. Links record where the artifact surfaces (`ATTACHED_TO`) and what
    it was produced from (`SOURCE`), so you can find artifacts by the runs and assets
    they link to.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ArtifactsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, artifact: str | Artifact) -> Artifact:
        """Archive an artifact. Its versions and files stay in place.

        Args:
            artifact: The Artifact or artifact ID to archive.

        Returns:
            The archived Artifact.
        """
        ...

    def create(
        self,
        create: ArtifactCreate | dict,
        *,
        file: str | Path | bytes | BinaryIO,
        file_name: str | None = None,
    ) -> Artifact:
        """Create an artifact from a file.

        Creates the artifact and its first version, then uploads the file to that version.

        Args:
            create: The artifact's title, summary, metadata, links, and surface.
            file: The file to upload: a path, bytes, or a seekable binary file object such as
                `io.BytesIO`. A file object is sent whole, whatever its position.
            file_name: The stored file name when `file` is bytes or a file object. A path
                upload uses the file's own name.

        Returns:
            The created Artifact, resolved to version 1.

        Raises:
            ValueError: If `file` is a path that is not a regular file, or `file_name` is
                missing for bytes, not a bare name, or given with a path.

        Example:
            Publish bytes built in memory, without writing a file first:

                client.artifacts.create(
                    {"title": "Peak temperatures"},
                    file=json.dumps(peaks).encode(),
                    file_name="peak_temperatures.json",
                )
        """
        ...

    def download(
        self, *, artifact: str | Artifact | ArtifactVersion, output_path: str | Path
    ) -> None:
        """Download an artifact version's file to a local path.

        Args:
            artifact: An ArtifactVersion, an Artifact (uses its `artifact_version`), or an
                artifact ID (uses the latest version).
            output_path: The path to download the file to.

        Raises:
            ValueError: If the version has no file.
        """
        ...

    def find(self, **kwargs) -> Artifact | None:
        """Find one artifact. Takes the same arguments as `list_`.

        Raises if more than one matches.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Artifact found or None.
        """
        ...

    def get(self, *, artifact_id: str, artifact_version_id: str | None = None) -> Artifact:
        """Get an artifact.

        Args:
            artifact_id: The artifact to get.
            artifact_version_id: Resolve to this version instead of the latest.

        Returns:
            The Artifact.
        """
        ...

    def get_download_url(self, *, artifact: str | Artifact | ArtifactVersion) -> str:
        """Get a download URL for an artifact version's file.

        Args:
            artifact: An ArtifactVersion, an Artifact (uses its `artifact_version`), or an
                artifact ID (uses the latest version).

        Returns:
            The download URL.

        Raises:
            ValueError: If the version has no file.
        """
        ...

    def list_(
        self,
        *,
        title: str | None = None,
        titles: list[str] | None = None,
        title_contains: str | None = None,
        artifact_ids: list[str] | list[Artifact] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        created_by: User | str | None = None,
        metadata: dict[str, str | float | bool] | None = None,
        sources: list[Run | Asset] | None = None,
        derived_from: list[Artifact | str] | None = None,
        related_to: list[Run | Asset | Artifact] | None = None,
        file_name: str | None = None,
        created_via: ArtifactCreatedVia | None = None,
        artifact_type: ArtifactType | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Artifact]:
        """List artifacts, each resolved to its latest version.

        `sources`, `derived_from`, and `related_to` match the latest version's links. For
        other fields of the linked entity, such as a run name, use `filter_query`.

        Args:
            title: Exact title of the latest version.
            titles: Filter to artifacts whose latest version has any of these titles.
            title_contains: Partial title of the latest version.
            artifact_ids: Filter to these Artifacts or artifact IDs.
            created_after: Filter to artifacts created after this datetime.
            created_before: Filter to artifacts created before this datetime.
            created_by: Filter to artifacts created by this User or user ID.
            metadata: Filter to artifacts whose latest version has all of these key-value
                pairs.
            sources: Filter to artifacts produced from any of these Runs or Assets.
            derived_from: Filter to artifacts derived from any of these Artifacts or
                artifact IDs.
            related_to: Filter to artifacts linked to any of these Runs, Assets, or
                Artifacts, by any relation.
            file_name: Exact file name of the latest version.
            created_via: Filter to artifacts written by this surface.
            artifact_type: Filter to artifacts of this type.
            include_archived: If True, include archived artifacts in results.
            filter_query: Explicit CEL query to filter artifacts. Links filter with a
                comprehension over `runs` (relation, run_id, name, description, client_key,
                start_time, stop_time), `assets` (relation, asset_id, name), `canvases`
                (relation, canvas_id, name, description), or `links` (relation,
                entity_type, entity_id).
            order_by: Field and direction to order results by, over `created_date`,
                `version_created_date`, `archived_date`, `title`, `version`, and
                `file_type`. The service default is `created_date` ascending.
            limit: Maximum number of artifacts to return. If None, returns all matches.
            page_size: Number of results to fetch per request.

        Returns:
            A list of Artifact objects that match the filter criteria.

        Example:
            Artifacts produced from a run whose name contains "thermal":

                client.artifacts.list_(
                    filter_query='runs.exists(r, r.relation == "SOURCE" && r.name.contains("thermal"))'
                )
        """
        ...

    def read_bytes(self, *, artifact: str | Artifact | ArtifactVersion) -> bytes:
        """Read an artifact version's file into memory.

        This holds the whole file in memory. Use `download` for large files.

        Args:
            artifact: An ArtifactVersion, an Artifact (uses its `artifact_version`), or an
                artifact ID (uses the latest version).

        Returns:
            The file's bytes.

        Raises:
            ValueError: If the version has no file.

        Example:
            config = json.loads(client.artifacts.read_bytes(artifact=artifact))
        """
        ...

    def unarchive(self, artifact: str | Artifact) -> Artifact:
        """Unarchive an artifact.

        Args:
            artifact: The Artifact or artifact ID to unarchive.

        Returns:
            The unarchived Artifact.
        """
        ...

    def update(
        self,
        artifact: str | Artifact,
        update: ArtifactUpdate | dict,
        *,
        file: str | Path | bytes | BinaryIO | None = None,
        file_name: str | None = None,
    ) -> Artifact:
        """Write a new version of an artifact.

        `ArtifactUpdate` says how each field carries forward. With `file`, the new version
        gets new bytes, and its only `SOURCE` and `DERIVED_FROM` links are the ones in
        `update.links`.

        Args:
            artifact: The Artifact or artifact ID to update.
            update: The fields to change.
            file: New bytes for the new version: a path, bytes, or a seekable binary file
                object. A file object is sent whole, whatever its position.
            file_name: The stored file name when `file` is bytes or a file object. A path
                upload uses the file's own name.

        Returns:
            The Artifact, resolved to the new version.

        Raises:
            ValueError: If the update sets no field and has no `file`, or `file` and
                `file_name` are invalid as for `create`.
        """
        ...
    @property
    def versions(self) -> ArtifactVersionsAPI:
        """Nested ArtifactVersionsAPI for making synchronous requests."""
        ...

class AssetsAPI:
    """Sync counterpart to `AssetsAPIAsync`.

    High-level API for interacting with assets.

    This class provides a Pythonic, notebook-friendly interface for interacting with the AssetsAPI.
    It handles automatic handling of gRPC services, seamless type conversion, and clear error handling.

    All methods in this class use the Asset class from the low-level wrapper, which is a user-friendly
    representation of an asset using standard Python data structures and types.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the AssetsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, asset: str | Asset, *, archive_runs: bool = False) -> Asset:
        """Archive an asset.

        Args:
             asset: The Asset or asset ID to archive.
             archive_runs: If True, archive all Runs associated with the Asset.

        Returns:
             The archived Asset.
        """
        ...

    def find(self, **kwargs) -> Asset | None:
        """Find a single asset matching the given query. Takes the same arguments as `list_`. If more than one asset is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Asset found or None.
        """
        ...

    def get(self, *, asset_id: str | None = None, name: str | None = None) -> Asset:
        """Get an Asset.

        Args:
            asset_id: The ID of the asset.
            name: The name of the asset.

        Returns:
            The Asset.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        asset_ids: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        tags: list[Any] | list[str] | list[Tag] | None = None,
        metadata: list[Any] | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Asset]:
        """List assets with optional filtering.

        Args:
            name: Exact name of the asset.
            names: List of asset names to filter by.
            name_contains: Partial name of the asset.
            name_regex: Regular expression to filter assets by name.
            asset_ids: Filter to assets with any of these Ids.
            created_after: Filter assets created after this datetime.
            created_before: Filter assets created before this datetime.
            modified_after: Filter assets modified after this datetime.
            modified_before: Filter assets modified before this datetime.
            created_by: Filter assets created by this User or user ID.
            modified_by: Filter assets last modified by this User or user ID.
            tags: Filter assets with any of these Tags or tag names.
            metadata: Filter assets by metadata criteria.
            description_contains: Partial description of the asset.
            include_archived: If True, include archived assets in results.
            filter_query: Explicit CEL query to filter assets.
            order_by: Field and direction to order results by.
            limit: Maximum number of assets to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Asset objects that match the filter criteria.
        """
        ...

    def unarchive(self, asset: str | Asset) -> Asset:
        """Unarchive an asset.

        Args:
             asset: The Asset or asset ID to unarchive.

        Returns:
             The unarchived Asset.
        """
        ...

    def update(self, asset: str | Asset, update: AssetUpdate | dict) -> Asset:
        """Update an Asset.

        Args:
            asset: The Asset or asset ID to update.
            update: Updates to apply to the Asset.

        Returns:
            The updated Asset.
        """
        ...

class CalculatedChannelsAPI:
    """Sync counterpart to `CalculatedChannelsAPIAsync`.

    High-level API for interacting with calculated channels.

    This class provides a Pythonic, notebook-friendly interface for interacting with the CalculatedChannelsAPI.
    It handles automatic handling of gRPC services, seamless type conversion, and clear error handling.

    All methods in this class use the CalculatedChannel class from the low-level wrapper, which is a user-friendly
    representation of a calculated channel using standard Python data structures and types.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the CalculatedChannelsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, calculated_channel: str | CalculatedChannel) -> CalculatedChannel:
        """Archive a calculated channel.

        Args:
            calculated_channel: The id or CalculatedChannel object of the calculated channel to archive.

        Returns:
            The archived CalculatedChannel.
        """
        ...

    def create(self, create: CalculatedChannelCreate | dict) -> CalculatedChannel:
        """Create a calculated channel.

        Args:
            create: A CalculatedChannelCreate object or dictionary with configuration for the new calculated channel.
                   This should include properties like name, expression, channel_references, etc.

        Returns:
            The created CalculatedChannel.
        """
        ...

    def find(self, **kwargs) -> CalculatedChannel | None:
        """Find a single calculated channel matching the given query. Takes the same arguments as `list` but handles checking for multiple matches.
        Will raise an error if multiple calculated channels are found.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The CalculatedChannel found or None.
        """
        ...

    def get(
        self, *, calculated_channel_id: str | None = None, client_key: str | None = None
    ) -> CalculatedChannel:
        """Get a Calculated Channel.

        Args:
            calculated_channel_id: The ID of the calculated channel.
            client_key: The client key of the calculated channel.

        Returns:
            The CalculatedChannel.

        Raises:
            ValueError: If neither calculated_channel_id nor client_key is provided.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        calculated_channel_ids: list[str] | None = None,
        client_keys: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        tags: list[Any] | list[str] | list[Tag] | None = None,
        metadata: list[Any] | None = None,
        asset: Asset | str | None = None,
        run: Run | str | None = None,
        version: int | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[CalculatedChannel]:
        """List calculated channels with optional filtering. This will return the latest version. To find all versions, use `list_versions`.

        Args:
            name: Exact name of the calculated channel.
            names: List of calculated channel names to filter by.
            name_contains: Partial name of the calculated channel.
            name_regex: Regular expression string to filter calculated channels by name.
            calculated_channel_ids: Filter to calculated channels with any of these IDs.
            client_keys: Filter to calculated channels with any of these client keys.
            created_after: Created after this date.
            created_before: Created before this date.
            modified_after: Modified after this date.
            modified_before: Modified before this date.
            created_by: Calculated channels created by this user.
            modified_by: Calculated channels last modified by this user.
            tags: Filter calculated channels with any of these Tags or tag names.
            metadata: Filter calculated channels by metadata criteria.
            asset: Filter calculated channels associated with this Asset or asset ID.
            run: Filter calculated channels associated with this Run or run ID.
            version: The version of the calculated channel.
            description_contains: Partial description of the calculated channel.
            include_archived: Include archived calculated channels.
            filter_query: Explicit CEL query to filter calculated channels.
            order_by: How to order the retrieved calculated channels.
            limit: How many calculated channels to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of CalculatedChannels that matches the filter.
        """
        ...

    def list_versions(
        self,
        *,
        calculated_channel: CalculatedChannel | str | None = None,
        client_key: str | None = None,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        tags: list[Any] | list[str] | list[Tag] | None = None,
        metadata: list[Any] | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[CalculatedChannel]:
        """List versions of a calculated channel.

        Args:
            calculated_channel: The CalculatedChannel or ID of the calculated channel to get versions for.
            client_key: The client key of the calculated channel.
            name: Exact name of the calculated channel.
            names: List of calculated channel names to filter by.
            name_contains: Partial name of the calculated channel.
            name_regex: Regular expression string to filter calculated channels by name.
            created_after: Filter versions created after this datetime.
            created_before: Filter versions created before this datetime.
            modified_after: Filter versions modified after this datetime.
            modified_before: Filter versions modified before this datetime.
            created_by: Filter versions created by this user or user ID.
            modified_by: Filter versions modified by this user or user ID.
            tags: Filter versions with any of these Tags or tag names.
            metadata: Filter versions by metadata criteria.
            description_contains: Partial description of the calculated channel.
            include_archived: Include archived versions.
            filter_query: Explicit CEL query to filter versions.
            order_by: How to order the retrieved versions.
            limit: Maximum number of versions to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of CalculatedChannel versions that match the filter criteria.
        """
        ...

    def unarchive(self, calculated_channel: str | CalculatedChannel) -> CalculatedChannel:
        """Unarchive a calculated channel.

        Args:
            calculated_channel: The id or CalculatedChannel object of the calculated channel to unarchive.

        Returns:
            The unarchived CalculatedChannel.
        """
        ...

    def update(
        self,
        calculated_channel: CalculatedChannel | str,
        update: CalculatedChannelUpdate | dict,
        *,
        user_notes: str | None = None,
    ) -> CalculatedChannel:
        """Update a Calculated Channel.

        Args:
            calculated_channel: The CalculatedChannel or id of the CalculatedChannel to update.
            update: Updates to apply to the CalculatedChannel.
            user_notes: User notes for the update.

        Returns:
            The updated CalculatedChannel.
        """
        ...

class CampaignsAPI:
    """Sync counterpart to `CampaignsAPIAsync`.

    High-level API for interacting with campaigns.

    A campaign is a named list of reports. Seeding from runs collects every report
    those runs generated.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the CampaignsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def add_reports_to_campaign(
        self, campaign: str | Campaign, reports: list[Report] | list[str]
    ) -> Campaign:
        """Add reports to a campaign, keeping the ones already there.

        `CampaignService` has no append RPC, so this reads the report list, merges, and
        writes it back. Two concurrent calls drop one side's reports.

        Args:
            campaign: The Campaign or campaign ID to add to.
            reports: The Reports or report IDs to add.

        Returns:
            The updated Campaign.
        """
        ...

    def archive(self, campaign: str | Campaign) -> Campaign:
        """Archive a campaign.

        Args:
            campaign: The Campaign or campaign ID to archive.

        Returns:
            The archived Campaign.
        """
        ...

    def create(
        self,
        create: CampaignCreate | dict,
        *,
        reports: list[Report] | list[str] | None = None,
        runs: list[Run] | list[str] | None = None,
        campaign: str | Campaign | None = None,
    ) -> Campaign:
        """Create a new campaign, optionally seeded with reports.

        At most one seed may be given.

        Args:
            create: The campaign definition.
            reports: Seed with these Reports or report IDs.
            runs: Seed with every report these Runs generated.
            campaign: Duplicate this Campaign or campaign ID.

        Returns:
            The created Campaign.

        Raises:
            ValueError: If more than one seed is provided.
        """
        ...

    def find(self, **kwargs) -> Campaign | None:
        """Find one campaign. Takes the same arguments as `list_`.

        Raises if more than one matches.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Campaign found or None.
        """
        ...

    def get(
        self,
        campaign_id: str | None = None,
        *,
        client_key: str | None = None,
        organization_id: str | None = None,
        skip_report_summaries: bool = False,
    ) -> Campaign:
        """Get a Campaign by ID or client key.

        Args:
            campaign_id: The ID of the campaign.
            client_key: The client key, as an alternative to the ID.
            organization_id: Required with `client_key` if you belong to several orgs.
            skip_report_summaries: Omit the per-report counts. Much faster for large campaigns.

        Returns:
            The Campaign.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        campaign_ids: list[str] | None = None,
        client_keys: list[str] | None = None,
        created_by: Any | str | None = None,
        tags: list[str] | list[Tag] | None = None,
        metadata: dict[str, Any] | None = None,
        reports: list[Report] | list[str] | None = None,
        runs: list[Run] | list[str] | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        skip_report_summaries: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Campaign]:
        """List campaigns.

        Args:
            name: Exact name of the campaign.
            names: List of campaign names to filter by.
            name_contains: Partial name of the campaign.
            name_regex: Regular expression to filter campaigns by name.
            campaign_ids: Filter to campaigns with any of these IDs.
            client_keys: Filter to campaigns with any of these client keys.
            created_by: Filter campaigns created by this user ID.
            tags: Filter campaigns with any of these Tags or tag names.
            metadata: Filter campaigns by metadata criteria.
            reports: Filter campaigns containing any of these Reports or report IDs.
            runs: Filter campaigns containing any of these Runs or run IDs.
            description_contains: Partial description of the campaign.
            include_archived: If True, include archived campaigns in results.
            skip_report_summaries: Omit the per-report counts. Much faster over many
                campaigns; fetch counts for the ones you want with `report_summaries`.
            filter_query: Explicit CEL query to filter campaigns.
            order_by: Field and direction to order results by.
            limit: Maximum number of campaigns to return. If None, returns all matches.
            page_size: Number of results to fetch per request.

        Returns:
            A list of Campaign objects that match the filter criteria.
        """
        ...

    def report_summaries(
        self, campaigns: list[str | Campaign], *, organization_id: str | None = None
    ) -> dict[str, list[CampaignReportSummary]]:
        """Get per-report rule counts for several campaigns at once.

        Args:
            campaigns: The Campaigns or campaign IDs to summarize.
            organization_id: Required if you belong to several organizations.

        Returns:
            A mapping of campaign ID to its reports, with counts populated. The service
            returns each campaign's reports in no fixed order; `Campaign.report_summaries`
            orders them to match the campaign.
        """
        ...

    def unarchive(self, campaign: str | Campaign) -> Campaign:
        """Unarchive a campaign.

        Args:
            campaign: The Campaign or campaign ID to unarchive.

        Returns:
            The unarchived Campaign.
        """
        ...

    def update(self, campaign: str | Campaign, update: CampaignUpdate | dict) -> Campaign:
        """Update a Campaign.

        `reports`, `tags`, and `metadata` are replaced, not merged. Prefer
        `add_reports_to_campaign` to grow the report list.

        Args:
            campaign: The Campaign or campaign ID to update.
            update: Updates to apply to the Campaign.

        Returns:
            The updated Campaign.
        """
        ...

class ChannelsAPI:
    """Sync counterpart to `ChannelsAPIAsync`.

    High-level API for interacting with channels.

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
        ...

    def _run(self, coro): ...
    def archive(self, channels: list[str | Channel]) -> None:
        """Batch archive channels by setting active to false.

        Args:
            channels: List of channel IDs or Channel objects to archive. If a Channel
                has no id set, raises ValueError.
        """
        ...

    def find(self, **kwargs) -> Channel | None:
        """Find a single channel matching the given query. Takes the same arguments as `list`. If more than one channel is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Channel found or None.
        """
        ...

    def get(self, *, channel_id: str) -> Channel:
        """Get a Channel.

        Args:
            channel_id: The ID of the channel.

        Returns:
            The Channel.
        """
        ...

    def get_data(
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
        ...

    def get_data_as_arrow(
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
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        channel_ids: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        asset: Asset | str | None = None,
        assets: list[str | Asset] | None = None,
        run: Run | str | None = None,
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
        ...

    def unarchive(self, channels: list[str | Channel]) -> None:
        """Batch unarchive channels by setting active to true.

        Args:
            channels: List of channel IDs or Channel objects to unarchive. If a Channel
                has no id set, raises ValueError.
        """
        ...

    def update(self, channel: str | Channel, update: ChannelUpdate | dict) -> Channel:
        """Update a Channel.

        Args:
            channel: The Channel or channel ID to update.
            update: Updates to apply to the Channel. See ChannelUpdate for the updatable fields
                (description, unit, metadata, and archived status).

        Returns:
            The updated Channel.
        """
        ...

class DataExportAPI:
    """Sync counterpart to `DataExportAPIAsync`.

    High-level API for exporting data from Sift.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the DataExportAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def export(
        self,
        *,
        output_format: ExportOutputFormat,
        runs: list[str | Run] | None = None,
        assets: list[str | Asset] | None = None,
        start_time: datetime | None = None,
        stop_time: datetime | None = None,
        channels: list[str | Channel] | None = None,
        calculated_channels: list[CalculatedChannel | CalculatedChannelCreate | dict] | None = None,
        simplify_channel_names: bool = False,
        combine_runs: bool = False,
        split_export_by_asset: bool = False,
        split_export_by_run: bool = False,
    ) -> Job:
        """Export data from Sift.

        Initiates an export on the server and returns a Job handle. Use
        ``job.wait_and_download()`` to poll for completion and download the files.

        There are three ways to scope the export, determined by which arguments
        are provided:

        1. **By runs** — provide ``runs``. The ``start_time``/``stop_time`` are
           optional (if omitted, the full time range of each run is used). If no
           ``channels`` or ``calculated_channels`` are provided, all channels
           from the runs' assets are included.

        2. **By assets** — provide ``assets``. Both ``start_time`` and
           ``stop_time`` are **required**. If no ``channels`` or
           ``calculated_channels`` are provided, all channels from the assets
           are included.

        3. **By time range only** — provide ``start_time`` and ``stop_time``
           without ``runs`` or ``assets``. At least one of ``channels`` or
           ``calculated_channels`` **must** be provided to scope the data.

        You cannot provide both ``runs`` and ``assets`` at the same time.

        Args:
            output_format: The file format for the export (CSV, Parquet, or Sun/WinPlot).
            runs: One or more Run objects or run IDs to export data from.
            assets: One or more Asset objects or asset IDs to export data from.
            start_time: Start of the time range to export. Required when using
                assets or time-range-only mode; optional when using runs.
            stop_time: End of the time range to export. Required when using
                assets or time-range-only mode; optional when using runs.
            channels: Channel objects or channel IDs to include. If omitted and
                runs or assets are provided, all channels are exported. Required
                (along with ``calculated_channels``) in time-range-only mode.
            calculated_channels: Calculated channels to include in the export.
                Accepts existing CalculatedChannel objects,
                CalculatedChannelCreate definitions, or dictionaries that
                will be converted to CalculatedChannelCreate via model_validate.
            simplify_channel_names: Remove text preceding last period in channel
                names, only if the resulting simplified name is unique.
            combine_runs: Identical channels within the same asset across
                multiple runs will be combined into a single column.
            split_export_by_asset: Split each asset into a separate file, with
                asset name removed from channel name display.
            split_export_by_run: Split each run into a separate file, with run
                name removed from channel name display.

        Returns:
            A Job handle for the pending export.
        """
        ...

class DataImportAPI:
    """Sync counterpart to `DataImportAPIAsync`.

    High-level API for importing data into Sift.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the DataImportAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def detect_config(
        self,
        file_path: str | Path,
        data_type: DataTypeKey | None = None,
        time_format: TimeFormat | None = None,
        *,
        relative_start_time: pd.Timestamp | datetime | str | None = None,
    ) -> ImportConfig:
        """Auto-detect import configuration from a file.

        Returns the detected configuration, inferring the file format from the
        extension when ``data_type`` is not provided. CSV and Parquet are
        detected by sending a sample of the file to the server's DetectConfig
        endpoint; TDMS, HDF5, ULog, and MCAP are detected locally on the
        client.

        CSV, Parquet, HDF5, TDMS, ULog, and MCAP files are supported for
        auto-detection. Chapter 10 files have nothing to detect: pass a
        ``Ch10ImportConfig`` to ``import_from_path``, or omit ``config``
        there to use the defaults.

        For CSV files, the server scans the first two rows for an optional
        JSON metadata row. Row 1 is checked first; row 2 is checked only
        if row 1 is not valid metadata. A row qualifies as metadata when
        every cell contains valid JSON that describes either a time column
        or a data column. When present, ``first_data_row`` in the returned
        config is set to the row after the metadata row.

        Each data column cell is a JSON ``ChannelConfig``::

            {"name": "speed", "units": "m/s", "dataType": "CHANNEL_DATA_TYPE_DOUBLE"}

        The time column cell is a JSON ``CsvTimeColumn``::

            {"format": "TIME_FORMAT_ABSOLUTE_RFC3339"}

        Enum type definitions and bit field elements can also be specified
        in the metadata row; they are applied server-side during import
        but are not included in the returned config.

        For ULog files, ``data`` lists the channels pyulog decodes from the
        file. When imported, a non-empty ``data`` list restricts the import
        to exactly those channels; the import fails if a listed channel is
        not in the file. Clear ``data`` to import every channel.

        For MCAP files, ``data`` lists one channel per flattened field of each
        supported topic, without decoding messages. A variable-cardinality
        field is one entry; ``complex_types_import_mode`` on the config decides
        whether it imports as Arrow IPC bytes, a JSON string under
        ``<name>.json``, both, or neither. The same non-empty ``data``
        semantics as ULog apply. Topics that cannot be decoded are skipped with
        a warning; importing such a file fails unless
        ``McapParseErrorPolicy.IGNORE_ERROR`` is set.

        For file types with multiple supported layouts (Parquet, HDF5),
        ``data_type`` must be specified explicitly.

        Args:
            file_path: Path to the file to analyze.
            data_type: Explicit data type key. Required for formats with
                multiple supported layouts (Parquet, HDF5) where the file
                extension alone is ambiguous.
            time_format: Time format override for CSV, Parquet, HDF5, and TDMS.
                Ignored for ULog and MCAP. When omitted, CSV, Parquet, and
                HDF5 use the detected format if available, otherwise
                ``TimeFormat.ABSOLUTE_UNIX_NANOSECONDS``. TDMS keeps its
                detected/default time handling.
            relative_start_time: Start time for a relative time format.
                A string is parsed with ``pd.Timestamp``; a string or
                ``pd.Timestamp`` keeps nanosecond precision.
                For ULog, this is the log start time and takes precedence
                over the log's GPS fix. For MCAP, set it only for logs whose
                ``log_time`` is not on the Unix epoch; ``log_time`` is then
                read as nanoseconds elapsed from this time. For other
                formats, it is required with a relative time format and
                ignored with a warning otherwise.

        Returns:
            The detected import config.

        Raises:
            FileNotFoundError: If the file does not exist.
            ValueError: If the file extension is unsupported, no supported
                configuration could be detected, ``data_type`` was
                omitted for a file format that requires a variant, or the
                file is Chapter 10.
        """
        ...

    def find(self, **kwargs) -> DataImport | None:
        """Find a single data import matching the given query. Takes the same arguments as
        `list_`. If more than one data import is found, raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The DataImport found or None.
        """
        ...

    def get(self, data_import_id: str) -> DataImport:
        """Get a data import by ID.

        The ``data_import_id`` is available on the job returned by
        ``import_from_path`` via ``job.job_details.data_import_id``.
        For a more ergonomic approach, use ``job.get_data_import()``
        which calls this method internally.

        Args:
            data_import_id: The ID of the data import.

        Returns:
            The DataImport.
        """
        ...

    def get_run(self, data_import_id: str) -> Run:
        """Get the run associated with a data import.

        The ``data_import_id`` is available on the job returned by
        ``import_from_path`` via ``job.job_details.data_import_id``.
        For a more ergonomic approach, use ``job.get_import_run()``
        which calls this method internally, or ``job.get_data_import()``
        followed by the import's ``run_id``.

        Args:
            data_import_id: The ID of the data import.

        Returns:
            The Run created by or associated with the import.

        Raises:
            ValueError: If the data import has no associated run.
        """
        ...

    def import_from_path(
        self,
        file_path: str | Path | Sequence[str | Path],
        *,
        asset: Asset | str | None = None,
        config: ImportConfig | Mapping[str | Path, ImportConfig] | None = None,
        data_type: DataTypeKey | None = None,
        time_format: TimeFormat | None = None,
        relative_start_time: pd.Timestamp | datetime | str | None = None,
        run: Run | str | None = None,
        run_name: str | None = None,
        show_progress: bool | None = None,
        leave_run_open: bool = False,
        compression: Literal["gzip"] | None = None,
    ) -> Job:
        """Import data from a local file, or from a list of files.

        Creates a data import on the server, uploads the file, and returns
        a ``Job`` handle after uploading the file. The import processes
        server-side and typically completes shortly after upload. Use
        ``job.wait_until_complete()`` only if you need to confirm
        completion before proceeding.

        If you have more than one file for the same run, pass the paths in
        one call. The client packs them into one zip and imports them
        together into one asset and one run. Each file is detected on its
        own, unless you pass a config for that path. ``data_type`` applies
        only to detected files whose extension does not name a format, such
        as Parquet and HDF5. Use ``leave_run_open`` when more files are
        still coming, then call ``Run.stop`` after the last import. A
        finished import stops its run unless that flag is set.

        When ``config`` is omitted the file format is auto-detected via
        ``detect_config`` (CSV, Parquet, HDF5, TDMS, ULog, and MCAP).
        A Chapter 10 (``.ch10`` or ``.c10``) file has nothing to detect, so it
        uses a default ``Ch10ImportConfig``.
        When ``asset`` is provided it overrides the config value;
        otherwise the config's ``asset_name`` is used.
        If neither ``run`` nor ``run_name`` is provided (and none is
        set on the config), ``run_name`` defaults to the filename.

        For files with ``ChannelDataType.BIT_FIELD`` columns, each value
        must be raw bytes, a string of 0s and 1s, or URL-safe base64.
        Integers aren't supported. Before uploading, this method checks CSV
        and Parquet bit field columns. A Parquet column must be a binary or
        string type, and a sample of string values must parse.

        Examples:
            Import a CSV file with auto-detected config:

                job = client.data_import.import_from_path(
                    "data.csv",
                    asset=my_asset,
                )

            Auto-detect config, inspect and patch before importing:

                config = client.data_import.detect_config("data.csv")

                # Fix a column data type
                config["temperature"].data_type = ChannelDataType.FLOAT

                # Remove an unwanted column
                config.data_columns = [
                    dc for dc in config.data_columns if dc.name != "internal_id"
                ]

                job = client.data_import.import_from_path(
                    "data.csv",
                    asset=my_asset,
                    config=config,
                )

            Set a config for one file in a list, and detect the other:

                paths = ["part-1.csv", "part-2.csv"]
                configs = {path: client.data_import.detect_config(path) for path in paths}
                configs["part-1.csv"]["temperature"].data_type = ChannelDataType.FLOAT

                job = client.data_import.import_from_path(
                    paths,
                    asset=my_asset,
                    config=configs,
                )

        Args:
            file_path: Path to the local file to import, or a list of paths
                for one run. Pass every file in one call when they belong
                together. Two or more paths are one zip. Each archive member
                is the file's name, so the names must be distinct. A list of
                one path imports that file directly.
            asset: Asset object or asset name to import data into. Optional
                when ``config`` already has ``asset_name`` set. Required for
                a list of paths.
            config: Import configuration for one file, or a mapping of path
                to configuration. A mapping key is a path from ``file_path``
                or that file's name. A file with no entry is detected. A key
                that matches no file raises ``ValueError``. One config applies
                to a single path. When a file's config is provided,
                ``data_type`` is ignored for that file. If omitted, the config
                is auto-detected via ``detect_config`` (for ULog and MCAP the
                detected channel list is dropped so every channel in the file
                is imported). You can call ``detect_config`` yourself to
                inspect and modify the config before passing it here.
            data_type: Explicit data type key. Required for formats with
                multiple supported layouts (Parquet, HDF5) where the file
                extension alone is ambiguous. Only used when ``config`` is
                not provided.
            time_format: Time format override for CSV, Parquet, HDF5, and TDMS.
                Ignored for ULog, MCAP, and Chapter 10. When omitted, CSV,
                Parquet, and HDF5 use the detected format if available,
                otherwise ``TimeFormat.ABSOLUTE_UNIX_NANOSECONDS``. TDMS keeps
                its detected/default time handling. Only used when ``config``
                is not provided.
            relative_start_time: Start time for a relative time format.
                A string is parsed with ``pd.Timestamp``; a string or
                ``pd.Timestamp`` keeps nanosecond precision.
                For ULog, this is the log start time and takes precedence
                over the log's GPS fix. For MCAP, set it only for logs whose
                ``log_time`` is not on the Unix epoch; ``log_time`` is then
                read as nanoseconds elapsed from this time. Ignored for
                Chapter 10. For other formats, it is required with a
                relative time format and ignored with a warning otherwise.
                Only used when ``config`` is not provided.
            run: ``Run`` object or run ID string to import into an existing
                run. Mutually exclusive with ``run_name``. Not supported for
                Chapter 10.
            run_name: Name for a new run. Defaults to the filename if
                neither ``run`` nor ``run_name`` is set. For a list of paths,
                the default is the first file's name.
            show_progress: Display progress bars for gzip compression and upload.
                Defaults to True for sync, False for async.
            leave_run_open: If true, the import does not mark its run stopped,
                so run-stop automations do not fire. Set this when more data
                is coming to the run, then call ``Run.stop`` after the last
                import. Ignored when the import has no run. Defaults to false,
                which stops the run when the import finishes.
            compression: Use ``"gzip"`` to upload a temporary compressed copy.
                Off by default. Ignored for ZIP files and multi-file imports.

        Returns:
            A ``Job`` handle for the pending import. Call
            ``job.get_data_import()`` on it for the import's status, error
            message, and warnings, which are not on the job.

        Raises:
            FileNotFoundError: If the file does not exist.
            ValueError: If a ``BIT_FIELD`` column's values aren't in a format
                the import service reads, such as integers. Also if a list of
                paths is empty, contains duplicate file names, or omits
                ``asset``. Also if one config is passed with two or more
                paths, or a config mapping names a path that is not in the
                list. Also if a list of paths includes a Chapter 10 file, or
                ``run`` is set for one, or ``compression`` is unsupported.
        """
        ...

    def list_(
        self,
        *,
        data_import_ids: list[str] | None = None,
        source_url: str | None = None,
        source_url_contains: str | None = None,
        status: DataImportStatus | None = None,
        runs: list[Run | str] | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[DataImport]:
        """List data imports with optional filtering.

        The server only supports filtering on ``data_import_id``,
        ``source_url``, ``status``, and ``run_id``, and only supports
        ordering by ``created_date`` and ``modified_date``.

        Args:
            data_import_ids: Filter to data imports with any of these IDs.
            source_url: Filter to data imports with exactly this source url.
            source_url_contains: Filter to data imports whose source url
                contains this substring.
            status: Filter to data imports with this status.
            runs: Filter to data imports that ingested into any of these Runs
                or run IDs.
            filter_query: Explicit CEL query to filter data imports.
            order_by: Field and direction to order results by, e.g.
                ``"created_date desc"``. Defaults to oldest-first by
                ``created_date``.
            limit: Maximum number of data imports to return. If None, returns
                all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of DataImport objects that match the filter criteria.
        """
        ...

class FileAttachmentsAPI:
    """Sync counterpart to `FileAttachmentsAPIAsync`.

    High-level API for interacting with file attachments (remote files).

    This class provides a Pythonic interface for managing file attachments
    on Sift entities like runs, assets, and test reports.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the FileAttachmentsAPIAsync.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def delete(
        self, *, file_attachments: list[FileAttachment | str] | FileAttachment | str
    ) -> None:
        """Batch delete multiple file attachments.

        Args:
            file_attachments: List of FileAttachments or the IDs of the file attachments to delete (up to 1000).
        """
        ...

    def download(self, *, file_attachment: FileAttachment | str, output_path: str | Path) -> None:
        """Download a file attachment to a local path.

        Args:
            file_attachment: The FileAttachment or the ID of the file attachment to download.
            output_path: The path to download the file attachment to.
        """
        ...

    def get(self, *, file_attachment_id: str) -> FileAttachment:
        """Get a file attachment by ID.

        Args:
            file_attachment_id: The ID of the file attachment to retrieve.

        Returns:
            The FileAttachment.
        """
        ...

    def get_download_url(self, *, file_attachment: FileAttachment | str) -> str:
        """Get a download URL for a file attachment.

        Args:
            file_attachment: The FileAttachment or the ID of the file attachment.

        Returns:
            The download URL for the file attachment.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        remote_file_ids: list[str] | None = None,
        entities: list[Run | Asset | TestReport | TestStep] | None = None,
        entity_type: RemoteFileEntityType | None = None,
        entity_ids: list[str] | None = None,
        description_contains: str | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[FileAttachment]:
        """List file attachments with optional filtering.

        Args:
            name: Exact name of the file attachment.
            names: List of file attachment names to filter by.
            name_contains: Partial name of the file attachment.
            name_regex: Regular expression to filter file attachments by name.
            remote_file_ids: Filter to file attachments with any of these IDs.
            entities: Filter to file attachments associated with these entities.
            entity_type: Filter to file attachments associated with this entity type.
            entity_ids: Filter to file attachments associated with these entity IDs.
            description_contains: Partial description of the file attachment.
            filter_query: Explicit CEL query to filter file attachments.
            order_by: Field and direction to order results by. Note: Not supported by the backend, but it is here for API consistency.
            limit: Maximum number of file attachments to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of FileAttachment objects that match the filter criteria.
        """
        ...

    def update(self, *, file_attachment: FileAttachmentUpdate | dict) -> FileAttachment:
        """Update a file attachment.

        Args:
            file_attachment: The FileAttachmentUpdate with fields to update.

        Returns:
            The updated FileAttachment.
        """
        ...

    def upload(
        self,
        *,
        path: str | Path,
        entity: Asset | Run | TestReport | TestStep,
        metadata: dict[str, Any] | None = None,
        description: str | None = None,
        organization_id: str | None = None,
    ) -> FileAttachment:
        """Upload a file attachment to a remote file.

        Args:
            path: The path to the file to upload.
            entity: The entity that the file is attached to.
            metadata: Optional metadata for the file (e.g., video/image metadata).
            description: Optional description of the file.
            organization_id: Optional organization ID.

        Returns:
            The uploaded FileAttachment.
        """
        ...

class JobsAPI:
    """Sync counterpart to `JobsAPIAsync`.

    High-level API for interacting with jobs.

    This class provides a Pythonic interface for managing jobs in Sift.
    Jobs represent long-running operations like data imports, rule evaluations, and data exports.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the JobsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def cancel(self, job: Job | str) -> None:
        """Cancel a job.

        If the job hasn't started yet, it will be cancelled immediately.
        Jobs that are already finished, failed, or cancelled are not affected.

        Args:
            job: The Job or ID of the job to cancel.
        """
        ...

    def get(self, job_id: str) -> Job:
        """Get a job by ID.

        Args:
            job_id: The ID of the job to retrieve.

        Returns:
            The Job object.
        """
        ...

    def list_(
        self,
        *,
        job_ids: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by_user_id: str | None = None,
        modified_by_user_id: str | None = None,
        job_type: JobType | None = None,
        job_status: JobStatus | None = None,
        started_date_after: datetime | None = None,
        started_date_before: datetime | None = None,
        completed_date_after: datetime | None = None,
        completed_date_before: datetime | None = None,
        organization_id: str | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Job]:
        """List jobs with optional filtering.

        Args:
            job_ids: Filter to jobs with any of these IDs.
            created_after: Filter to jobs created after this datetime.
            created_before: Filter to jobs created before this datetime.
            modified_after: Filter to jobs modified after this datetime.
            modified_before: Filter to jobs modified before this datetime.
            created_by_user_id: Filter to jobs created by this user ID.
            modified_by_user_id: Filter to jobs last modified by this user ID.
            job_type: Filter to jobs with this type.
            job_status: Filter to jobs with this status.
            started_date_after: Filter to jobs started after this datetime.
            started_date_before: Filter to jobs started before this datetime.
            completed_date_after: Filter to jobs completed after this datetime.
            completed_date_before: Filter to jobs completed before this datetime.
            organization_id: Organization ID. Required if your user belongs to multiple organizations.
            filter_query: Explicit CEL query to filter jobs. If provided, other filter arguments are ignored.
            order_by: Field and direction to order results by.
            limit: Maximum number of jobs to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Job objects that match the filter criteria.
        """
        ...

    def retry(self, job: Job | str) -> Job:
        """Retry a failed job.

        Jobs that are finished, in progress, or in the process of being cancelled are not affected.

        Args:
            job: The Job or ID of the job to retry.

        Returns:
            The updated Job object.
        """
        ...

    def wait_and_download(
        self,
        job: Job | str,
        *,
        polling_interval_secs: int = 5,
        timeout_secs: int | None = None,
        output_dir: str | Path | None = None,
        extract: bool = True,
        show_progress: bool | None = None,
    ) -> list[Path]:
        """Wait for a job to complete and download the result files.

        Polls the job status at the given interval until the job is FINISHED,
        FAILED, or CANCELLED, then downloads the result files.

        Args:
            job: The Job or job ID to wait for.
            polling_interval_secs: Seconds between status polls. Defaults to 5.
            timeout_secs: Maximum seconds to wait. If None, polls indefinitely.
            output_dir: Directory to save the downloaded files. If omitted, a
                temporary directory is created automatically.
            extract: If True (default) and the downloaded file is a zip,
                extract it and delete the archive, returning paths to the
                extracted files. Non-zip files are returned as-is regardless
                of this flag.
            show_progress: If True, display an animated progress spinner
                while waiting and a download progress bar. Defaults to True
                for sync, False for async. Use ``sift_client.config.show_progress = False``
                to disable globally for sync.

        Returns:
            List of paths to the downloaded/extracted files.

        Raises:
            RuntimeError: If the job fails, is cancelled, has no status, or has a
                status that this client does not know.
            TimeoutError: If the job does not complete within timeout_secs.
        """
        ...

    def wait_until_complete(
        self,
        job: Job | str,
        *,
        polling_interval_secs: int = 5,
        timeout_secs: int | None = None,
        show_progress: bool | None = None,
    ) -> Job:
        """Wait until the job is complete or the timeout is reached.

        Polls the job status at the given interval until the job is FINISHED,
        FAILED, or CANCELLED, returning the completed Job

        Args:
            job: The Job or job_id to wait for.
            polling_interval_secs: Seconds between status polls. Defaults to 5s.
            timeout_secs: Maximum seconds to wait. If None, polls indefinitely.
                Defaults to None (indefinite).
            show_progress: If True, display an animated progress spinner alongside
                the job status while polling. Defaults to True for sync, False
                for async. Use ``sift_client.config.show_progress = False`` to disable
                globally for sync.

        Returns:
            The Job in the completed state.

        Raises:
            TimeoutError: If the job does not complete within ``timeout_secs``.
            RuntimeError: If the job has no status, or a status that this client does
                not know.
        """
        ...

class PingAPI:
    """Sync counterpart to `PingAPIAsync`.

    High-level API for performing health checks.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the AssetsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def ping(self) -> str:
        """Send a ping request to the server.

        Returns:
            The response from the server.
        """
        ...

class PrincipalAttributeAssignmentsAPI:
    """Sync counterpart to `PrincipalAttributeAssignmentsAPIAsync`.

    High-level API for principal attribute assignments.

    Accessed as a nested resource via
    ``client.access_control.principal_attributes.assignments``.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the PrincipalAttributeAssignmentsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(
        self,
        assignments: list[str | PrincipalAttributeAssignment],
        *,
        principal_type: PrincipalType,
    ) -> None:
        """Batch archive assignments of the given principal type.

        Args:
            assignments: The assignments or assignment IDs to archive.
            principal_type: The kind of principal the assignments apply to.
        """
        ...

    def create(
        self,
        key: str | PrincipalAttributeKey,
        principals: list[PrincipalRef | User | str],
        *,
        value: PrincipalAttributeValueLike,
    ) -> list[PrincipalAttributeAssignment]:
        """Assign a key's value to principals.

        Args:
            key: The key or key ID to assign. Its ``value_type`` determines how ``value`` is interpreted.
            principals: Principals to assign to. Pass ``PrincipalRef.user(...)`` /
                ``PrincipalRef.user_group(...)`` references, ``User`` objects, or user
                email addresses (resolved to user IDs automatically). Bare IDs are
                rejected because they do not say which kind of principal they refer to.
            value: For ``SET_OF_ENUM``, a list of enum values (or their IDs) that becomes the
                full set on each principal; for ``ENUM``, a single enum value; for ``BOOLEAN``,
                a bool; for ``NUMBER``, an int.

        Returns:
            The created assignments, one per enum value per principal for
            ``SET_OF_ENUM`` keys. Order is not guaranteed to match the input order.
        """
        ...

    def get(
        self, *, assignment_id: str, principal_type: PrincipalType
    ) -> PrincipalAttributeAssignment:
        """Get a single assignment by ID and principal type.

        Args:
            assignment_id: The ID of the assignment.
            principal_type: The kind of principal the assignment applies to.

        Returns:
            The assignment.
        """
        ...

    def list_(
        self,
        *,
        key: str | PrincipalAttributeKey | None = None,
        principal: PrincipalRef | User | str | None = None,
        principal_type: PrincipalType | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        created_by: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[PrincipalAttributeAssignment]:
        """List principal attribute assignments.

        For ``SET_OF_ENUM`` keys, each enum value is returned as its own assignment.

        Args:
            key: Filter to assignments of this key.
            principal: Filter to assignments for this principal. Pass a ``PrincipalRef``,
                a ``User`` object, or a user email address.
            principal_type: The kind of principal to list assignments for when
                ``principal`` is not given. Defaults to ``USER``. When ``principal`` is
                given, its own type is used and this must match it if set.
            created_after: Filter to assignments created after this datetime.
            created_before: Filter to assignments created before this datetime.
            created_by: Filter to assignments created by this user ID.
            include_archived: If True, include archived assignments.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of assignments to return.
            page_size: Results to fetch per request.

        Returns:
            The matching assignments.

        Raises:
            ValueError: If ``principal_type`` conflicts with the type of ``principal``.
        """
        ...

    def unarchive(
        self,
        assignments: list[str | PrincipalAttributeAssignment],
        *,
        principal_type: PrincipalType,
    ) -> None:
        """Batch unarchive assignments of the given principal type.

        Args:
            assignments: The assignments or assignment IDs to unarchive.
            principal_type: The kind of principal the assignments apply to.
        """
        ...

class PrincipalAttributeEnumValuesAPI:
    """Sync counterpart to `PrincipalAttributeEnumValuesAPIAsync`.

    High-level API for the enum values defined on principal attribute keys.

    Accessed as a nested resource via
    ``client.access_control.principal_attributes.enum_values``.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the PrincipalAttributeEnumValuesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(
        self,
        enum_value: str | PrincipalAttributeEnumValue,
        *,
        replacement: str | PrincipalAttributeEnumValue | None = None,
    ) -> int:
        """Archive an enum value, migrating existing assignments to a replacement.

        Args:
            enum_value: The enum value or enum value ID to archive.
            replacement: Optional enum value or enum value ID that existing
                assignments are migrated to.

        Returns:
            The number of assignments migrated.
        """
        ...

    def create(
        self, key: str | PrincipalAttributeKey, display_name: str, *, description: str = ""
    ) -> PrincipalAttributeEnumValue:
        """Create a single enum value for a key.

        Args:
            key: The key or key ID the enum value belongs to.
            display_name: The human-readable name of the enum value.
            description: Optional description.

        Returns:
            The created enum value.
        """
        ...

    def get_or_create(
        self, key: str | PrincipalAttributeKey, names: list[str]
    ) -> list[PrincipalAttributeEnumValue]:
        """Get enum values for a key by name, creating any that don't exist.

        Args:
            key: The key or key ID the enum values belong to.
            names: Display names of the enum values to get or create.

        Returns:
            The enum values, in the same order as ``names``.
        """
        ...

    def list_(
        self,
        key: str | PrincipalAttributeKey,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: str | None = None,
        modified_by: str | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[PrincipalAttributeEnumValue]:
        """List the enum values defined for a key.

        Args:
            key: The key or key ID to list enum values for.
            name: Exact display name of the enum value.
            names: Display names to filter by.
            name_contains: Substring match on the display name.
            name_regex: Regex match on the display name.
            created_after: Filter to enum values created after this datetime.
            created_before: Filter to enum values created before this datetime.
            modified_after: Filter to enum values modified after this datetime.
            modified_before: Filter to enum values modified before this datetime.
            created_by: Filter to enum values created by this user ID.
            modified_by: Filter to enum values last modified by this user ID.
            description_contains: Substring match on the description.
            include_archived: If True, include archived enum values.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of enum values to return.
            page_size: Results to fetch per request.

        Returns:
            The matching enum values.
        """
        ...

    def unarchive(
        self, enum_value: str | PrincipalAttributeEnumValue
    ) -> PrincipalAttributeEnumValue:
        """Unarchive an enum value.

        Args:
            enum_value: The enum value or enum value ID to unarchive.

        Returns:
            The unarchived enum value.
        """
        ...

class PrincipalAttributeKeysAPI:
    """Sync counterpart to `PrincipalAttributeKeysAPIAsync`.

    High-level API for principal attribute keys.

    Accessed as a nested resource via ``client.access_control.principal_attributes.keys``.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the PrincipalAttributeKeysAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, key: str | PrincipalAttributeKey) -> PrincipalAttributeKey:
        """Archive a key. Cascades to its enum values and assignments.

        Args:
            key: The key or key ID to archive.

        Returns:
            The archived key.
        """
        ...

    def check_archive_impact(self, key: str | PrincipalAttributeKey) -> int:
        """Check how many assignments archiving a key would affect.

        Counts both user and user-group assignments.

        Args:
            key: The key or key ID to check.

        Returns:
            The number of active assignments archiving this key would affect.
        """
        ...

    def create(
        self, display_name: str, value_type: PrincipalAttributeValueType, *, description: str = ""
    ) -> PrincipalAttributeKey:
        """Create a principal attribute key.

        Args:
            display_name: The human-readable name of the key.
            value_type: The value type of the key.
            description: Optional description.

        Returns:
            The created key.
        """
        ...

    def find(self, **kwargs) -> PrincipalAttributeKey | None:
        """Find a single key matching the query. Takes the same arguments as `list_`.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The key found, or None if no key matches.

        Raises:
            ValueError: If more than one key matches.
        """
        ...

    def get(self, *, key_id: str) -> PrincipalAttributeKey:
        """Get a principal attribute key by ID.

        Args:
            key_id: The ID of the key.

        Returns:
            The key.
        """
        ...

    def get_or_create(
        self, display_name: str, value_type: PrincipalAttributeValueType, *, description: str = ""
    ) -> PrincipalAttributeKey:
        """Get a key by display name, creating it if it does not exist.

        Args:
            display_name: The human-readable name of the key.
            value_type: The value type used if the key is created.
            description: Optional description used if the key is created.

        Returns:
            The existing or newly created key.

        Note:
            Display names are not guaranteed unique. If multiple keys share the display
            name, the first active match is returned.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        value_type: PrincipalAttributeValueType | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: str | None = None,
        modified_by: str | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[PrincipalAttributeKey]:
        """List principal attribute keys with optional filtering.

        Args:
            name: Exact display name of the key.
            names: Display names to filter by.
            name_contains: Substring match on the display name.
            name_regex: Regex match on the display name.
            value_type: Filter to keys of this value type.
            created_after: Filter to keys created after this datetime.
            created_before: Filter to keys created before this datetime.
            modified_after: Filter to keys modified after this datetime.
            modified_before: Filter to keys modified before this datetime.
            created_by: Filter to keys created by this user ID.
            modified_by: Filter to keys last modified by this user ID.
            description_contains: Substring match on the description.
            include_archived: If True, include archived keys.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of keys to return.
            page_size: Results to fetch per request.

        Returns:
            The matching keys.
        """
        ...

    def unarchive(self, key: str | PrincipalAttributeKey) -> PrincipalAttributeKey:
        """Unarchive a key. Does not restore its cascaded enum values or assignments.

        Args:
            key: The key or key ID to unarchive.

        Returns:
            The unarchived key.
        """
        ...

    def update(
        self, key: str | PrincipalAttributeKey, update: PrincipalAttributeKeyUpdate | dict
    ) -> PrincipalAttributeKey:
        """Update a key.

        Args:
            key: The key or key ID to update.
            update: Updates to apply to the key.

        Returns:
            The updated key.
        """
        ...

class PrincipalAttributesAPI:
    """Sync counterpart to `PrincipalAttributesAPIAsync`.

    High-level API for principal attributes.

    Principal attributes describe the users or groups an access decision applies to.
    A principal is the "who" in an access decision, such as a user or user group.

    Create or fetch an attribute key via `keys`, define enum values via `enum_values`
    when the key uses them, then assign a value to principals via `assignments`. Pass
    ``User`` objects, ``PrincipalRef`` references, or user email addresses; use
    ``PrincipalRef.user_group(...)`` for user groups.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the PrincipalAttributesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    @property
    def assignments(self) -> PrincipalAttributeAssignmentsAPI:
        """Nested PrincipalAttributeAssignmentsAPI for making synchronous requests."""
        ...
    @property
    def enum_values(self) -> PrincipalAttributeEnumValuesAPI:
        """Nested PrincipalAttributeEnumValuesAPI for making synchronous requests."""
        ...
    @property
    def keys(self) -> PrincipalAttributeKeysAPI:
        """Nested PrincipalAttributeKeysAPI for making synchronous requests."""
        ...

class ReportTemplatesAPI:
    """Sync counterpart to `ReportTemplatesAPIAsync`.

    High-level API for interacting with report templates.

    Accessed as a nested resource of the Reports API via `client.reports.templates`.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ReportTemplatesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, *, report_template: ReportTemplate | str) -> ReportTemplate:
        """Archive a report template."""
        ...

    def create(self, create: ReportTemplateCreate | dict) -> ReportTemplate:
        """Create a new report template.

        Args:
            create: A ReportTemplateCreate object or a dictionary with configuration for
                the new report template.

        Returns:
            The created ReportTemplate.
        """
        ...

    def find(self, **kwargs) -> ReportTemplate | None:
        """Find a single report template matching the given query. Takes the same arguments as `list`.
        If more than one report template is found, raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list`.

        Returns:
            The ReportTemplate found or None.
        """
        ...

    def get(
        self,
        *,
        report_template_id: str | None = None,
        client_key: str | None = None,
        organization_id: str | None = None,
    ) -> ReportTemplate:
        """Get a ReportTemplate.

        Args:
            report_template_id: The ID of the report template.
            client_key: The client key of the report template.
            organization_id: The organization ID. Only required when getting by
                client_key and the user belongs to multiple organizations.

        Returns:
            The ReportTemplate.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        names: list[str] | None = None,
        report_template_ids: list[str] | None = None,
        client_keys: list[str] | None = None,
        organization_id: str | None = None,
        metadata: dict[str, str | float | bool] | None = None,
        tag_names: list[str] | list[Tag] | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[ReportTemplate]:
        """List report templates with optional filtering.

        The report template service only supports filtering on the fields below;
        time and user based filters are not available for this resource.

        Args:
            name: Exact name of the report template.
            name_contains: Partial name of the report template.
            name_regex: Regular expression string to filter report templates by name.
            names: List of report template names to filter by.
            report_template_ids: List of report template IDs to filter by.
            client_keys: List of report template client keys to filter by.
            organization_id: Organization ID to filter by.
            metadata: Metadata to filter by.
            tag_names: List of tags or tag names to filter by.
            include_archived: Whether to include archived report templates.
            filter_query: Explicit CEL query to filter report templates.
            order_by: How to order the retrieved report templates.
            limit: How many report templates to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of ReportTemplates that matches the filter.
        """
        ...

    def unarchive(self, *, report_template: ReportTemplate | str) -> ReportTemplate:
        """Unarchive a report template."""
        ...

    def update(
        self, report_template: ReportTemplate | str, update: ReportTemplateUpdate | dict
    ) -> ReportTemplate:
        """Update a report template.

        Args:
            report_template: The ReportTemplate or report template ID to update.
            update: The updates to apply.

        Returns:
            The updated ReportTemplate.
        """
        ...

class ReportsAPI:
    """Sync counterpart to `ReportsAPIAsync`.

    High-level API for interacting with reports.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ReportsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, *, report: str | Report) -> Report:
        """Archive a report."""
        ...

    def cancel(self, *, report: str | Report) -> None:
        """Cancel a report.

        Args:
            report: The Report or report ID to cancel.
        """
        ...

    def create_from_applicable_rules(
        self,
        *,
        run: Run | str | None = None,
        organization_id: str | None = None,
        name: str | None = None,
        start_time: datetime | None = None,
        end_time: datetime | None = None,
    ) -> Job | None:
        """Create a new report from applicable rules based on a run.
        If you want to evaluate against assets, use the rules client instead since no report is created in that case.

        Args:
            run: The run or run ID to associate with the report.
            organization_id: The organization ID.
            name: Optional name for the report.
            start_time: Start of the time range to evaluate rules over. Ignored unless end_time
                is also set and a run is provided.
            end_time: End of the time range to evaluate rules over. Ignored unless start_time
                is also set and a run is provided.

        Returns:
            The Job for the pending report, or None if no report was created.
        """
        ...

    def create_from_rule_versions(
        self,
        *,
        name: str,
        run: Run | str | None = None,
        organization_id: str | None = None,
        rule_versions: list[RuleVersion] | list[str],
    ) -> Job | None:
        """Create a new report from rule versions.

        Args:
            name: The name of the report.
            run: The run or run ID to associate with the report.
            organization_id: The organization ID.
            rule_versions: List of RuleVersions or rule_version IDs to include in the report.

        Returns:
            The Job for the pending report, or None if no report was created.
        """
        ...

    def create_from_rules(
        self,
        *,
        name: str,
        run: Run | str | None = None,
        organization_id: str | None = None,
        rules: list[Rule] | list[str],
        start_time: datetime | None = None,
        end_time: datetime | None = None,
    ) -> Job | None:
        """Create a new report from rules.

        Args:
            name: The name of the report.
            run: The run or run ID to associate with the report.
            organization_id: The organization ID.
            rules: List of rules or rule IDs to include in the report.
            start_time: Start of the time range to evaluate rules over. Ignored unless end_time
                is also set and a run is provided.
            end_time: End of the time range to evaluate rules over. Ignored unless start_time
                is also set and a run is provided.

        Returns:
            The Job for the pending report, or None if no report was created.
        """
        ...

    def create_from_template(
        self,
        *,
        report_template: ReportTemplate | str,
        run: Run | str,
        organization_id: str | None = None,
        name: str | None = None,
    ) -> Job | None:
        """Create a new report from a report template.

        Args:
            report_template: The ReportTemplate or report template ID to use.
            run: The Run or run ID to associate with the report.
            organization_id: The organization ID.
            name: Optional name for the report.

        Returns:
            The Job for the pending report, or None if no report was created.
        """
        ...

    def find(self, **kwargs) -> Report | None:
        """Find a single report matching the given query. Takes the same arguments as `list`. If more than one report is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list`.

        Returns:
            The Report found or None.
        """
        ...

    def get(self, *, report_id: str) -> Report:
        """Get a Report.

        Args:
            report_id: The ID of the report.

        Returns:
            The Report.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        names: list[str] | None = None,
        description_contains: str | None = None,
        run: Run | str | None = None,
        organization_id: str | None = None,
        report_ids: list[str] | None = None,
        report_template_id: str | None = None,
        metadata: dict[str, str | float | bool] | None = None,
        tag_names: list[str] | list[Tag] | None = None,
        created_by: str | None = None,
        modified_by: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
    ) -> list[Report]:
        """List reports with optional filtering.

        Args:
            name: Exact name of the report.
            name_contains: Partial name of the report.
            name_regex: Regular expression string to filter reports by name.
            names: List of report names to filter by.
            description_contains: Partial description of the report.
            run: Run/run ID to filter by.
            organization_id: Organization ID to filter by.
            report_ids: List of report IDs to filter by.
            report_template_id: Report template ID to filter by.
            metadata: Metadata to filter by.
            tag_names: List of tags or tag names to filter by.
            created_by: The user ID of the creator of the reports.
            modified_by: The user ID of the last modifier of the reports.
            order_by: How to order the retrieved reports.
            limit: How many reports to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.
            include_archived: Whether to include archived reports.
            filter_query: Explicit CEL query to filter reports.
            created_after: Filter reports created after this datetime.
            created_before: Filter reports created before this datetime.
            modified_after: Filter reports modified after this datetime.
            modified_before: Filter reports modified before this datetime.

        Returns:
            A list of Reports that matches the filter.
        """
        ...

    def rerun(self, *, report: str | Report) -> Job:
        """Rerun a report.

        Args:
            report: The Report or report ID to rerun.

        Returns:
            The Job for the new pending report.
        """
        ...

    def unarchive(self, *, report: str | Report) -> Report:
        """Unarchive a report."""
        ...

    def update(self, report: str | Report, update: ReportUpdate | dict) -> Report:
        """Update a report.

        Args:
            report: The Report or report ID to update.
            update: The updates to apply.
        """
        ...

    def wait_until_complete(
        self,
        *,
        report: Report | str | None = None,
        job: Job | str | None = None,
        polling_interval_secs: int = 5,
        timeout_secs: int | None = None,
    ) -> Report:
        """Wait until the report is complete or the timeout is reached.

        Polls the report job status at the given interval until the job is FINISHED,
        FAILED, or CANCELLED, returning the completed Report.

        Either a report or job must be provided. The job must be a rule evaluation job.

        Args:
            report: The Report or report ID to wait for.
            job: The pending rule evaluation Job or job ID to wait for.
            polling_interval_secs: Seconds between status polls. Defaults to 5s.
            timeout_secs: Maximum seconds to wait. If None, polls indefinitely.
                Defaults to None (indefinite).

        Returns:
            The Report in the completed state.

        Raises:
            ValueError: If both or neither report and job are provided, or if
                job is not a rule evaluation job.
        """
        ...
    @property
    def templates(self) -> ReportTemplatesAPI:
        """Nested ReportTemplatesAPI for making synchronous requests."""
        ...

class ResourceAttributeAssignmentsAPI:
    """Sync counterpart to `ResourceAttributeAssignmentsAPIAsync`.

    High-level API for resource attribute assignments.

    Accessed as a nested resource via
    ``client.access_control.resource_attributes.assignments``.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ResourceAttributeAssignmentsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, assignments: list[str | ResourceAttributeAssignment]) -> None:
        """Batch archive assignments.

        Args:
            assignments: The assignments or assignment IDs to archive.
        """
        ...

    def create(
        self,
        key: str | ResourceAttributeKey,
        resources: list[ResourceAttributeEntity | Asset | Channel | Run],
        *,
        value: ResourceAttributeValueLike,
    ) -> list[ResourceAttributeAssignment]:
        """Assign a key's value to resources.

        Args:
            key: The key or key ID to assign. Its ``value_type`` determines how ``value`` is interpreted.
            resources: Resources to assign to. Pass ``Asset``, ``Channel``, or ``Run``
                objects, or ``ResourceAttributeEntity`` (via ``for_asset`` /
                ``for_channel`` / ``for_run``) when you only have a resource ID.
            value: For ``SET_OF_ENUM``, a list of enum values (or their IDs) that becomes the
                full set on each resource; for ``ENUM``, a single enum value; for ``BOOLEAN``, a
                bool; for ``NUMBER``, an int.

        Returns:
            The created assignments, one per enum value per resource for
            ``SET_OF_ENUM`` keys.
        """
        ...

    def get(self, *, assignment_id: str) -> ResourceAttributeAssignment:
        """Get a single assignment by ID.

        Args:
            assignment_id: The ID of the assignment.

        Returns:
            The assignment.
        """
        ...

    def list_(
        self,
        *,
        key: str | ResourceAttributeKey | None = None,
        resource: ResourceAttributeEntity | Asset | Channel | Run | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        created_by: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[ResourceAttributeAssignment]:
        """List resource attribute assignments.

        For ``SET_OF_ENUM`` keys, each enum value is returned as its own assignment.

        Args:
            key: Filter to assignments of this key.
            resource: Filter to assignments on this resource. Cannot be combined with
                the other filter arguments. Pass a resource object or
                ``ResourceAttributeEntity``.
            created_after: Filter to assignments created after this datetime.
            created_before: Filter to assignments created before this datetime.
            created_by: Filter to assignments created by this user ID.
            include_archived: If True, include archived assignments.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of assignments to return.
            page_size: Results to fetch per request.

        Returns:
            The matching assignments.

        Raises:
            ValueError: If ``resource`` is combined with other filter arguments, which
                the by-resource listing does not support.
        """
        ...

    def unarchive(self, assignments: list[str | ResourceAttributeAssignment]) -> None:
        """Batch unarchive assignments.

        Args:
            assignments: The assignments or assignment IDs to unarchive.
        """
        ...

class ResourceAttributeEnumValuesAPI:
    """Sync counterpart to `ResourceAttributeEnumValuesAPIAsync`.

    High-level API for the enum values defined on resource attribute keys.

    Accessed as a nested resource via
    ``client.access_control.resource_attributes.enum_values``.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ResourceAttributeEnumValuesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(
        self,
        enum_value: str | ResourceAttributeEnumValue,
        *,
        replacement: str | ResourceAttributeEnumValue | None = None,
    ) -> int:
        """Archive an enum value, migrating existing assignments to a replacement.

        Args:
            enum_value: The enum value or enum value ID to archive.
            replacement: Optional enum value or enum value ID that existing
                assignments are migrated to.

        Returns:
            The number of assignments migrated.
        """
        ...

    def create(
        self, key: str | ResourceAttributeKey, display_name: str, *, description: str = ""
    ) -> ResourceAttributeEnumValue:
        """Create a single enum value for a key.

        Args:
            key: The key or key ID the enum value belongs to.
            display_name: The human-readable name of the enum value.
            description: Optional description.

        Returns:
            The created enum value.
        """
        ...

    def get_or_create(
        self, key: str | ResourceAttributeKey, names: list[str]
    ) -> list[ResourceAttributeEnumValue]:
        """Get enum values for a key by name, creating any that don't exist.

        Args:
            key: The key or key ID the enum values belong to.
            names: Display names of the enum values to get or create.

        Returns:
            The enum values, in the same order as ``names``.
        """
        ...

    def list_(
        self,
        key: str | ResourceAttributeKey,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[ResourceAttributeEnumValue]:
        """List the enum values defined for a key.

        The service does not yet support filtering enum values by description,
        modified date, or user.

        Args:
            key: The key or key ID to list enum values for.
            name: Exact display name of the enum value.
            names: Display names to filter by.
            name_contains: Substring match on the display name.
            name_regex: Regex match on the display name.
            created_after: Filter to enum values created after this datetime.
            created_before: Filter to enum values created before this datetime.
            include_archived: If True, include archived enum values.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of enum values to return.
            page_size: Results to fetch per request.

        Returns:
            The matching enum values.
        """
        ...

    def unarchive(self, enum_value: str | ResourceAttributeEnumValue) -> ResourceAttributeEnumValue:
        """Unarchive an enum value.

        Args:
            enum_value: The enum value or enum value ID to unarchive.

        Returns:
            The unarchived enum value.
        """
        ...

class ResourceAttributeKeysAPI:
    """Sync counterpart to `ResourceAttributeKeysAPIAsync`.

    High-level API for resource attribute keys.

    Accessed as a nested resource via ``client.access_control.resource_attributes.keys``.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ResourceAttributeKeysAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, key: str | ResourceAttributeKey) -> ResourceAttributeKey:
        """Archive a key. Cascades to its enum values and assignments.

        Args:
            key: The key or key ID to archive.

        Returns:
            The archived key.
        """
        ...

    def check_archive_impact(self, key: str | ResourceAttributeKey) -> int:
        """Check how many assignments archiving a key would affect.

        Args:
            key: The key or key ID to check.

        Returns:
            The number of active assignments archiving this key would affect.
        """
        ...

    def create(
        self, display_name: str, value_type: ResourceAttributeValueType, *, description: str = ""
    ) -> ResourceAttributeKey:
        """Create a resource attribute key.

        Args:
            display_name: The human-readable name of the key.
            value_type: The value type of the key.
            description: Optional description.

        Returns:
            The created key.
        """
        ...

    def find(self, **kwargs) -> ResourceAttributeKey | None:
        """Find a single key matching the query. Takes the same arguments as `list_`.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The key found, or None if no key matches.

        Raises:
            ValueError: If more than one key matches.
        """
        ...

    def get(self, *, key_id: str) -> ResourceAttributeKey:
        """Get a resource attribute key by ID.

        Args:
            key_id: The ID of the key.

        Returns:
            The key.
        """
        ...

    def get_or_create(
        self, display_name: str, value_type: ResourceAttributeValueType, *, description: str = ""
    ) -> ResourceAttributeKey:
        """Get a key by display name, creating it if it does not exist.

        Args:
            display_name: The human-readable name of the key.
            value_type: The value type used if the key is created.
            description: Optional description used if the key is created.

        Returns:
            The existing or newly created key.

        Note:
            Display names are not guaranteed unique. If multiple keys share the display
            name, the first active match is returned.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        value_type: ResourceAttributeValueType | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[ResourceAttributeKey]:
        """List resource attribute keys with optional filtering.

        The service does not yet support filtering keys by modified date or user.

        Args:
            name: Exact display name of the key.
            names: Display names to filter by.
            name_contains: Substring match on the display name.
            name_regex: Regex match on the display name.
            value_type: Filter to keys of this value type.
            created_after: Filter to keys created after this datetime.
            created_before: Filter to keys created before this datetime.
            description_contains: Substring match on the description.
            include_archived: If True, include archived keys.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of keys to return.
            page_size: Results to fetch per request.

        Returns:
            The matching keys.
        """
        ...

    def unarchive(self, key: str | ResourceAttributeKey) -> ResourceAttributeKey:
        """Unarchive a key. Does not restore its cascaded enum values or assignments.

        Args:
            key: The key or key ID to unarchive.

        Returns:
            The unarchived key.
        """
        ...

    def update(
        self, key: str | ResourceAttributeKey, update: ResourceAttributeKeyUpdate | dict
    ) -> ResourceAttributeKey:
        """Update a key.

        Args:
            key: The key or key ID to update.
            update: Updates to apply to the key.

        Returns:
            The updated key.
        """
        ...

class ResourceAttributesAPI:
    """Sync counterpart to `ResourceAttributesAPIAsync`.

    High-level API for resource attributes.

    Resource attributes describe the Sift objects an access decision applies to. A
    resource is the "what" in an access decision.

    Create or fetch an attribute key via `keys`, define enum values via `enum_values`
    when the key uses them, then assign a value to resources via `assignments`. Pass
    existing ``Asset``, ``Channel``, and ``Run`` objects directly, or build a
    ``ResourceAttributeEntity`` from a resource ID.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the ResourceAttributesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    @property
    def assignments(self) -> ResourceAttributeAssignmentsAPI:
        """Nested ResourceAttributeAssignmentsAPI for making synchronous requests."""
        ...
    @property
    def enum_values(self) -> ResourceAttributeEnumValuesAPI:
        """Nested ResourceAttributeEnumValuesAPI for making synchronous requests."""
        ...
    @property
    def keys(self) -> ResourceAttributeKeysAPI:
        """Nested ResourceAttributeKeysAPI for making synchronous requests."""
        ...

class RulesAPI:
    """Sync counterpart to `RulesAPIAsync`.

    High-level API for interacting with rules.

    This class provides a Pythonic, notebook-friendly interface for interacting with the RulesAPI.
    It handles automatic handling of gRPC services, seamless type conversion, and clear error handling.

    All methods in this class use the Rule class from the low-level wrapper, which is a user-friendly
    representation of a rule using standard Python data structures and types.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the RulesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, rule: str | Rule) -> Rule:
        """Archive a rule.

        Args:
            rule: The id or Rule object of the rule to archive.

        Returns:
            The archived Rule.
        """
        ...

    def batch_get_rule_versions(self, rule_versions: list[RuleVersion] | list[str]) -> list[Rule]:
        """Get multiple rules at specific versions by rule version IDs.

        Args:
            rule_versions: List of RuleVersion instances or rule version IDs.

        Returns:
            List of Rules at those versions.
        """
        ...

    def batch_update_or_create_rules(
        self,
        rules: Sequence[RuleCreate | RuleUpdate],
        *,
        override_expression_validation: bool = False,
    ) -> list[Rule]:
        """Save full rule definitions and partial updates in one request.

        When creating new rules with and without keys, use separate calls.

        Args:
            rules: RuleCreate definitions and RuleUpdate changes. Set
                `update.resource_id = rule.id_` for each partial update.
            override_expression_validation: Allow saving rules with expression errors.

        Warnings:
            SiftWarning: If not all rules are created or updated.

        Returns:
            The saved rules in input order.

        Raises:
            ValueError: If validation fails or an update has no matching rule.
        """
        ...

    def create(
        self,
        create: RuleCreate | dict | Sequence[RuleCreate | dict],
        *,
        override_expression_validation: bool = True,
    ) -> Rule | list[Rule]:
        """Save one or more rule definitions.

        Reusing a `client_key` updates the same rule and keeps its metadata.
        Omit the key to create a new rule each time. To change only a few
        fields, use `update()`.

        Note:
            Use separate `create()` calls for new rules with and without a `client_key`.

        Args:
            create: A RuleCreate, a dictionary, or a sequence of either.
            override_expression_validation: Allow saving rules with expression errors.

        Warnings:
            SiftWarning: If fewer rules are returned than requested.

        Returns:
            One Rule for a single definition, or a list in input order for a
            sequence, even if the sequence contains only one definition.
        """
        ...

    def find(self, **kwargs) -> Rule | None:
        """Find a single rule matching the given query. Takes the same arguments as `list`. If more than one rule is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list`.

        Returns:
            The Rule found or None.
        """
        ...

    def get(self, *, rule_id: str | None = None, client_key: str | None = None) -> Rule:
        """Get a Rule.

        Args:
            rule_id: The ID of the rule.
            client_key: The client key of the rule.

        Returns:
            The Rule.
        """
        ...

    def get_rule_version(self, rule_version: RuleVersion | str) -> Rule:
        """Get a rule at a specific version by rule version ID.

        Args:
            rule_version: The RuleVersion instance or rule version ID.

        Returns:
            The Rule at that version.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        rule_ids: list[str] | None = None,
        client_keys: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        metadata: list[Any] | None = None,
        assets: list[str] | list[Asset] | None = None,
        asset_tags: list[str | Tag] | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Rule]:
        """List rules with optional filtering.

        Args:
            name: Exact name of the rule.
            names: List of rule names to filter by.
            name_contains: Partial name of the rule.
            name_regex: Regular expression string to filter rules by name.
            client_keys: Client keys of rules to filter to.
            rule_ids: IDs of rules to filter to.
            created_after: Rules created after this datetime.
            created_before: Rules created before this datetime.
            modified_after: Rules modified after this datetime.
            modified_before: Rules modified before this datetime.
            created_by: Filter rules created by this User or user ID.
            modified_by: Filter rules last modified by this User or user ID.
            metadata: Filter rules by metadata criteria.
            assets: Filter rules associated with any of these Assets.
            asset_tags: Filter rules associated with any Assets that have these Tag IDs.
            description_contains: Partial description of the rule.
            include_archived: If True, include archived rules in results.
            filter_query: Explicit CEL query to filter rules.
            order_by: Field and direction to order results by.
            limit: Maximum number of rules to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the SDK default.

        Returns:
            A list of Rules that matches the filter.
        """
        ...

    def list_rule_versions(
        self,
        rule: Rule | str,
        *,
        user_notes_contains: str | None = None,
        change_message_contains: str | None = None,
        rule_version_ids: list[str] | None = None,
        filter_query: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[RuleVersion]:
        """List versions of a rule with optional filtering.

        Args:
            rule: The Rule instance or rule ID.
            user_notes_contains: Filter by user notes (notes for a given version) containing this string.
            change_message_contains: Filter by change messages containing this string.
            rule_version_ids: Limit to these rule version IDs.
            filter_query: Raw CEL filter (fields: rule_version_id, user_notes, change_message).
            limit: Maximum number of versions to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the SDK default.

        Returns:
            A list of RuleVersion objects matching the filters, ordered by newest versions first.
        """
        ...

    def preview(
        self,
        *,
        run: Run | str,
        rules: Rule | str | Sequence[Rule | str] | None = None,
        rule_configs: Sequence[RuleCreate | dict] | None = None,
        report_template: ReportTemplate | str | None = None,
        start_time: datetime | str | int | float | None = None,
        end_time: datetime | str | int | float | None = None,
        organization_id: str | None = None,
    ) -> RulePreviewResult:
        """Preview the annotations rules would generate on a run.

        Choose exactly one rule source. Preview evaluates drafts inline and
        creates no rules, rule versions, reports, or annotations. To limit the
        time window, pass either or both bounds as datetimes, ISO 8601 strings,
        or Unix timestamps in seconds.

        Args:
            run: Run or run ID to evaluate.
            rules: A saved Rule, a rule ID, or a sequence of either. A Rule uses
                its loaded version. An ID uses the current version. Use
                `get(client_key=...)` to look up a rule by client key or
                `get_rule_version(...)` to preview a specific version.
            rule_configs: Unsaved RuleCreate objects or dictionaries as accepted by
                `create`. Each draft must specify `asset_ids` or `asset_tag_ids`.
                Drafts with different asset selections are sent as separate requests.
                The client combines the results automatically.
            report_template: Report template or template ID selecting the rules.
            start_time: Start of the preview window. Defaults to the run start.
            end_time: End of the preview window. Defaults to the run end.
            organization_id: Organization ID for users in multiple organizations.

        Returns:
            The predicted annotation count and available annotation details.

        Raises:
            ValueError: The run is missing, the rule selection is empty or ambiguous,
                or a draft has no asset or tag selection.

        Examples:
            ```python
            rule = client.rules.get(client_key="high-temperature")
            saved = client.rules.preview(run=run, rules=rule)
            preview = client.rules.preview(run=run, rule_configs=[draft])
            for annotation in preview.annotations:
                print(annotation.rule_name, annotation.start_time, annotation.end_time)
            ```
        """
        ...

    def unarchive(self, rule: str | Rule) -> Rule:
        """Unarchive a rule.

        Args:
            rule: The id or Rule object of the rule to unarchive.

        Returns:
            The unarchived Rule.
        """
        ...

    def update(
        self, rule: Rule | str, update: RuleUpdate | dict, *, version_notes: str | None = None
    ) -> Rule:
        """Change only the supplied fields of a saved rule.

        For example, `client.rules.update(rule, {"description": "New description"})`
        keeps the existing action, channels, asset selection, and metadata.
        The service does not allow edits to external rules.

        Args:
            rule: The Rule or rule ID to update.
            update: Updates to apply to the Rule.
            version_notes: Notes to include in the rule version.

        Returns:
            The updated Rule.
        """
        ...

class RunsAPI:
    """Sync counterpart to `RunsAPIAsync`.

    High-level API for interacting with runs.

    This class provides a Pythonic, notebook-friendly interface for interacting with the RunsAPI.
    It handles automatic handling of gRPC services, seamless type conversion, and clear error handling.

    All methods in this class use the Run class from the low-level wrapper, which is a user-friendly
    representation of a run using standard Python data structures and types.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the RunsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, run: str | Run) -> Run:
        """Archive a run.

        Args:
            run: The Run or run ID to archive.
        """
        ...

    def create(
        self,
        create: RunCreate | dict,
        assets: list[str | Asset] | None = None,
        associate_new_data: bool = False,
    ) -> Run:
        """Create a new run.

        The behavior depends on the arguments:

        - No assets: a standard run. Assets are associated later, automatically, when the run is
          used in their ingestion configs, so asset info is not needed up front.
        - assets, associate_new_data=False (default): an adhoc run over the assets' existing data
          within the run's time period. Nothing is imported.
        - assets, associate_new_data=True: a standard run that also captures data ingested later.
          Data is associated when it lands in one of the assets within the run's time period,
          even if its timestamp is in the past.

        Args:
            create: The run definition. For an adhoc run, set start_time and stop_time to bound
                the window.
            assets: Assets to associate with the run; required when associate_new_data is True.
                Asset objects work in either mode. A bare string is read as an asset ID for an
                adhoc run, and as an asset name when associate_new_data is True.
            associate_new_data: If True, associate data ingested after the run is created that
                falls within its time period. Requires assets.

        Returns:
            The created Run.
        """
        ...

    def find(self, **kwargs) -> Run | None:
        """Find a single run matching the given query. Takes the same arguments as `list_`. If more than one run is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Run found or None.
        """
        ...

    def get(self, *, run_id: str | None = None, client_key: str | None = None) -> Run:
        """Get a Run.

        Args:
            run_id: The ID of the run.
            client_key: The client key of the run.

        Returns:
            The Run.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        run_ids: list[str] | None = None,
        client_keys: list[str] | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        tags: list[str | Tag] | None = None,
        metadata: list[Any] | None = None,
        assets: list[Asset] | list[str] | None = None,
        asset_tags: list[str | Tag] | None = None,
        duration_less_than: timedelta | None = None,
        duration_greater_than: timedelta | None = None,
        start_time_after: datetime | None = None,
        start_time_before: datetime | None = None,
        stop_time_after: datetime | None = None,
        stop_time_before: datetime | None = None,
        is_stopped: bool | None = None,
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Run]:
        """List runs with optional filtering.

        Args:
            name: Exact name of the run.
            names: List of run names to filter by.
            name_contains: Partial name of the run.
            name_regex: Regular expression to filter runs by name.
            run_ids: Filter to runs with any of these IDs.
            client_keys: Filter to runs with any of these client keys.
            created_after: Filter runs created after this datetime.
            created_before: Filter runs created before this datetime.
            modified_after: Filter runs modified after this datetime.
            modified_before: Filter runs modified before this datetime.
            created_by: Filter runs created by this User or user ID.
            modified_by: Filter runs last modified by this User or user ID.
            tags: Filter runs with any of these Tags IDs.
            metadata: Filter runs by metadata criteria.
            assets: Filter runs associated with any of these Assets or asset IDs.
            asset_tags: Filter runs associated with any Assets that have these Tag IDs.
            duration_less_than: Filter runs with duration less than this time.
            duration_greater_than: Filter runs with duration greater than this time.
            start_time_after: Filter runs that started after this datetime.
            start_time_before: Filter runs that started before this datetime.
            stop_time_after: Filter runs that stopped after this datetime.
            stop_time_before: Filter runs that stopped before this datetime.
            is_stopped: Whether the run is stopped.
            description_contains: Partial description of the run.
            include_archived: If True, include archived runs in results.
            filter_query: Explicit CEL query to filter runs.
            order_by: Field and direction to order results by.
            limit: Maximum number of runs to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Run objects that match the filter criteria.
        """
        ...

    def stop(self, run: str | Run) -> Run:
        """Stop a run by setting its stop time to the current time.

        Args:
            run: The Run or run ID to stop.
        """
        ...

    def unarchive(self, run: str | Run) -> Run:
        """Unarchive a run.

        Args:
            run: The Run or run ID to unarchive.
        """
        ...

    def update(self, run: str | Run, update: RunUpdate | dict) -> Run:
        """Update a Run.

        Args:
            run: The Run or run ID to update.
            update: Updates to apply to the Run.

        Returns:
            The updated Run.
        """
        ...

class TagsAPI:
    """Sync counterpart to `TagsAPIAsync`.

    High-level API for interacting with tags.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the TagsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def create(self, name: str) -> Tag:
        """Create a new tag.

        Args:
            name: The name of the tag.

        Returns:
            The created Tag.
        """
        ...

    def find(self, **kwargs) -> Tag | None:
        """Find a single tag matching the given query. Takes the same arguments as `list`. If more than one tag is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list`.

        Returns:
            The Tag found or None.
        """
        ...

    def find_or_create(self, names: list[str]) -> list[Tag]:
        """Find tags by name or create them if they don't exist.

        Args:
            names: List of tag names to find or create.

        Returns:
            List of Tags that were found or created.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        names: list[str] | None = None,
        tag_ids: list[str] | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Tag]:
        """List tags with optional filtering.

        Args:
            name: Exact name of the tag.
            name_contains: Partial name of the tag.
            name_regex: Regular expression string to filter tags by name.
            names: List of tag names to filter by.
            tag_ids: List of tag IDs to filter by.
            filter_query: Explicit CEL query to filter tags.
            order_by: How to order the retrieved tags.
            limit: How many tags to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Tags that matches the filter.
        """
        ...

    def update(self, tag: str | Tag, update: TagUpdate | dict) -> Tag:
        """Update a Tag.

        Args:
            tag: The Tag or tag ID to update.
            update: Updates to apply to the Tag.

        Returns:
            The updated Tag.

        Note:
            The tags API doesn't have an update method in the proto,
            so this would need to be implemented if the API supports it.
        """
        ...

class TestResultsAPI:
    """Sync counterpart to `TestResultsAPIAsync`.

    High-level API for interacting with test reports, steps, and measurements.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the TestResultsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, *, test_report: str | TestReport) -> TestReport:
        """Archive a test report.

        Args:
            test_report: The TestReport or test report ID to archive.
        """
        ...

    def create(
        self, test_report: TestReportCreate | dict, log_file: str | Path | None = None
    ) -> TestReport:
        """Create a new test report.

        Args:
            test_report: The test report to create (can be TestReport or TestReportCreate).
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            The created TestReport.
        """
        ...

    def create_measurement(
        self,
        test_measurement: TestMeasurementCreate | dict,
        update_step: bool = False,
        log_file: str | Path | None = None,
    ) -> TestMeasurement:
        """Create a new test measurement.

        Args:
            test_measurement: The test measurement to create (can be TestMeasurement or TestMeasurementCreate).
            update_step: Whether to update the step to failed if the measurement is being created is failed.
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            The created TestMeasurement.
        """
        ...

    def create_measurements(
        self, test_measurements: list[TestMeasurementCreate], log_file: str | Path | None = None
    ) -> tuple[int, list[str]]:
        """Create multiple test measurements in a single request.

        Args:
            test_measurements: The test measurements to create.
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            A tuple of (measurements_created_count, measurement_ids).
        """
        ...

    def create_step(
        self, test_step: TestStepCreate | dict, log_file: str | Path | None = None
    ) -> TestStep:
        """Create a new test step.

        Args:
            test_step: The test step to create (can be TestStep or TestStepCreate).
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            The created TestStep.
        """
        ...

    def delete(self, *, test_report: str | TestReport) -> None:
        """Delete a test report.

        Args:
            test_report: The TestReport or test report ID to delete.
        """
        ...

    def delete_measurement(self, *, test_measurement: str | TestMeasurement) -> None:
        """Delete a test measurement.

        Args:
            test_measurement: The TestMeasurement or measurement ID to delete.
        """
        ...

    def delete_step(self, *, test_step: str | TestStep) -> None:
        """Delete a test step.

        Args:
            test_step: The TestStep or test step ID to delete.
        """
        ...

    def find(self, **kwargs) -> TestReport | None:
        """Find a single test report matching the given query. Takes the same arguments as `list_`. If more than one test report is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The TestReport found or None.
        """
        ...

    def get(self, *, test_report_id: str) -> TestReport:
        """Get a TestReport.

        Args:
            test_report_id: The ID of the test report.

        Returns:
            The TestReport.
        """
        ...

    def get_step(self, test_step: str | TestStep) -> TestStep:
        """Get a TestStep.

        Args:
            test_step: The TestStep or test step ID to get.
        """
        ...

    def import_(self, test_file: str | Path) -> TestReport:
        """Import a test report from an already-uploaded file.

        Args:
            test_file: The path to the test report file to import. We currently only support XML files exported from NI TestStand.

        Returns:
            The imported TestReport.
        """
        ...

    def import_log_file(
        self, log_file: str | Path, incremental: bool = False, new_report: bool = False
    ) -> ReplayResult:
        """Replay a log file by parsing each entry, simulating the results, then creating for real.

        This method reads a log file created by the simulation logging, reconstructs
        all the objects via simulation, and then creates them via the actual API.
        IDs are mapped from simulated to real during the creation process.

        There are three modes. By default the log is uploaded as a new report,
        or, if the tracking sidecar beside it records an upload that was
        interrupted partway, the report that upload created is reused and only
        the missing entries are sent. The third mode belongs to the plugin's
        background worker, which follows a log while it is still being written.

        Args:
            log_file: Path to the log file to import.
            incremental: (internal tooling) If True, goes line by line and calls the API for every event, tracking the last line sent so it can be called repeatedly against a log that is still growing and stay additive. This is the worker's follow mode during a test run, not the way to finish an interrupted upload.
            new_report: If True, ignore any partial upload and create a new report.
                Mutually exclusive with incremental.

        Returns:
            A ReplayResult containing the created report, steps, and measurements.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        test_report_ids: list[str] | None = None,
        status: TestStatus | None = None,
        test_system_name: str | None = None,
        test_case: str | None = None,
        serial_numbers: list[str] | None = None,
        part_numbers: list[str] | None = None,
        system_operator: str | None = None,
        created_by: str | None = None,
        modified_by: str | None = None,
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        metadata: list[Any] | dict[str, Any] | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[TestReport]:
        """List test reports with optional filtering.

        Args:
            name: Exact name of the test report.
            names: List of test report names to filter by.
            name_contains: Partial name of the test report.
            name_regex: Regular expression string to filter test reports by name.
            test_report_ids: Test report IDs to filter by.
            status: Status to filter by (TestStatus enum).
            test_system_name: Test system name to filter by.
            test_case: Test case to filter by.
            serial_numbers: Serial numbers to filter by.
            part_numbers: Part numbers to filter by.
            system_operator: System operator to filter by.
            created_by: User ID who created the test report.
            modified_by: User ID who last modified the test report.
            created_after: Filter test reports created after this datetime.
            created_before: Filter test reports created before this datetime.
            modified_after: Filter test reports modified after this datetime.
            modified_before: Filter test reports modified before this datetime.
            metadata: Filter test reports by metadata criteria.
            include_archived: Whether to include only archived or non-archived reports.
            filter_query: Custom filter to apply to the test reports.
            order_by: How to order the retrieved test reports. If used, this will override the other filters.
            limit: How many test reports to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of TestReports that matches the filter.
        """
        ...

    def list_measurements(
        self,
        *,
        measurements: list[str] | list[TestMeasurement] | None = None,
        test_steps: list[str] | list[TestStep] | None = None,
        test_reports: list[str] | list[TestReport] | None = None,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        measurement_type: TestMeasurementType | None = None,
        passed: bool | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[TestMeasurement]:
        """List test measurements with optional filtering.

        Args:
            measurements: Measurements to filter by.
            test_steps: Test steps to filter by.
            test_reports: Test reports to filter by.
            name: Exact name of the test measurement.
            names: List of test measurement names to filter by.
            name_contains: Partial name of the test measurement.
            name_regex: Regular expression string to filter test measurements by name.
            measurement_type: Measurement type to filter by (TestMeasurementType enum).
            passed: Whether the measurement passed.
            filter_query: Explicit CEL query to filter test measurements.
            order_by: How to order the retrieved test measurements.
            limit: How many test measurements to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of TestMeasurements that matches the filter.
        """
        ...

    def list_steps(
        self,
        *,
        test_steps: list[str] | list[TestStep] | None = None,
        test_reports: list[str] | list[TestReport] | None = None,
        parent_steps: list[str] | list[TestStep] | None = None,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        status: TestStatus | None = None,
        step_type: TestStepType | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[TestStep]:
        """List test steps with optional filtering.

        Args:
            test_steps: Test steps to filter by.
            test_reports: Test reports to filter by.
            parent_steps: Parent steps to filter by.
            name: Exact name of the test step.
            names: List of test step names to filter by.
            name_contains: Partial name of the test step.
            name_regex: Regular expression string to filter test steps by name.
            status: Status to filter by (TestStatus enum).
            step_type: Step type to filter by (TestStepType enum).
            filter_query: Explicit CEL query to filter test steps.
            order_by: How to order the retrieved test steps.
            limit: How many test steps to retrieve. If None, retrieves all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of TestSteps that matches the filter.
        """
        ...

    def unarchive(self, *, test_report: str | TestReport) -> TestReport:
        """Unarchive a test report.

        Args:
            test_report: The TestReport or test report ID to unarchive.
        """
        ...

    def update(
        self,
        test_report: str | TestReport,
        update: TestReportUpdate | dict,
        log_file: str | Path | None = None,
    ) -> TestReport:
        """Update a TestReport.

        Args:
            test_report: The TestReport or test report ID to update.
            update: Updates to apply to the TestReport.
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            The updated TestReport.
        """
        ...

    def update_measurement(
        self,
        test_measurement: TestMeasurement,
        update: TestMeasurementUpdate | dict,
        update_step: bool = False,
        log_file: str | Path | None = None,
    ) -> TestMeasurement:
        """Update a TestMeasurement.

        Args:
            test_measurement: The TestMeasurement or measurement ID to update.
            update: Updates to apply to the TestMeasurement.
            update_step: Whether to update the step to failed if the measurement is being updated to failed.
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            The updated TestMeasurement.
        """
        ...

    def update_step(
        self,
        test_step: str | TestStep,
        update: TestStepUpdate | dict,
        log_file: str | Path | None = None,
    ) -> TestStep:
        """Update a TestStep.

        Args:
            test_step: The TestStep or test step ID to update.
            update: Updates to apply to the TestStep.
            log_file: If set, log the request to this file and return a simulated response.

        Returns:
            The updated TestStep.
        """
        ...

class UserDefinedFunctionVersionsAPI:
    """Sync counterpart to `UserDefinedFunctionVersionsAPIAsync`.

    High-level API for a function's version history.

    Every save produces a new version. Reachable as
    `client.user_defined_functions.versions`.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the UserDefinedFunctionVersionsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def batch_get(
        self, *, versions: list[str] | list[UserDefinedFunctionVersion]
    ) -> list[UserDefinedFunctionVersion]:
        """Get many versions in one call.

        Args:
            versions: The UserDefinedFunctionVersions or version IDs.

        Returns:
            The UserDefinedFunctionVersions.
        """
        ...

    def get(self, *, version: str | UserDefinedFunctionVersion) -> UserDefinedFunctionVersion:
        """Get one version.

        Args:
            version: The UserDefinedFunctionVersion or version ID.

        Returns:
            The UserDefinedFunctionVersion.
        """
        ...

    def list_(
        self,
        *,
        user_defined_function: str | UserDefinedFunction | None = None,
        name: str | None = None,
        version: int | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[UserDefinedFunctionVersion]:
        """List a function's versions.

        Args:
            user_defined_function: The UserDefinedFunction or function ID whose versions to list.
            name: The function name, as an alternative to `user_defined_function`.
            version: Filter to a single version number.
            include_archived: If True, include archived versions in results.
            filter_query: Explicit CEL query to filter versions.
            order_by: Field and direction to order results by.
            limit: Maximum number of versions to return. If None, returns all matches.
            page_size: Number of results to fetch per request.

        Returns:
            A list of UserDefinedFunctionVersion objects in the service's order, which is
            by name unless `order_by` says otherwise. Every version shares the function's
            name, so pass `order_by="version desc"` for newest first.
        """
        ...

class UserDefinedFunctionsAPI:
    """Sync counterpart to `UserDefinedFunctionsAPIAsync`.

    High-level API for interacting with user-defined functions.

    A user-defined function is a named expression that calculated channels and rules
    can call. Every save produces a new version.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the UserDefinedFunctionsAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, user_defined_function: str | UserDefinedFunction) -> UserDefinedFunction:
        """Archive a function.

        Args:
            user_defined_function: The UserDefinedFunction or function ID to archive.

        Returns:
            The archived UserDefinedFunction.
        """
        ...

    def create(self, create: UserDefinedFunctionCreate | dict) -> UserDefinedFunction:
        """Create a new function.

        Args:
            create: The function definition.

        Returns:
            The created UserDefinedFunction.
        """
        ...

    def find(self, **kwargs) -> UserDefinedFunction | None:
        """Find one function. Takes the same arguments as `list_`.

        Raises if more than one matches.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The UserDefinedFunction found or None.
        """
        ...

    def get(self, *, user_defined_function_id: str) -> UserDefinedFunction:
        """Get a UserDefinedFunction.

        Args:
            user_defined_function_id: The ID of the function.

        Returns:
            The UserDefinedFunction.
        """
        ...

    def get_where_used(
        self,
        user_defined_function: str | UserDefinedFunction | None = None,
        *,
        version: str | UserDefinedFunctionVersion | None = None,
    ) -> FunctionUsage:
        """Get what uses a function.

        Check this before changing inputs or the output type. The server refuses those
        changes once a function is in use.

        Each result set is capped at 1000. The service pages them separately but accepts
        no page token, so the rest cannot be fetched; `FunctionUsage.truncated` says when
        that happened.

        Args:
            user_defined_function: The UserDefinedFunction or function ID.
            version: A specific UserDefinedFunctionVersion or version ID, instead of the
                function as a whole.

        Returns:
            The functions, calculated channels, and rules that use it.

        Raises:
            ValueError: If neither or both are provided.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        user_defined_function_ids: list[str] | list[UserDefinedFunction] | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[UserDefinedFunction]:
        """List user-defined functions.

        Args:
            name: Exact name of the function.
            name_contains: Partial name of the function.
            name_regex: Regular expression to filter functions by name.
            user_defined_function_ids: Filter to these UserDefinedFunctions or function IDs.
            include_archived: If True, include archived functions in results.
            filter_query: Explicit CEL query to filter functions.
            order_by: Field and direction to order results by.
            limit: Maximum number of functions to return. If None, returns all matches.
            page_size: Number of results to fetch per request.

        Returns:
            A list of UserDefinedFunction objects that match the filter criteria.
        """
        ...

    def unarchive(self, user_defined_function: str | UserDefinedFunction) -> UserDefinedFunction:
        """Unarchive a function.

        Args:
            user_defined_function: The UserDefinedFunction or function ID to unarchive.

        Returns:
            The unarchived UserDefinedFunction.
        """
        ...

    def update(
        self,
        user_defined_function: str | UserDefinedFunction,
        update: UserDefinedFunctionUpdate | dict,
        change_notes: str | None = None,
    ) -> UserDefinedFunction:
        """Update a function.

        Changes to the expression, inputs, description, or metadata create a new version.

        Args:
            user_defined_function: The UserDefinedFunction or function ID to update.
            update: Updates to apply to the function.
            change_notes: A note to attach to the new version. The server treats an empty
                note as a change, so the current version's note carries over when omitted.

        Returns:
            The updated UserDefinedFunction.
        """
        ...

    def validate_expression(
        self, expression: str, function_inputs: list[FunctionInput]
    ) -> UserDefinedFunctionValidation:
        """Check an expression without saving it.

        Args:
            expression: The expression to check.
            function_inputs: The inputs the expression refers to. The server rejects an
                empty list.

        Returns:
            Whether the expression compiles, and its output type or error.
        """
        ...
    @property
    def versions(self) -> UserDefinedFunctionVersionsAPI:
        """Nested UserDefinedFunctionVersionsAPI for making synchronous requests."""
        ...

class UsersAPI:
    """Sync counterpart to `UsersAPIAsync`.

    High-level API for users.

    A user's ``name`` is their login name, typically their email address.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the UsersAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def find(self, **kwargs) -> User | None:
        """Find a single user matching the query. Raises if more than one matches.

        Takes the same arguments as ``list_``.
        """
        ...

    def get(self, *, user_id: str) -> User:
        """Get a user by ID.

        Args:
            user_id: The ID of the user to retrieve.

        Returns:
            The User.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        include_inactive: bool = False,
        organization_id: str | None = None,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[User]:
        """List users with optional filtering.

        Args:
            name: Exact login name (typically the email address).
            names: Login names to filter by.
            name_contains: Substring match on the login name.
            name_regex: Regex match on the login name.
            include_inactive: If True, include inactive users.
            organization_id: Scope the search to this organization. Only supported when
                listing active users.
            filter_query: Explicit CEL query.
            order_by: Field and direction to order by.
            limit: Maximum number of users to return.
            page_size: Results to fetch per request.

        Returns:
            The matching users.
        """
        ...

    def resolve_ids(self, emails: list[str]) -> dict[str, str]:
        """Resolve user login emails (their user names) to user IDs.

        Matching is case-insensitive. Login names are stored and compared
        case-sensitively, so emails that miss on exact casing fall back to a
        case-insensitive match against the full user list. Inactive users are
        resolved too.

        Returns a mapping of email (as passed) to user ID for the emails that were
        found. Emails with no matching user are omitted.

        Args:
            emails: The login emails to resolve.

        Raises:
            ValueError: If an email matches multiple users case-insensitively.
        """
        ...

class WebhooksAPI:
    """Sync counterpart to `WebhooksAPIAsync`.

    High-level API for interacting with webhooks.

    A webhook registers an HTTP endpoint that Sift calls when a rule is violated.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the WebhooksAPI.

        Args:
            sift_client: The Sift client to use.
        """
        ...

    def _run(self, coro): ...
    def archive(self, webhook: str | Webhook) -> Webhook:
        """Archive a webhook. Archived webhooks stop receiving events.

        Args:
            webhook: The Webhook or webhook ID to archive.

        Returns:
            The archived Webhook.
        """
        ...

    def create(self, create: WebhookCreate | dict) -> Webhook:
        """Create a new webhook.

        Args:
            create: The webhook definition. `http_headers` accepts either a list of
                WebhookHttpHeader or a `{name: value}` mapping.

        Returns:
            The created Webhook.
        """
        ...

    def find(self, **kwargs) -> Webhook | None:
        """Find a single webhook matching the given query. Takes the same arguments as `list_`.
        If more than one webhook is found, raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list_`.

        Returns:
            The Webhook found or None.
        """
        ...

    def get(self, webhook_id: str) -> Webhook:
        """Get a Webhook.

        Args:
            webhook_id: The ID of the webhook.

        Returns:
            The Webhook.
        """
        ...

    def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        webhook_ids: list[str] | None = None,
        event_type: WebhookEventType | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Webhook]:
        """List webhooks with optional filtering.

        Args:
            name: Exact name of the webhook.
            names: List of webhook names to filter by.
            name_contains: Partial name of the webhook.
            name_regex: Regular expression to filter webhooks by name.
            webhook_ids: Filter to webhooks with any of these IDs.
            event_type: Filter to webhooks triggered by this event type.
            include_archived: If True, include archived webhooks in results.
            filter_query: Explicit CEL query to filter webhooks.
            order_by: Field and direction to order results by. Only `created_date` is
                supported, e.g. "created_date desc".
            limit: Maximum number of webhooks to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the server default.

        Returns:
            A list of Webhook objects that match the filter criteria.
        """
        ...

    def send_test_request(
        self, *, webhook: str | Webhook | None = None, create: WebhookCreate | dict | None = None
    ) -> WebhookTest:
        """Send a real request to a webhook's target URL and return its response.

        Pass exactly one of `webhook` or `create`. Use `create` to check an endpoint
        before saving it.

        Args:
            webhook: The Webhook or webhook ID to test.
            create: An unsaved webhook definition to test.

        Returns:
            The response the target URL returned.

        Raises:
            ValueError: If neither or both arguments are provided.
        """
        ...

    def unarchive(self, webhook: str | Webhook) -> Webhook:
        """Unarchive a webhook.

        Args:
            webhook: The Webhook or webhook ID to unarchive.

        Returns:
            The unarchived Webhook.
        """
        ...

    def update(self, webhook: str | Webhook, update: WebhookUpdate | dict) -> Webhook:
        """Update a Webhook.

        Note that `http_headers` is replaced wholesale, not merged.

        Args:
            webhook: The Webhook or webhook ID to update.
            update: Updates to apply to the Webhook.

        Returns:
            The updated Webhook.
        """
        ...
