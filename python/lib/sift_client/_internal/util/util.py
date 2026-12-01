from __future__ import annotations

import asyncio
import concurrent.futures
import enum
import inspect
import os
import threading
from pathlib import Path
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from collections.abc import Iterator

_PACKAGE_ROOT = str(Path(__file__).resolve().parent.parent.parent)
_PYDANTIC_PATH = f"{os.sep}pydantic{os.sep}"
# Enum lookups call `SiftEnum._missing_` from inside the stdlib enum module.
_ENUM_FILE = enum.__file__
# The sync client runs SDK code on an event loop thread, whose stack holds only these
# frames below the SDK.
_RUNNER_DIRS = (
    os.path.dirname(asyncio.__file__) + os.sep,
    os.path.dirname(concurrent.futures.__file__) + os.sep,
)
_THREADING_FILE = threading.__file__


def count_non_none(*args: Any) -> int:
    """Count the number of non-none arguments."""
    return sum(1 for arg in args if arg is not None)


def caller_stacklevel() -> int:
    """Return the ``warnings.warn`` stacklevel of the first frame outside the SDK.

    A fixed stacklevel points at SDK, pydantic, or stdlib enum internals, which tells
    the caller nothing about which of their lines caused the warning. When no caller
    frame is on the stack, as on the sync client's event loop thread, return the
    outermost SDK frame instead of an asyncio or threading frame.

    Call this from the function that calls ``warnings.warn``.
    """
    frame = inspect.currentframe()
    frame = frame.f_back if frame is not None else None  # the function calling warn()
    level = 1
    outermost_sdk_level = 2
    while frame is not None:
        filename = frame.f_code.co_filename
        if filename.startswith(_PACKAGE_ROOT):
            outermost_sdk_level = level
        elif (
            _PYDANTIC_PATH not in filename
            and filename != _ENUM_FILE
            and filename != _THREADING_FILE
            and not filename.startswith(_RUNNER_DIRS)
        ):
            return level
        frame = frame.f_back
        level += 1
    return outermost_sdk_level


def chunked(items: list[Any], size: int) -> Iterator[list[Any]]:
    """Yield successive chunks of at most ``size`` items."""
    for i in range(0, len(items), size):
        yield items[i : i + size]
