from __future__ import annotations

import zipfile
from unittest.mock import MagicMock

import pytest
from requests import HTTPError, Request, Response

from sift_client._internal.util.file import (
    _write_import_zip,
    download_file,
    read_url_bytes,
    upload_file,
)
from sift_client.transport.rest_transport import DEFAULT_REST_TIMEOUT, RestClient, RestConfig


@pytest.fixture
def upload_request(tmp_path):
    path = tmp_path / "data.csv"
    path.write_text("time,value\n11/02/2026,1\n")
    response = Response()
    response.status_code = 400
    response.reason = "Bad Request"
    response.url = "https://example.test/api/v2/data-imports:upload/import-id"
    response.request = Request("POST", response.url).prepare()
    response.encoding = "utf-8"
    rest_client = MagicMock()
    rest_client.post.return_value = response
    return path, rest_client, response


class TestUploadFile:
    @pytest.mark.parametrize(
        ("configured", "expected"),
        [
            (DEFAULT_REST_TIMEOUT, (DEFAULT_REST_TIMEOUT, 300.0)),
            (60, (60, 300.0)),
            (10, (10, 300.0)),
            (600, (600, 600)),
            ((5, 30), (5, 300.0)),
            ((5, 600), (5, 600)),
            (None, None),
        ],
    )
    def test_gzip_read_timeout(self, upload_request, monkeypatch, configured, expected):
        path, _, response = upload_request
        response.status_code = 200
        response._content = b'{"jobId":"job-id"}'
        client = RestClient(RestConfig(base_url="https://example.test", request_timeout=configured))
        request = MagicMock(return_value=response)
        monkeypatch.setattr(client._client._session, "request", request)

        upload_file(response.url, path, rest_client=client, content_encoding="gzip")

        assert request.call_args.kwargs.get("timeout") == expected
        assert client.request_timeout == configured

    def test_http_error_includes_server_body(self, upload_request):
        path, rest_client, response = upload_request
        response._content = b"failed to parse row 20: parsing time"

        with pytest.raises(HTTPError, match="Server response: failed to parse row 20"):
            upload_file(response.url, path, rest_client=rest_client)

    def test_success_returns_parsed_json(self, upload_request):
        path, rest_client, response = upload_request
        response.status_code = 200
        response.reason = "OK"
        response._content = b'{"jobId":"job-id"}'

        result = upload_file(response.url, path, rest_client=rest_client)

        assert result == {"jobId": "job-id"}
        rest_client.post.assert_called_once()


class _FakeResponse:
    """Minimal ``requests.Response`` stand-in for the streamed-download tests."""

    def __init__(self, chunks: list[bytes]):
        self._chunks = chunks
        self.headers: dict[str, str] = {}

    def raise_for_status(self) -> None: ...

    def iter_content(self, chunk_size: int):
        return iter(self._chunks)

    @property
    def content(self) -> bytes:
        return b"".join(self._chunks)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False


def _install_rest_client_stub(response: _FakeResponse) -> tuple[MagicMock, dict]:
    """Return a rest_client mock whose ``.get(...)`` records call kwargs."""
    captured: dict = {}
    rest_client = MagicMock()

    def _fake_get(url, **kwargs):
        captured["url"] = url
        captured.update(kwargs)
        return response

    rest_client.get.side_effect = _fake_get
    return rest_client, captured


class TestDownloadFileExtraHeaders:
    """``extra_headers`` merges on top of the internal ``Authorization: None``
    strip so callers can override the Host header (or add a range, etc.) for
    presigned URLs whose signature covers a specific ``Host`` distinct from the
    URL's authority. Without this the caller has to bypass ``download_file``
    entirely for signed-URL edge cases (e.g. local minio via a container-
    internal alias) and reimplement streaming + auth stripping from scratch.
    """

    def test_no_extra_headers_strips_only_authorization(self, tmp_path):
        rest_client, captured = _install_rest_client_stub(_FakeResponse([b"hello ", b"world"]))
        target = tmp_path / "out.bin"

        download_file(
            "https://example.com/file?sig=1",
            target,
            rest_client=rest_client,
        )

        assert captured["headers"] == {"Authorization": None}
        assert target.read_bytes() == b"hello world"

    def test_extra_headers_are_forwarded(self, tmp_path):
        rest_client, captured = _install_rest_client_stub(_FakeResponse([b"payload"]))
        target = tmp_path / "out.bin"

        download_file(
            "https://example.com/file?sig=1",
            target,
            rest_client=rest_client,
            extra_headers={"Host": "signed.example.com", "X-Trace": "abc"},
        )

        assert captured["headers"] == {
            "Authorization": None,
            "Host": "signed.example.com",
            "X-Trace": "abc",
        }
        assert target.read_bytes() == b"payload"

    def test_extra_headers_can_override_authorization_strip(self, tmp_path):
        # The strip is a default, not a hard invariant -- if a caller has a
        # concrete reason to pass an Authorization on the download request
        # (e.g. a proxy-scoped bearer), let their value win.
        rest_client, captured = _install_rest_client_stub(_FakeResponse([b"payload"]))
        target = tmp_path / "out.bin"

        download_file(
            "https://example.com/file?sig=1",
            target,
            rest_client=rest_client,
            extra_headers={"Authorization": "Bearer proxy-token"},
        )

        assert captured["headers"]["Authorization"] == "Bearer proxy-token"


class TestReadUrlBytes:
    def test_returns_body_without_session_auth(self):
        rest_client, captured = _install_rest_client_stub(_FakeResponse([b"hello ", b"world"]))

        data = read_url_bytes("https://example.test/signed", rest_client=rest_client)

        assert data == b"hello world"
        assert captured["url"] == "https://example.test/signed"
        assert captured["headers"] == {"Authorization": None}


class TestWriteImportZip:
    def test_packs_each_file_under_its_name(self, tmp_path):
        first = tmp_path / "a.csv"
        second = tmp_path / "nested" / "b.csv"
        second.parent.mkdir()
        first.write_text("a")
        second.write_text("b")
        archive = tmp_path / "batch.zip"

        _write_import_zip(archive, [first, second])

        with zipfile.ZipFile(archive) as zip_file:
            assert zip_file.read("a.csv") == b"a"
            assert zip_file.read("b.csv") == b"b"
