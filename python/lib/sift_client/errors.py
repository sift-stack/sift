from __future__ import annotations

from typing import NoReturn


class SiftWarning(UserWarning):
    """Base warning for Sift generated warnings."""


class SiftExperimentalWarning(SiftWarning):
    """Warning for experimental features."""


class SiftIgnoredInputWarning(SiftWarning):
    """Warning for input the SDK ignored.

    Covers an unrecognized field on a Create/Update pydantic model, and an update
    that names no fields to change.
    """


class SiftUnknownEnumValueWarning(SiftWarning):
    """A Sift server sent an enum value that this client does not know.

    Issued once for each enum and value. The value decodes to an `UNKNOWN_<value>`
    member that keeps the raw value. Upgrade sift-stack-py to decode it.
    """


class SiftReportLifecycleWarning(SiftWarning):
    """Warning for test-results updates that are out of the intended lifecycle order."""


class SiftReplayReconciledWarning(SiftWarning):
    """A test-results upload recovered from an ambiguous retry.

    Issued once per run, after a batch measurement create failed with an
    unknown outcome and the retry found some or all of the batch already on
    the server.
    """


class SiftCredentialsError(ValueError):
    """Raised when Sift credentials cannot be resolved.

    Subclasses ``ValueError`` because that is what ``SiftClient`` raised for
    unusable connection arguments before credential resolution existed.
    """


def _sift_stream_bindings_import_error(original_error: ImportError) -> NoReturn:
    # Returns NoReturn to satisfy pyright
    raise ImportError(
        "sift_stream_bindings is required for ingestion streaming functionality. "
        "Install it with: pip install sift-stack-py[sift-stream]"
    ) from original_error
