"""Guide legacy imports once the sift_py package is removed."""

from importlib.metadata import PackageNotFoundError, version

try:
    _version = version("sift-stack-py")
except PackageNotFoundError:
    _version = "0.30.0"

raise ModuleNotFoundError(
    "sift_py was removed in sift-stack-py 0.30.0. "
    f"Migrate to sift_client using https://sift-stack.github.io/sift/python/v{_version}/guides/migration/\n"
    'To restore sift_py, run python -m pip install "sift-stack-py==0.29.1"',
    name="sift_py",
)
