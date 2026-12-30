"""Release checks for the Python client against a live Sift.

Each test is named after its release test case ID (TC-xx-nn). They cover what the unit tests
cannot: that the server accepts, imports, streams and exports the data the client sends. Run
them with SIFT_GRPC_URI, SIFT_REST_URI and SIFT_API_KEY set:

    uv run pytest -m integration -k sik

Each test that writes data creates its own ``sik-qe-<case>-<id>`` assets and archives them, with
their runs, at the end. None of them needs the NostromoLV426 data.
"""

from __future__ import annotations

import asyncio
import os
import time
import uuid
from datetime import datetime, timezone
from typing import TYPE_CHECKING, Iterator

import pandas as pd
import pytest
import requests

from sift_client import SiftClient, SiftConnectionConfig
from sift_client.sift_types.channel import ChannelDataType
from sift_client.sift_types.data_import import (
    CsvDataColumn,
    CsvImportConfig,
    CsvTimeColumn,
    DataImport,
    DataImportStatus,
    Hdf5DataColumn,
    Hdf5ImportConfig,
    TimeFormat,
)
from sift_client.sift_types.export import ExportOutputFormat
from sift_client.sift_types.job import JobStatus

if TYPE_CHECKING:
    from pathlib import Path

    from sift_client.sift_types.run import Run

pytestmark = pytest.mark.integration

IMPORT_TIMEOUT_SECS = 300
# How fast streamed points must be readable after the stream is flushed.
STREAM_VISIBLE_WITHIN_SECS = 10
# How fast an import with a bad time format must fail.
BAD_TIME_FORMAT_FAILS_WITHIN_SECS = 60

START_NS = 1_700_000_000_000_000_000  # 2023-11-14T22:13:20Z


def _name(case: str) -> str:
    return f"sik-qe-{case}-{uuid.uuid4().hex[:8]}"


@pytest.fixture
def asset_names(sift_client) -> Iterator[list[str]]:
    """Asset names a test creates. Each asset, and its runs, is archived after the test."""
    names: list[str] = []
    yield names
    for name in names:
        _archive_asset_quietly(sift_client, name)


def _archive_asset_quietly(sift_client, name: str) -> None:
    try:
        asset = sift_client.assets.find(name=name)
        if asset is not None:
            sift_client.assets.archive(asset, archive_runs=True)
    except Exception as error:  # cleanup must not hide the test's own failure
        print(f"cleanup of asset {name} failed: {error}")


def _write_csv(path: Path, channels: dict[str, list[float]], start_ns: int = START_NS) -> Path:
    """A CSV with a nanosecond time column and one column per channel, one row per second."""
    rows = len(next(iter(channels.values())))
    frame = pd.DataFrame({"time": [start_ns + i * 1_000_000_000 for i in range(rows)], **channels})
    frame.to_csv(path, index=False)
    return path


def _csv_config(
    asset_name: str, channels: list[str], run_name: str | None = None
) -> CsvImportConfig:
    return CsvImportConfig(
        asset_name=asset_name,
        run_name=run_name,
        time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
        data_columns=[
            CsvDataColumn(column=i + 2, name=name, data_type=ChannelDataType.DOUBLE)
            for i, name in enumerate(channels)
        ],
    )


def _wait(job, timeout_secs: int = IMPORT_TIMEOUT_SECS) -> DataImport:
    job.wait_until_complete(polling_interval_secs=1, timeout_secs=timeout_secs)
    return job.get_data_import()


def _succeeded(job) -> DataImport:
    data_import = _wait(job)
    assert data_import.status == DataImportStatus.SUCCEEDED, data_import.error_message
    assert job.job_status == JobStatus.FINISHED
    return data_import


def _read(sift_client, run: Run, names: list[str]) -> dict[str, pd.DataFrame]:
    channels = [sift_client.channels.find(name=name, run=run) for name in names]
    assert all(channels), (
        f"channels on run {run.name}: {[c.name for c in sift_client.channels.list_(run=run)]}"
    )
    return sift_client.channels.get_data(channels=channels, run=run, show_progress=False)


def _values(frame: pd.DataFrame) -> list[float]:
    return frame.iloc[:, 0].astype(float).tolist()


def _index_ns(frame: pd.DataFrame) -> list[int]:
    return [pd.Timestamp(ts).value for ts in frame.index]


def _run_is_open(sift_client, run_id: str) -> bool:
    """Whether a run is not stopped. stop_time tracks the data bounds, so it cannot tell.

    sift_client's Run has no stopped_date or is_stopped, so this reads the run over REST.
    """
    response = sift_client.rest_client.get(f"/api/v2/runs/{run_id}")
    response.raise_for_status()
    run = response.json()["run"]
    assert "isStopped" in run, f"GetRun has no isStopped field: {sorted(run)}"
    return not run["isStopped"] and run.get("stoppedDate") is None


class TestConnect:
    def _client_with_key(self, api_key: str) -> SiftClient:
        grpc_url = os.getenv("SIFT_GRPC_URI", "localhost:50051")
        rest_url = os.getenv("SIFT_REST_URI", "localhost:8080")
        return SiftClient(
            connection_config=SiftConnectionConfig(
                api_key=api_key,
                grpc_url=grpc_url,
                rest_url=rest_url,
                use_ssl=not ("localhost" in grpc_url or "localhost" in rest_url),
            )
        )

    def _assert_refused(self, api_key: str) -> None:
        import grpc

        client = self._client_with_key(api_key)
        with pytest.raises(grpc.RpcError) as ping_refused:
            client.ping.ping()
        assert ping_refused.value.code() == grpc.StatusCode.UNAUTHENTICATED
        with pytest.raises(grpc.RpcError) as list_refused:
            client.assets.list_(limit=1)
        assert list_refused.value.code() == grpc.StatusCode.UNAUTHENTICATED

        response = client.rest_client.get("/api/v1/ping")
        assert response.status_code == 401, response.text[:512]

    def test_tc_cn_02_bad_api_key_is_refused(self):
        """TC-CN-02: a key that was never issued gets an auth error over gRPC and REST, and no data."""
        self._assert_refused(f"sift-qe-not-a-key-{uuid.uuid4().hex}")

    def test_tc_cn_02_revoked_api_key_is_refused(self):
        """TC-CN-02: a revoked key is refused. sift_client cannot revoke keys, so the key comes from the env.

        Revoke a key in Manage and set SIK_REVOKED_API_KEY to it. A revocation can take a few
        minutes to apply everywhere, so use a key revoked a few minutes ago.
        """
        revoked = os.getenv("SIK_REVOKED_API_KEY")
        if not revoked:
            pytest.skip("Set SIK_REVOKED_API_KEY to a key revoked a few minutes ago.")
        self._assert_refused(revoked)


class TestImports:
    def test_tc_im_04_hdf5_import_with_a_manual_config(self, sift_client, tmp_path, asset_names):
        """TC-IM-04: an HDF5 file imports with a config built by hand, without detect_config."""
        h5py = pytest.importorskip("h5py")
        import numpy as np

        path = tmp_path / "sik.h5"
        with h5py.File(path, "w") as f:
            f["engine/time"] = np.array([START_NS + i * 1_000_000_000 for i in range(5)], np.int64)
            f["engine/rpm"] = np.array([1000.0, 1100.0, 1200.0, 1300.0, 1400.0])
            f["engine/temp"] = np.array([20.5, 21.0, 21.5, 22.0, 22.5], np.float32)

        asset_names.append(_name("im04"))
        config = Hdf5ImportConfig(
            asset_name=asset_names[0],
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[
                Hdf5DataColumn(
                    name="engine.rpm",
                    data_type=ChannelDataType.DOUBLE,
                    time_dataset="engine/time",
                    value_dataset="engine/rpm",
                ),
                Hdf5DataColumn(
                    name="engine.temp",
                    data_type=ChannelDataType.FLOAT,
                    units="C",
                    time_dataset="engine/time",
                    value_dataset="engine/temp",
                ),
            ],
        )
        data_import = _succeeded(
            sift_client.data_import.import_from_path(path, config=config, show_progress=False)
        )

        run = sift_client.data_import.get_run(data_import.id_)
        data = _read(sift_client, run, ["engine.rpm", "engine.temp"])
        assert _values(data["engine.rpm"]) == [1000.0, 1100.0, 1200.0, 1300.0, 1400.0]
        assert _values(data["engine.temp"]) == pytest.approx([20.5, 21.0, 21.5, 22.0, 22.5])
        expected_ns = [START_NS + i * 1_000_000_000 for i in range(5)]
        assert _index_ns(data["engine.rpm"]) == expected_ns
        assert _index_ns(data["engine.temp"]) == expected_ns
        temp = sift_client.channels.find(name="engine.temp", run=run)
        assert temp is not None
        assert temp.unit == "C"

    def test_tc_im_06_wrong_time_format_fails_fast(self, sift_client, tmp_path, asset_names):
        """TC-IM-06: RFC 3339 times imported as Unix nanoseconds fail within a minute and name the time."""
        path = tmp_path / "rfc3339.csv"
        first_time = "2024-01-01T00:00:00"
        times = pd.date_range(first_time, periods=50, freq="s", tz="UTC")
        pd.DataFrame(
            {"time": [t.strftime("%Y-%m-%dT%H:%M:%S.%fZ") for t in times], "v": range(50)}
        ).to_csv(path, index=False)

        asset_names.append(_name("im06"))
        started = time.monotonic()
        # The server can refuse the file at upload, or accept it and fail the import job.
        upload_error: requests.HTTPError | None = None
        try:
            job = sift_client.data_import.import_from_path(
                path, config=_csv_config(asset_names[0], ["v"]), show_progress=False
            )
        except requests.HTTPError as error:
            upload_error = error
            job = None

        if upload_error is not None:
            response = upload_error.response
            assert response is not None, f"the upload failed without a response: {upload_error}"
            assert response.status_code in (400, 422), (
                f"the upload must be refused as invalid input: {upload_error}"
            )
            message = response.text
        else:
            assert job is not None
            data_import = _wait(job, timeout_secs=BAD_TIME_FORMAT_FAILS_WITHIN_SECS)
            assert data_import.status == DataImportStatus.FAILED, (
                "an import with the wrong time format must fail"
            )
            assert job.job_status == JobStatus.FAILED
            message = data_import.error_message or ""
        elapsed = time.monotonic() - started

        assert elapsed < BAD_TIME_FORMAT_FAILS_WITHIN_SECS, f"failed after {elapsed:.0f}s"
        assert first_time in message, f"the error should name the bad time value: {message!r}"
        assert "format" in message.lower(), f"the error should name the time format: {message!r}"

    def test_tc_im_07_second_file_into_an_open_run(self, sift_client, tmp_path, asset_names):
        """TC-IM-07: run.import_data adds a second file to a run that leave_run_open kept open."""
        asset_names.append(_name("im07"))
        run_name = _name("im07-run")

        first = _write_csv(tmp_path / "first.csv", {"pressure": [1.0, 2.0, 3.0]})
        first_import = _succeeded(
            sift_client.data_import.import_from_path(
                first,
                config=_csv_config(asset_names[0], ["pressure"], run_name=run_name),
                leave_run_open=True,
                show_progress=False,
            )
        )
        run = sift_client.data_import.get_run(first_import.id_)
        assert _run_is_open(sift_client, run.id_), "leave_run_open keeps the run open"

        second = _write_csv(
            tmp_path / "second.csv", {"flow": [10.0, 20.0, 30.0]}, START_NS + 10_000_000_000
        )
        second_import = _succeeded(
            run.import_data(
                second,
                config=_csv_config(asset_names[0], ["flow"]),
                leave_run_open=True,
                show_progress=False,
            )
        )
        assert sift_client.data_import.get_run(second_import.id_).id_ == run.id_, (
            "both files land in one run"
        )
        assert _run_is_open(sift_client, run.id_), "the run is still open"

        data = _read(sift_client, run, ["pressure", "flow"])
        assert _values(data["pressure"]) == [1.0, 2.0, 3.0]
        assert _values(data["flow"]) == [10.0, 20.0, 30.0]

        run.stop()
        assert not _run_is_open(sift_client, run.id_), "run.stop() stops the run"

    def test_tc_py_02_gzip_import_matches_an_uncompressed_import(
        self, sift_client, tmp_path, asset_names
    ):
        """TC-PY-02: a single file imported with compression="gzip" holds the same data as without it."""
        values = [float(v) for v in range(200)]
        path = _write_csv(tmp_path / "plain.csv", {"v": values})

        imports = {}
        for compression in (None, "gzip"):
            # Separate assets, so one import's points cannot answer the other's read.
            asset = _name(f"py02-{compression or 'plain'}")
            asset_names.append(asset)
            imports[compression] = _succeeded(
                sift_client.data_import.import_from_path(
                    path,
                    config=_csv_config(asset, ["v"]),
                    compression=compression,
                    show_progress=False,
                )
            )

        frames = {
            compression: _read(sift_client, sift_client.data_import.get_run(di.id_), ["v"])["v"]
            for compression, di in imports.items()
        }
        assert _values(frames["gzip"]) == _values(frames[None]) == values
        assert _index_ns(frames["gzip"]) == _index_ns(frames[None])

    def test_tc_py_01_ch10_import_with_and_without_scale_values(self, sift_client, asset_names):
        """TC-PY-01: a Chapter 10 file imports both raw and scaled. Needs a real .ch10 file.

        Set SIK_CH10_FILE to a Chapter 10 recording with TMATS conversions. The scaled import
        must differ from the raw one for at least one channel.
        """
        ch10 = os.getenv("SIK_CH10_FILE")
        if not ch10:
            pytest.skip("Set SIK_CH10_FILE to a Chapter 10 recording with TMATS conversions.")
        from sift_client.sift_types.data_import import Ch10ImportConfig

        results = {}
        for scale in (False, True):
            asset = _name(f"py01-{'scaled' if scale else 'raw'}")
            asset_names.append(asset)
            data_import = _succeeded(
                sift_client.data_import.import_from_path(
                    ch10,
                    config=Ch10ImportConfig(asset_name=asset, scale_values=scale),
                    show_progress=False,
                )
            )
            run = sift_client.data_import.get_run(data_import.id_)
            channels = sift_client.channels.list_(run=run)
            assert channels, "a Chapter 10 import creates channels"
            results[scale] = (run, channels)

        raw_run, raw_channels = results[False]
        scaled_run, scaled_channels = results[True]
        assert sorted(c.name for c in raw_channels) == sorted(c.name for c in scaled_channels)
        # Raw words are often integers and scaled values floats, so compare every channel.
        scaled_by_name = {c.name: c for c in scaled_channels}
        differs = False
        for channel in raw_channels:
            scaled = scaled_by_name[channel.name]
            raw_frame = sift_client.channels.get_data(
                channels=[channel], run=raw_run, limit=50, show_progress=False
            ).get(channel.name)
            scaled_frame = sift_client.channels.get_data(
                channels=[scaled], run=scaled_run, limit=50, show_progress=False
            ).get(channel.name)
            if raw_frame is None or scaled_frame is None or raw_frame.empty:
                continue
            raw_values = raw_frame.iloc[:, 0].tolist()
            scaled_values = scaled_frame.iloc[:, 0].tolist()
            if raw_values != scaled_values:
                differs = True
                break
        assert differs, "scale_values=True should apply TMATS conversions to at least one channel"


class TestExports:
    def test_tc_ex_02_export_asset_by_time_range_to_parquet(
        self, sift_client, tmp_path, asset_names
    ):
        """TC-EX-02: a Parquet export of an asset by time range holds only that range, with the same values."""
        pq = pytest.importorskip("pyarrow.parquet")

        values = [float(v) for v in range(20)]
        path = _write_csv(tmp_path / "range.csv", {"speed": values})
        asset_names.append(_name("ex02"))
        data_import = _succeeded(
            sift_client.data_import.import_from_path(
                path, config=_csv_config(asset_names[0], ["speed"]), show_progress=False
            )
        )
        asset = sift_client.assets.get(
            asset_id=sift_client.data_import.get_run(data_import.id_).asset_ids[0]
        )

        start = pd.Timestamp(START_NS + 5_000_000_000, tz="UTC").to_pydatetime()
        stop = pd.Timestamp(START_NS + 9_000_000_000, tz="UTC").to_pydatetime()
        job = sift_client.data_export.export(
            output_format=ExportOutputFormat.PARQUET,
            assets=[asset],
            start_time=start,
            stop_time=stop,
        )
        files = job.wait_and_download(
            output_dir=tmp_path / "export", timeout_secs=IMPORT_TIMEOUT_SECS
        )
        parquet_files = [f for f in files if f.suffix == ".parquet"]
        assert parquet_files, f"no Parquet file in the export: {[f.name for f in files]}"

        exported: list[float] = []
        for parquet_file in sorted(parquet_files):
            table = pq.read_table(parquet_file).to_pandas()
            speed_columns = [c for c in table.columns if "speed" in str(c)]
            assert speed_columns, f"no speed column in {parquet_file.name}: {list(table.columns)}"
            exported += table[speed_columns[0]].dropna().astype(float).tolist()
        # The stop time may be inclusive or exclusive.
        assert exported in (values[5:9], values[5:10]), f"seconds 5 to 9 expected: {exported}"


async def _stream(
    sift_client, asset_name: str, channel: str, points: list[tuple[datetime, float]]
) -> float:
    """Streams the points and returns the time.monotonic() after the stream is flushed."""
    from sift_client.resources.ingestion import StreamingMode, TracingConfig
    from sift_client.sift_types.ingestion import ChannelConfig, FlowConfig, IngestionConfigCreate

    flow = FlowConfig(
        name="sik-qe", channels=[ChannelConfig(name=channel, data_type=ChannelDataType.DOUBLE)]
    )
    async with await sift_client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=asset_name, flows=[flow]),
        streaming_mode=StreamingMode.LIVE_ONLY,
        tracing_config=TracingConfig.disabled(),
    ) as stream:
        for timestamp, value in points:
            await stream.send(flow.as_flow(timestamp=timestamp, values={channel: value}))
    return time.monotonic()


async def _poll_points(
    sift_client, asset_name: str, channel_name: str, start, end, expected: int, within_secs: float
) -> tuple[pd.DataFrame, float]:
    """Polls until the channel has the expected points. Returns the frame and when it had them."""
    deadline = time.monotonic() + within_secs
    frame = pd.DataFrame()
    channel = None
    while time.monotonic() < deadline:
        if channel is None:
            asset = sift_client.assets.find(name=asset_name)
            channel = (
                sift_client.channels.find(name=channel_name, asset=asset.id_) if asset else None
            )
        if channel is not None:
            data = sift_client.channels.get_data(
                channels=[channel],
                start_time=start,
                end_time=end,
                ignore_cache=True,
                show_progress=False,
            )
            frame = data.get(channel_name, pd.DataFrame())
            if len(frame) >= expected:
                return frame, time.monotonic()
        await asyncio.sleep(0.5)
    return frame, time.monotonic()


class TestStreaming:
    @pytest.fixture(autouse=True)
    def _bindings(self):
        pytest.importorskip("sift_stream_bindings")

    @pytest.mark.asyncio
    async def test_tc_st_01_live_only_points_are_readable_within_10_seconds(
        self, sift_client, asset_names
    ):
        """TC-ST-01: points streamed in LIVE_ONLY mode can be read within 10 seconds, to the nanosecond."""
        asset_names.append(_name("st01"))
        channel = "sik.qe.live"
        base = pd.Timestamp.now(tz="UTC").floor("s")
        # Sub-microsecond offsets, so a client or server that keeps only microseconds fails the check.
        points = [
            (base + pd.Timedelta(i * 250_000_000 + 123_789, unit="ns"), float(i)) for i in range(4)
        ]

        flushed_at = await _stream(sift_client, asset_names[0], channel, points)
        frame, seen_at = await _poll_points(
            sift_client,
            asset_names[0],
            channel,
            base - pd.Timedelta(seconds=1),
            base + pd.Timedelta(seconds=2),
            expected=len(points),
            within_secs=STREAM_VISIBLE_WITHIN_SECS + 5,
        )
        visible_after = seen_at - flushed_at

        assert len(frame) == len(points), f"read back {len(frame)} of {len(points)} points"
        assert visible_after <= STREAM_VISIBLE_WITHIN_SECS, (
            f"points took {visible_after:.1f}s to appear"
        )
        assert _values(frame) == [value for _, value in points]
        assert _index_ns(frame) == [pd.Timestamp(ts).value for ts, _ in points], (
            "timestamps keep full precision"
        )

    @pytest.mark.asyncio
    async def test_tc_py_04_timestamps_before_1970_stream_and_read_back(
        self, sift_client, asset_names
    ):
        """TC-PY-04: timestamps before 1970 stream without OverflowError and keep full precision."""
        asset_names.append(_name("py04"))
        channel = "sik.qe.pre1970"
        points = [
            (datetime(1969, 12, 31, 23, 59, 59, 500000, tzinfo=timezone.utc), 1.0),
            (pd.Timestamp("1969-07-20T20:17:40.123456789Z"), 2.0),
            (datetime(1950, 1, 1, tzinfo=timezone.utc), 3.0),
        ]
        await _stream(sift_client, asset_names[0], channel, points)

        frame, _ = await _poll_points(
            sift_client,
            asset_names[0],
            channel,
            pd.Timestamp("1949-12-31T00:00:00Z"),
            pd.Timestamp("1970-01-01T00:00:01Z"),
            expected=len(points),
            within_secs=60,
        )
        assert len(frame) == len(points), f"read back {len(frame)} of {len(points)} points"
        expected = sorted((pd.Timestamp(ts).value, value) for ts, value in points)
        assert list(zip(_index_ns(frame), _values(frame))) == expected
