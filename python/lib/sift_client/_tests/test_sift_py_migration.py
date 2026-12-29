import shutil
import subprocess
import sys
from pathlib import Path

import pytest


@pytest.mark.parametrize(
    "statement", ["import sift_py", "from sift_py.ingestion.service import IngestionService"]
)
@pytest.mark.parametrize("stale_cache", [False, True])
def test_removed_sift_py_points_to_migration(
    tmp_path: Path, statement: str, stale_cache: bool
) -> None:
    # Simulate the release with only the import shim left.
    package = tmp_path / "sift_py"
    package.mkdir()
    shutil.copy(Path(__file__).resolve().parents[2] / "sift_py" / "__init__.py", package)
    if stale_cache:
        (package / "_internal" / "__pycache__").mkdir(parents=True)

    result = subprocess.run(
        [sys.executable, "-ES", "-c", statement],
        cwd=tmp_path,
        capture_output=True,
        text=True,
    )

    assert result.returncode != 0
    assert "ModuleNotFoundError: sift_py was removed" in result.stderr
    assert "sift_client" in result.stderr
    assert 'python -m pip install "sift-stack-py==0.29.0"' in result.stderr
    assert "https://sift-stack.github.io/sift/python/latest/guides/migration/" in result.stderr
