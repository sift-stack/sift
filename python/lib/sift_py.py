"""Guide legacy imports once the sift_py package is removed."""

raise ModuleNotFoundError(
    "sift_py was removed in sift-stack-py 0.30.0. "
    "Migrate to sift_client using https://sift-stack.github.io/sift/python/latest/guides/migration/\n"
    'To restore sift_py, run python -m pip install "sift-stack-py==0.29.0"',
    name="sift_py",
)
