from __future__ import annotations

import gzip
import os
import shutil
import struct
import warnings
import zipfile
from contextlib import contextmanager
from typing import TYPE_CHECKING

import sift_client as _sift_client_module
from sift_client._internal.util.http import raise_for_status
from sift_client._internal.util.progress import alive_bar
from sift_client.errors import SiftWarning

if TYPE_CHECKING:
    from collections.abc import Iterator
    from pathlib import Path

    from sift_client.transport.rest_transport import RestClient


class _ProgressReader:
    """Wraps a file object to report read progress to an alive_bar callback."""

    def __init__(self, file_object, progress_bar):
        self._file_object = file_object
        self._progress_bar = progress_bar

    def read(self, size=-1):
        chunk = self._file_object.read(size)
        if chunk:
            self._progress_bar(len(chunk))
        return chunk

    def __getattr__(self, name):
        return getattr(self._file_object, name)


@contextmanager
def _open_with_progress(
    path: Path, *, title: str, show_progress: bool
) -> Iterator[_ProgressReader]:
    """Report bytes read from the file for this step."""
    with alive_bar(
        path.stat().st_size,
        title=f"{title} [{path.name}]",
        spinner="dots_waves",
        spinner_length=7,
        unit="B",
        scale="SI",
        disable=not show_progress,
    ) as bar:
        with path.open("rb") as file:
            yield _ProgressReader(file, bar)


def resolve_show_progress(*, is_sync: bool) -> bool:
    """Resolve the show_progress setting from the global config.

    Returns the global ``sift_client.config.show_progress`` value when set,
    otherwise defaults to ``is_sync``.
    """
    global_setting = _sift_client_module.config.show_progress
    if global_setting is not None:
        return global_setting
    return is_sync


def upload_file(
    signed_url: str,
    file_path: Path,
    *,
    rest_client: RestClient,
    show_progress: bool = False,
    content_encoding: str | None = None,
) -> dict:
    """Upload a file to a presigned URL.

    Args:
        signed_url: The presigned URL to upload to.
        file_path: Path to the file to upload.
        rest_client: The SDK rest client to use for the upload.
        show_progress: If True, display a progress bar during upload.
        content_encoding: HTTP encoding already applied to the file, if any.

    Returns:
        The parsed JSON response from the server.

    Raises:
        requests.HTTPError: If the upload request fails.
    """
    headers = {"Content-Disposition": f'attachment; filename="{file_path.name}"'}
    if content_encoding is not None:
        headers["Content-Encoding"] = content_encoding

    # A buffering proxy can leave the server over a minute of validation and
    # staging after the client sends the last byte of a large gzip upload, so
    # wait at least 300s for the response.
    options = {}
    timeout = rest_client.request_timeout
    if content_encoding == "gzip" and timeout is not None:
        connect, read = timeout if isinstance(timeout, tuple) else (timeout, timeout)
        options["timeout"] = (connect, max(read, 300.0))

    with _open_with_progress(file_path, title="Upload", show_progress=show_progress) as file:
        response = rest_client.post(signed_url, data=file, headers=headers, **options)
        raise_for_status(response)
        return response.json()


def download_file(
    signed_url: str,
    output_path: Path,
    *,
    rest_client: RestClient,
    show_progress: bool = False,
    extra_headers: dict[str, str] | None = None,
) -> Path:
    """Download a file from a URL in streaming 4 MiB chunks.

    Args:
        url: The URL to download from.
        dest: Path where the file will be saved. Parent directories are created if needed.
        rest_client: The SDK rest client to use for the download.
        show_progress: If True, display a progress bar during download.
            Defaults to False.
        extra_headers: Optional additional headers to include on the request.
            Merged on top of the internal ``Authorization: None`` strip, so a
            caller-supplied ``Authorization`` (if any) wins. Useful for
            presigned URLs whose signature covers a specific ``Host`` header
            that differs from the URL's netloc (e.g. an S3 endpoint accessed
            through a container-internal alias while the URL was signed
            against the browser-facing loopback authority).

    Returns:
        The path to the downloaded file.

    Raises:
        requests.HTTPError: If the download request fails.
    """
    output_path.parent.mkdir(parents=True, exist_ok=True)
    # Strip the session's default Authorization header (presigned URLs carry
    # their own auth). Any ``extra_headers`` merge on top so callers can
    # override the Host header, add a range, etc.
    headers: dict[str, str | None] = {"Authorization": None}
    if extra_headers:
        headers.update(extra_headers)
    with rest_client.get(signed_url, stream=True, headers=headers) as response:
        raise_for_status(response)
        total_bytes = int(response.headers.get("Content-Length", 0)) or None
        with alive_bar(
            total_bytes,
            title="Downloading",
            spinner="dots_waves",
            spinner_length=7,
            unit="B",
            scale="SI",
            disable=not show_progress,
        ) as bar:
            with output_path.open("wb") as file:
                for chunk in response.iter_content(chunk_size=4194304):  # 4 MiB
                    if chunk:
                        file.write(chunk)
                        bar(len(chunk))
    return output_path


def read_url_bytes(signed_url: str, *, rest_client: RestClient) -> bytes:
    """Read a presigned URL's content into memory.

    Args:
        signed_url: The URL to read.
        rest_client: The SDK rest client to use for the request.

    Returns:
        The response body.

    Raises:
        requests.HTTPError: If the request fails.
    """
    # Presigned URLs carry their own auth, so strip the session's Authorization header.
    headers: dict[str, str | None] = {"Authorization": None}
    with rest_client.get(signed_url, headers=headers) as response:
        raise_for_status(response)
        return response.content


def extract_zip(
    zip_path: Path,
    output_dir: Path,
    *,
    delete_zip: bool = True,
    show_progress: bool = False,
) -> list[Path]:
    """Extract a zip file to a directory.

    Args:
        zip_path: Path to the zip file.
        output_dir: Directory to extract contents into. Created if it doesn't exist.
        delete_zip: If True (default), delete the zip file after extraction.
        show_progress: If True, display a progress bar naming each file as it is
            extracted. Defaults to False.

    Returns:
        List of paths to the extracted files (excludes directories).

    Raises:
        zipfile.BadZipFile: If the file is not a valid zip.
    """
    output_dir.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "r") as zip_file:
        names = zip_file.namelist()
        with alive_bar(len(names), title="Extracting", disable=not show_progress) as bar:
            for name in names:
                bar.text(name)
                zip_file.extract(name, output_dir)
                bar()
    if delete_zip:
        try:
            zip_path.unlink()
        except OSError:
            warnings.warn(f"Failed to delete zip file '{zip_path}'", SiftWarning, stacklevel=2)
    return [output_dir / name for name in names if not name.endswith("/")]


def extract_parquet_footer(path: Path) -> tuple[bytes, int]:
    """Extract the Parquet footer bytes and compute the footer offset.

    Args:
        path: Path to the Parquet file.

    Returns:
        A tuple of (footer_bytes, footer_offset).

    Raises:
        ValueError: If the file is not a valid Parquet file.
    """
    with open(path, "rb") as f:
        f.seek(-8, 2)
        footer_tail = f.read(8)
        footer_len = struct.unpack("<I", footer_tail[:4])[0]
        magic = footer_tail[4:]
        if magic != b"PAR1":
            raise ValueError(f"Invalid Parquet file: missing magic bytes in {path}")
        f.seek(-(footer_len + 8), 2)
        footer_bytes = f.read(footer_len)
    return footer_bytes, os.path.getsize(path) - len(footer_bytes) - 8


def _write_import_gzip(destination: Path, source: Path, show_progress: bool = False) -> None:
    """Compress a single file without loading it into memory."""
    with _open_with_progress(source, title="Compressing", show_progress=show_progress) as src:
        with gzip.open(destination, "wb", compresslevel=6) as dst:
            shutil.copyfileobj(src, dst, length=1024 * 1024)


def _write_import_zip(archive: Path, paths: list[Path]) -> None:
    """Pack each file into the archive under its own file name."""
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zip_file:
        for path in paths:
            zip_file.write(path, arcname=path.name)
