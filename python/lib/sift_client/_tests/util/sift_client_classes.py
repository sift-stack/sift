"""Find the classes that `sift_client` defines, for tests that check every one of them."""

from __future__ import annotations

import importlib
import inspect
import pkgutil
from typing import Iterator

import sift_client


def iter_sift_client_classes() -> Iterator[type]:
    """Yield each class defined in a `sift_client` module, except the test packages."""
    for info in pkgutil.walk_packages(sift_client.__path__, "sift_client."):
        if "._tests" in info.name:
            continue
        module = importlib.import_module(info.name)
        for obj in vars(module).values():
            if inspect.isclass(obj) and obj.__module__ == module.__name__:
                yield obj
