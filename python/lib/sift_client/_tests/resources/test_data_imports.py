"""Unit tests for data import config models and helpers."""

from __future__ import annotations

import asyncio
import gzip
import uuid
import warnings
from datetime import datetime, timezone
from pathlib import Path
from typing import TYPE_CHECKING, cast
from unittest.mock import AsyncMock, MagicMock, call, patch

import pandas as pd
import pytest
from google.protobuf.timestamp_pb2 import Timestamp
from requests import Request
from sift.common.type.v1.channel_config_pb2 import ChannelConfig as ChannelConfigProto
from sift.data_imports.v2 import data_imports_pb2
from sift.data_imports.v2.data_imports_pb2 import (
    DATA_IMPORT_STATUS_FAILED,
    DATA_IMPORT_STATUS_SUCCEEDED,
    DATA_IMPORT_STATUS_UNSPECIFIED,
    TIME_FORMAT_ABSOLUTE_RFC3339,
    TIME_FORMAT_RELATIVE_SECONDS,
    TIME_FORMAT_UNSPECIFIED,
    CsvConfig,
    DetectConfigResponse,
    ParquetColumn,
    ParquetConfig,
    ParquetFlatDatasetConfig,
    ParquetSingleChannelPerRowConfig,
)
from sift.data_imports.v2.data_imports_pb2 import CsvTimeColumn as CsvTimeColumnProto
from sift.data_imports.v2.data_imports_pb2 import DataImport as DataImportProto
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetDataColumn as ParquetDataColumnProto,
)
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetTimeColumn as ParquetTimeColumnProto,
)

from sift_client._internal.low_level_wrappers.data_imports import DataImportsLowLevelClient
from sift_client._internal.util.data_imports import (
    parse_parquet_detect_response,
    resolve_data_type_key,
)
from sift_client._internal.util.time_column import infer_time_column
from sift_client._tests.sift_types.channel_time import assert_axis_matches_channel
from sift_client.resources import DataImportAPI, DataImportAPIAsync
from sift_client.sift_types.channel import ChannelBitFieldElement, ChannelDataType
from sift_client.sift_types.data_import import (
    Ch10ImportConfig,
    Ch10ParseErrorPolicy,
    CsvDataColumn,
    CsvImportConfig,
    CsvTimeColumn,
    DataImport,
    DataImportStatus,
    DataTypeKey,
    Hdf5DataColumn,
    Hdf5ImportConfig,
    McapComplexTypesImportMode,
    McapDataColumn,
    McapImportConfig,
    McapParseErrorPolicy,
    ParquetDataColumn,
    ParquetFlatDatasetImportConfig,
    ParquetSingleChannelConfig,
    ParquetSingleChannelPerRowImportConfig,
    ParquetTimeColumn,
    TdmsDataColumn,
    TdmsImportConfig,
    TimeFormat,
    UlogDataColumn,
    UlogImportConfig,
    UlogParseErrorPolicy,
)
from sift_client.sift_types.job import Job, JobStatus, JobType
from sift_client.sift_types.run import Run

if TYPE_CHECKING:
    from sift.common.type.v1.channel_data_type_pb2 import (
        ChannelDataType as ChannelDataTypeProto,
    )
    from sift.data_imports.v2.data_imports_pb2 import (
        DataImportStatus as DataImportStatusProto,
    )
    from sift.data_imports.v2.data_imports_pb2 import (
        TimeFormat as TimeFormatProto,
    )


@pytest.mark.integration
def test_client_binding(sift_client):
    assert sift_client.data_import
    assert isinstance(sift_client.data_import, DataImportAPI)
    assert sift_client.async_.data_import
    assert isinstance(sift_client.async_.data_import, DataImportAPIAsync)


@pytest.fixture
def csv_config():
    return CsvImportConfig(
        asset_name="test_asset",
        run_name="test_run",
        time_column=CsvTimeColumn(
            column=1,
            format=TimeFormat.ABSOLUTE_RFC3339,
        ),
        data_columns=[
            CsvDataColumn(column=2, name="cpu_util", data_type=ChannelDataType.DOUBLE),
            CsvDataColumn(column=3, name="status_flags", data_type=ChannelDataType.INT_32),
            CsvDataColumn(column=4, name="temperature", data_type=ChannelDataType.FLOAT),
        ],
    )


@pytest.fixture
def parquet_config():
    return ParquetFlatDatasetImportConfig(
        asset_name="test_asset",
        run_name="test_run",
        time_column=ParquetTimeColumn(
            path="timestamp", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS
        ),
        data_columns=[
            ParquetDataColumn(path="cpu_util", name="cpu_util", data_type=ChannelDataType.DOUBLE),
            ParquetDataColumn(
                path="status_flags", name="status_flags", data_type=ChannelDataType.INT_32
            ),
            ParquetDataColumn(
                path="temperature", name="temperature", data_type=ChannelDataType.FLOAT
            ),
        ],
    )


class TestGetItem:
    def test_csv_getitem(self, csv_config):
        col = csv_config["cpu_util"]
        assert col.name == "cpu_util"
        assert col.data_type == ChannelDataType.DOUBLE

    def test_csv_getitem_not_found(self, csv_config):
        with pytest.raises(KeyError, match="nonexistent"):
            csv_config["nonexistent"]

    def test_csv_getitem_mutate(self, csv_config):
        csv_config["status_flags"].data_type = ChannelDataType.STRING
        assert csv_config.data_columns[1].data_type == ChannelDataType.STRING

    def test_parquet_getitem(self, parquet_config):
        col = parquet_config["temperature"]
        assert col.name == "temperature"
        assert col.data_type == ChannelDataType.FLOAT

    def test_parquet_getitem_not_found(self, parquet_config):
        with pytest.raises(KeyError, match="nonexistent"):
            parquet_config["nonexistent"]

    def test_parquet_getitem_mutate(self, parquet_config):
        parquet_config["cpu_util"].name = "cpu_utilization"
        assert parquet_config.data_columns[0].name == "cpu_utilization"


class TestTimeColumnValidation:
    def test_csv_relative_time_requires_start_time(self):
        with pytest.raises(ValueError, match="relative_start_time"):
            CsvTimeColumn(
                column=1,
                format=TimeFormat.RELATIVE_NANOSECONDS,
            )

    def test_csv_relative_time_with_start_time(self):
        col = CsvTimeColumn(
            column=1,
            format=TimeFormat.RELATIVE_NANOSECONDS,
            relative_start_time=datetime(2026, 1, 1, tzinfo=timezone.utc),
        )
        assert col.relative_start_time is not None

    def test_parquet_relative_time_requires_start_time(self):
        with pytest.raises(ValueError, match="relative_start_time"):
            ParquetTimeColumn(
                path="timestamp",
                format=TimeFormat.RELATIVE_SECONDS,
            )

    def test_parquet_relative_time_with_start_time(self):
        col = ParquetTimeColumn(
            path="timestamp",
            format=TimeFormat.RELATIVE_SECONDS,
            relative_start_time=datetime(2026, 1, 1, tzinfo=timezone.utc),
        )
        assert col.relative_start_time is not None

    def test_absolute_time_does_not_require_start_time(self):
        col = CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339)
        assert col.relative_start_time is None


class TestTdmsConfig:
    def test_to_proto(self):
        config = TdmsImportConfig(
            asset_name="my_asset",
            run_name="run1",
            run_id="run_123",
            start_time_override=datetime(2026, 1, 1, tzinfo=timezone.utc),
            import_file_properties=True,
        )
        proto = config._to_proto()
        assert proto.asset_name == "my_asset"
        assert proto.run_id == "run_123"
        assert proto.import_file_properties is True
        assert proto.HasField("start_time_override")

    def test_to_proto_optional_fields_unset(self):
        config = TdmsImportConfig(asset_name="my_asset", run_name="run1")
        proto = config._to_proto()
        assert proto.run_name == "run1"
        assert proto.run_id == ""
        assert not proto.HasField("start_time_override")
        assert proto.import_file_properties is False

    def test_run_id_takes_precedence(self):
        config = TdmsImportConfig(asset_name="a", run_name="ignored", run_id="run_123")
        proto = config._to_proto()
        assert proto.run_id == "run_123"

    def test_custom_time_format_rejected(self):
        config = TdmsImportConfig(asset_name="a", time_format=TimeFormat.CUSTOM)
        with pytest.raises(ValueError, match="only supported for CSV and Parquet"):
            config._to_proto()


class TestHdf5Config:
    def test_to_proto(self):
        config = Hdf5ImportConfig(
            asset_name="my_asset",
            run_name="run1",
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[
                Hdf5DataColumn(
                    time_dataset="/time",
                    value_dataset="/voltage",
                    name="voltage",
                    data_type=ChannelDataType.DOUBLE,
                    units="V",
                    description="Voltage reading",
                ),
            ],
        )
        proto = config._to_proto()
        assert proto.asset_name == "my_asset"
        assert len(proto.data) == 1
        assert proto.data[0].time_dataset == "/time"
        assert proto.data[0].value_dataset == "/voltage"
        assert proto.data[0].channel_config.name == "voltage"
        assert proto.data[0].channel_config.units == "V"
        assert proto.data[0].channel_config.description == "Voltage reading"

    def test_to_proto_compound_fields(self):
        config = Hdf5ImportConfig(
            asset_name="my_asset",
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[
                Hdf5DataColumn(
                    time_dataset="/data",
                    value_dataset="/data",
                    name="current",
                    data_type=ChannelDataType.FLOAT,
                    time_field="ts",
                    value_field="val",
                ),
            ],
        )
        proto = config._to_proto()
        assert proto.data[0].time_field == "ts"
        assert proto.data[0].value_field == "val"

    def test_to_proto_compound_fields_unset(self):
        config = Hdf5ImportConfig(
            asset_name="my_asset",
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[
                Hdf5DataColumn(
                    time_dataset="/time",
                    value_dataset="/voltage",
                    name="voltage",
                    data_type=ChannelDataType.DOUBLE,
                ),
            ],
        )
        proto = config._to_proto()
        assert not proto.data[0].HasField("time_field")
        assert not proto.data[0].HasField("value_field")

    def test_to_proto_multiple_datasets(self):
        config = Hdf5ImportConfig(
            asset_name="my_asset",
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[
                Hdf5DataColumn(
                    time_dataset="/time",
                    value_dataset="/voltage",
                    name="voltage",
                    data_type=ChannelDataType.DOUBLE,
                ),
                Hdf5DataColumn(
                    time_dataset="/time",
                    value_dataset="/current",
                    value_index=1,
                    name="current",
                    data_type=ChannelDataType.FLOAT,
                ),
            ],
        )
        proto = config._to_proto()
        assert len(proto.data) == 2
        assert proto.data[1].value_dataset == "/current"
        assert proto.data[1].value_index == 1

    def test_relative_time_requires_start_time(self):
        with pytest.raises(ValueError, match="relative_start_time"):
            Hdf5ImportConfig(
                asset_name="my_asset",
                time_format=TimeFormat.RELATIVE_SECONDS,
                data=[],
            )

    def test_relative_time_with_start_time(self):
        config = Hdf5ImportConfig(
            asset_name="my_asset",
            time_format=TimeFormat.RELATIVE_SECONDS,
            relative_start_time=datetime(2026, 1, 1, tzinfo=timezone.utc),
            data=[],
        )
        proto = config._to_proto()
        assert proto.HasField("relative_start_time")

    def test_absolute_time_no_start_time_required(self):
        config = Hdf5ImportConfig(
            asset_name="my_asset",
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[],
        )
        assert config.relative_start_time is None
        proto = config._to_proto()
        assert not proto.HasField("relative_start_time")

    def test_missing_time_format_raises_on_to_proto(self):
        """HDF5 timestamps aren't self-describing, so an unset time_format
        must fail loudly at upload rather than be silently defaulted.
        """
        config = Hdf5ImportConfig(asset_name="my_asset", data=[])
        assert config.time_format is None
        with pytest.raises(ValueError, match="time_format is required"):
            config._to_proto()


class TestUlogConfig:
    def _config(self):
        return UlogImportConfig(
            asset_name="my_asset",
            run_name="run1",
            data=[
                UlogDataColumn(
                    message_name="sensor_accel",
                    field_name="x",
                    name="sensor_accel_0.x",
                    data_type=ChannelDataType.FLOAT,
                ),
                UlogDataColumn(
                    message_name="vehicle_status",
                    field_name="nav_state",
                    name="nav_state",
                    data_type=ChannelDataType.UINT_32,
                    units="enum",
                    description="navigation state",
                ),
            ],
            info_keys=["ver_sw"],
            param_keys=["BAT1_CAPACITY"],
            parse_error_policy=UlogParseErrorPolicy.IGNORE_ERROR,
        )

    def test_to_proto(self):
        proto = self._config()._to_proto()
        assert proto.asset_name == "my_asset"
        assert proto.run_name == "run1"
        assert len(proto.data) == 2
        assert proto.data[0].message_name == "sensor_accel"
        assert proto.data[0].instance == 0
        assert proto.data[0].field_name == "x"
        assert proto.data[0].channel_config.name == "sensor_accel_0.x"
        assert proto.data[1].message_name == "vehicle_status"
        assert proto.data[1].field_name == "nav_state"
        assert proto.data[1].channel_config.name == "nav_state"
        assert proto.data[1].channel_config.units == "enum"
        assert list(proto.info_keys) == ["ver_sw"]
        assert list(proto.param_keys) == ["BAT1_CAPACITY"]

    def test_to_proto_defaults(self):
        """An empty config imports all channels; the default policy fails on error."""
        from sift.data_imports.v2.data_imports_pb2 import (
            ULOG_PARSE_ERROR_POLICY_FAIL_ON_ERROR,
        )

        proto = UlogImportConfig(asset_name="a")._to_proto()
        assert len(proto.data) == 0
        assert proto.run_id == ""
        assert proto.parse_error_policy == ULOG_PARSE_ERROR_POLICY_FAIL_ON_ERROR
        assert not proto.HasField("relative_start_time")

    def test_relative_start_time_round_trips(self):
        config = UlogImportConfig(
            asset_name="a",
            relative_start_time=datetime(2026, 1, 1, tzinfo=timezone.utc),
        )
        proto = config._to_proto()
        assert proto.HasField("relative_start_time")
        restored = UlogImportConfig._from_proto(proto)
        assert restored.relative_start_time == config.relative_start_time

    def test_relative_start_time_round_trips_nanoseconds(self):
        config = UlogImportConfig(
            asset_name="a",
            relative_start_time=pd.Timestamp("2026-01-01T00:00:00.000000001Z"),
        )
        proto = config._to_proto()
        assert proto.relative_start_time.nanos == 1
        restored = UlogImportConfig._from_proto(proto)
        assert isinstance(restored.relative_start_time, pd.Timestamp)
        assert restored.relative_start_time == config.relative_start_time

    def test_from_proto_round_trip(self):
        config = self._config()
        restored = UlogImportConfig._from_proto(config._to_proto())
        assert restored.asset_name == config.asset_name
        assert restored.run_name == config.run_name
        assert restored.info_keys == config.info_keys
        assert restored.param_keys == config.param_keys
        assert restored.parse_error_policy == UlogParseErrorPolicy.IGNORE_ERROR
        assert len(restored.data) == 2
        assert restored.data[1].message_name == "vehicle_status"
        assert restored.data[1].instance == 0
        assert restored.data[1].field_name == "nav_state"
        assert restored.data[1].name == "nav_state"
        assert restored.data[1].data_type == ChannelDataType.UINT_32
        assert restored.data[1].units == "enum"

    def test_run_id_takes_precedence(self):
        proto = UlogImportConfig(asset_name="a", run_name="ignored", run_id="run_123")._to_proto()
        assert proto.run_id == "run_123"

    def test_channel_derived_from_selector(self):
        col = UlogDataColumn(
            message_name="sensor_accel",
            instance=1,
            field_name="x",
            data_type=ChannelDataType.FLOAT,
        )
        assert col.default_channel_name == "sensor_accel_1.x"

    def test_nonzero_instance_round_trips_through_proto(self):
        config = UlogImportConfig(
            asset_name="a",
            data=[
                UlogDataColumn(
                    message_name="sensor_accel",
                    instance=1,
                    field_name="x",
                    data_type=ChannelDataType.FLOAT,
                )
            ],
        )
        proto = config._to_proto()
        assert proto.data[0].instance == 1
        restored = UlogImportConfig._from_proto(proto)
        assert restored.data[0].instance == 1
        assert restored.data[0].name == "sensor_accel_1.x"

    def test_log_message_channel_is_message_name(self):
        col = UlogDataColumn(message_name="log_messages_5", data_type=ChannelDataType.STRING)
        assert col.default_channel_name == "log_messages_5"
        assert col.name == "log_messages_5"
        proto_data = UlogImportConfig(asset_name="a", data=[col])._to_proto().data[0]
        assert proto_data.message_name == "log_messages_5"
        assert proto_data.instance == 0
        assert proto_data.field_name == ""

    def test_name_defaults_to_channel(self):
        col = UlogDataColumn(
            message_name="sensor_accel", field_name="x", data_type=ChannelDataType.FLOAT
        )
        assert col.name == "sensor_accel_0.x"

    def test_explicit_name_overrides_channel(self):
        col = UlogDataColumn(
            message_name="vehicle_status",
            field_name="nav_state",
            name="nav_state",
            data_type=ChannelDataType.UINT_32,
        )
        assert col.name == "nav_state"

    def test_getitem(self):
        col = self._config()["nav_state"]
        assert col.default_channel_name == "vehicle_status_0.nav_state"

    def test_getitem_not_found(self):
        with pytest.raises(KeyError, match="nonexistent"):
            self._config()["nonexistent"]


class TestMcapConfig:
    def _config(self):
        return McapImportConfig(
            asset_name="my_asset",
            run_name="run1",
            data=[
                McapDataColumn(
                    topic="/imu/data",
                    field_path="orientation.x",
                    data_type=ChannelDataType.DOUBLE,
                ),
                McapDataColumn(
                    topic="/battery",
                    field_path="voltage",
                    name="battery_voltage",
                    data_type=ChannelDataType.FLOAT,
                    units="V",
                    description="pack voltage",
                ),
            ],
            metadata_records=["calibration"],
            parse_error_policy=McapParseErrorPolicy.IGNORE_ERROR,
            complex_types_import_mode=McapComplexTypesImportMode.STRING,
        )

    def test_to_proto(self):
        proto = self._config()._to_proto()
        assert proto.asset_name == "my_asset"
        assert proto.run_name == "run1"
        assert len(proto.data) == 2
        assert proto.data[0].topic == "/imu/data"
        assert proto.data[0].ros2.field_path == "orientation.x"
        assert proto.data[0].channel_config.name == "/imu/data.orientation.x"
        assert proto.data[1].topic == "/battery"
        assert proto.data[1].channel_config.name == "battery_voltage"
        assert proto.data[1].channel_config.units == "V"
        assert list(proto.metadata_records) == ["calibration"]

    def test_to_proto_defaults(self):
        """An empty config imports all channels; the default policy fails on
        error and imports complex fields as both bytes and JSON strings.
        """
        from sift.data_imports.v2.data_imports_pb2 import (
            MCAP_COMPLEX_TYPES_IMPORT_MODE_BOTH,
            MCAP_PARSE_ERROR_POLICY_FAIL_ON_ERROR,
        )

        proto = McapImportConfig(asset_name="a")._to_proto()
        assert len(proto.data) == 0
        assert proto.run_id == ""
        assert proto.parse_error_policy == MCAP_PARSE_ERROR_POLICY_FAIL_ON_ERROR
        assert proto.complex_types_import_mode == MCAP_COMPLEX_TYPES_IMPORT_MODE_BOTH
        assert not proto.HasField("relative_start_time")

    def test_relative_start_time_round_trips(self):
        config = McapImportConfig(
            asset_name="a",
            relative_start_time=datetime(2026, 1, 1, tzinfo=timezone.utc),
        )
        proto = config._to_proto()
        assert proto.HasField("relative_start_time")
        restored = McapImportConfig._from_proto(proto)
        assert restored.relative_start_time == config.relative_start_time

    def test_relative_start_time_round_trips_nanoseconds(self):
        config = McapImportConfig(
            asset_name="a",
            relative_start_time=pd.Timestamp("2026-01-01T00:00:00.000000001Z"),
        )
        proto = config._to_proto()
        assert proto.relative_start_time.nanos == 1
        restored = McapImportConfig._from_proto(proto)
        assert isinstance(restored.relative_start_time, pd.Timestamp)
        assert restored.relative_start_time == config.relative_start_time

    def test_from_proto_round_trip(self):
        config = self._config()
        restored = McapImportConfig._from_proto(config._to_proto())
        assert restored.asset_name == config.asset_name
        assert restored.run_name == config.run_name
        assert restored.metadata_records == config.metadata_records
        assert restored.parse_error_policy == McapParseErrorPolicy.IGNORE_ERROR
        assert restored.complex_types_import_mode == McapComplexTypesImportMode.STRING
        assert len(restored.data) == 2
        assert restored.data[0].topic == "/imu/data"
        assert restored.data[0].field_path == "orientation.x"
        assert restored.data[0].name == "/imu/data.orientation.x"
        assert restored.data[1].name == "battery_voltage"
        assert restored.data[1].data_type == ChannelDataType.FLOAT
        assert restored.data[1].units == "V"
        assert restored.data[1].description == "pack voltage"

    def test_from_proto_unspecified_enums_fall_back_to_defaults(self):
        """UNSPECIFIED proto values mean FAIL_ON_ERROR and BOTH on the server."""
        from sift.data_imports.v2.data_imports_pb2 import McapConfig as McapConfigProto

        restored = McapImportConfig._from_proto(McapConfigProto(asset_name="a"))
        assert restored.parse_error_policy == McapParseErrorPolicy.FAIL_ON_ERROR
        assert restored.complex_types_import_mode == McapComplexTypesImportMode.BOTH

    def test_run_id_takes_precedence(self):
        proto = McapImportConfig(asset_name="a", run_name="ignored", run_id="run_123")._to_proto()
        assert proto.run_id == "run_123"

    def test_name_defaults_to_channel(self):
        col = McapDataColumn(
            topic="/imu/data", field_path="orientation.x", data_type=ChannelDataType.DOUBLE
        )
        assert col.default_channel_name == "/imu/data.orientation.x"
        assert col.name == "/imu/data.orientation.x"

    def test_explicit_name_overrides_channel(self):
        col = McapDataColumn(
            topic="/battery",
            field_path="voltage",
            name="battery_voltage",
            data_type=ChannelDataType.FLOAT,
        )
        assert col.name == "battery_voltage"

    def test_getitem(self):
        col = self._config()["battery_voltage"]
        assert col.field_path == "voltage"

    def test_getitem_not_found(self):
        with pytest.raises(KeyError, match="nonexistent"):
            self._config()["nonexistent"]


class TestCh10Config:
    def test_to_proto(self):
        proto = Ch10ImportConfig(
            asset_name="a",
            run_name="r",
            scale_values=True,
            parse_error_policy=Ch10ParseErrorPolicy.IGNORE_ERROR,
        )._to_proto()
        assert proto.asset_name == "a"
        assert proto.run_name == "r"
        assert proto.scale_values is True
        assert proto.parse_error_policy == Ch10ParseErrorPolicy.IGNORE_ERROR.value

    def test_to_proto_defaults(self):
        proto = Ch10ImportConfig(asset_name="a")._to_proto()
        assert proto.run_name == ""
        assert proto.scale_values is False
        assert proto.parse_error_policy == Ch10ParseErrorPolicy.FAIL_ON_ERROR.value

    def test_from_proto_round_trip(self):
        config = Ch10ImportConfig(
            asset_name="a",
            run_name="r",
            scale_values=True,
            parse_error_policy=Ch10ParseErrorPolicy.IGNORE_ERROR,
        )
        restored = Ch10ImportConfig._from_proto(config._to_proto())
        assert restored.model_dump() == config.model_dump()

    def test_from_proto_unspecified_policy_is_fail_on_error(self):
        from sift.data_imports.v2.data_imports_pb2 import Ch10Config as Ch10ConfigProto

        restored = Ch10ImportConfig._from_proto(Ch10ConfigProto(asset_name="a"))
        assert restored.parse_error_policy == Ch10ParseErrorPolicy.FAIL_ON_ERROR

    def test_run_id_rejected(self):
        with pytest.raises(ValueError, match="existing run"):
            Ch10ImportConfig(asset_name="a", run_id="run_123")._to_proto()


@pytest.mark.parametrize(
    ("config_cls", "proto_cls"),
    [
        (CsvImportConfig, CsvConfig),
        (ParquetFlatDatasetImportConfig, ParquetConfig),
        (ParquetSingleChannelPerRowImportConfig, ParquetConfig),
        (TdmsImportConfig, data_imports_pb2.TDMSConfig),
        (UlogImportConfig, data_imports_pb2.UlogConfig),
        (McapImportConfig, data_imports_pb2.McapConfig),
        (Ch10ImportConfig, data_imports_pb2.Ch10Config),
    ],
)
def test_from_proto_keeps_proto(config_cls, proto_cls):
    proto = proto_cls(asset_name="a")
    config = config_cls._from_proto(proto)
    assert config.proto is proto
    assert "proto" not in config.model_dump()


class TestImportFromPathClearsDetectedChannels:
    """Auto-detected ULog and MCAP configs import with an empty channel list
    so the server imports every channel instead of strictly filtering on a
    list that client detection may have misread.
    """

    async def _import(self, tmp_path, filename, detected):
        path = tmp_path / filename
        path.write_bytes(b"")

        api = DataImportAPIAsync(MagicMock())
        api.detect_config = AsyncMock(return_value=detected)
        api._low_level_client = MagicMock()
        api._low_level_client.create_from_upload = AsyncMock(return_value=("import_1", "url"))
        job = MagicMock()
        api.client.async_.jobs.get = AsyncMock(return_value=job)

        assert (
            await api.import_from_path(
                path, asset="my_asset", show_progress=False, leave_run_open=True
            )
            is job
        )
        api._low_level_client.create_from_upload.assert_awaited()
        upload = api._low_level_client.create_from_upload.await_args
        assert upload.kwargs["leave_run_open"] is True
        assert upload.args[0].asset_name == "my_asset"
        assert upload.args[0].data == []

    @pytest.mark.asyncio
    async def test_mcap_data_cleared(self, tmp_path, monkeypatch):
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *a, **k: {"jobId": "j1"}
        )
        detected = McapImportConfig(
            asset_name="",
            data=[McapDataColumn(topic="/imu", field_path="x", data_type=ChannelDataType.DOUBLE)],
        )

        await self._import(tmp_path, "log.mcap", detected)

    @pytest.mark.asyncio
    async def test_ulog_data_cleared(self, tmp_path, monkeypatch):
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *a, **k: {"jobId": "j1"}
        )
        detected = UlogImportConfig(
            asset_name="",
            data=[
                UlogDataColumn(
                    message_name="sensor_accel", field_name="x", data_type=ChannelDataType.FLOAT
                )
            ],
        )

        await self._import(tmp_path, "log.ulg", detected)


class TestCsvToProto:
    def test_to_proto(self, csv_config):
        proto = csv_config._to_proto()
        assert proto.asset_name == "test_asset"
        assert proto.run_name == "test_run"
        assert proto.first_data_row == 2
        assert proto.time_column.column_number == 1
        assert len(proto.data_columns) == 3
        assert proto.data_columns[2].name == "cpu_util"

    def test_from_proto_round_trip(self, csv_config):
        proto = csv_config._to_proto()
        restored = CsvImportConfig._from_proto(proto)
        assert restored.asset_name == csv_config.asset_name
        assert restored.run_name == csv_config.run_name
        assert restored.first_data_row == csv_config.first_data_row
        assert restored.time_column.column == csv_config.time_column.column
        assert len(restored.data_columns) == len(csv_config.data_columns)

    def test_custom_format_round_trip(self, csv_config):
        csv_config.time_column = CsvTimeColumn(
            column=4, format=TimeFormat.CUSTOM, custom_format="%m-%d-%Y %H:%M:%S"
        )
        proto = csv_config._to_proto()
        assert proto.time_column.format == TimeFormat.CUSTOM.value
        assert proto.time_column.custom_format == "%m-%d-%Y %H:%M:%S"

        restored = CsvImportConfig._from_proto(proto)
        assert restored.time_column.format == TimeFormat.CUSTOM
        assert restored.time_column.custom_format == "%m-%d-%Y %H:%M:%S"

    def test_custom_format_requires_custom_format(self):
        with pytest.raises(ValueError, match="Set config.time_column.custom_format"):
            CsvTimeColumn(column=1, format=TimeFormat.CUSTOM)

    def test_custom_format_set_after_construction_rejected_at_import(self):
        col = CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339)
        col.format = TimeFormat.CUSTOM
        with pytest.raises(ValueError, match="custom_format"):
            col._to_proto()

    def test_custom_format_defaults_to_empty(self, csv_config):
        assert csv_config.time_column.custom_format == ""
        assert csv_config._to_proto().time_column.custom_format == ""


class TestParquetToProto:
    def test_flat_dataset_to_proto(self, parquet_config):
        proto = parquet_config._to_proto()
        assert proto.asset_name == "test_asset"
        assert proto.HasField("flat_dataset")
        assert proto.flat_dataset.time_column.path == "timestamp"
        assert len(proto.flat_dataset.data_columns) == 3

    def test_flat_dataset_from_proto_round_trip(self, parquet_config):
        proto = parquet_config._to_proto()
        restored = ParquetFlatDatasetImportConfig._from_proto(proto)
        assert restored.asset_name == parquet_config.asset_name
        assert restored.time_column.path == parquet_config.time_column.path
        assert len(restored.data_columns) == len(parquet_config.data_columns)
        for orig, rest in zip(parquet_config.data_columns, restored.data_columns):
            assert orig.name == rest.name
            assert orig.data_type == rest.data_type

    def test_single_channel_per_row_from_proto_round_trip(self):
        from sift_client.sift_types.data_import import ParquetSingleChannelConfig

        config = ParquetSingleChannelPerRowImportConfig(
            asset_name="a",
            time_column=ParquetTimeColumn(path="ts", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
            single_channel=ParquetSingleChannelConfig(
                data_path="value",
                name="voltage",
                data_type=ChannelDataType.DOUBLE,
            ),
        )
        proto = config._to_proto()
        restored = ParquetSingleChannelPerRowImportConfig._from_proto(proto)
        assert restored.single_channel is not None
        assert restored.single_channel.name == "voltage"
        assert restored.single_channel.data_type == ChannelDataType.DOUBLE


class TestParquetTimeColumnToProto:
    def test_empty_path_raises(self):
        col = ParquetTimeColumn(path="", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS)
        with pytest.raises(ValueError, match="path must be set"):
            col._to_proto()

    def test_missing_format_raises(self):
        """An unset format must fail loudly at upload rather than be silently
        defaulted; the precedence chain in detect_config/import_from_path is
        the supported way to populate it.
        """
        col = ParquetTimeColumn(path="timestamp")
        assert col.format is None
        with pytest.raises(ValueError, match="format must be set"):
            col._to_proto()

    def test_custom_format_round_trip(self):
        col = ParquetTimeColumn(
            path="timestamp", format=TimeFormat.CUSTOM, custom_format="%m-%d-%Y %H:%M:%S"
        )
        proto = col._to_proto()
        assert proto.custom_format == "%m-%d-%Y %H:%M:%S"

        restored = ParquetTimeColumn._from_proto(proto)
        assert restored.format == TimeFormat.CUSTOM
        assert restored.custom_format == "%m-%d-%Y %H:%M:%S"

    def test_custom_format_requires_custom_format(self):
        with pytest.raises(ValueError, match="custom_format"):
            ParquetTimeColumn(path="timestamp", format=TimeFormat.CUSTOM)

    def test_custom_format_set_after_construction_rejected_at_import(self):
        col = ParquetTimeColumn(path="timestamp", format=TimeFormat.ABSOLUTE_RFC3339)
        col.format = TimeFormat.CUSTOM
        with pytest.raises(ValueError, match="custom_format"):
            col._to_proto()

    def test_custom_format_defaults_to_empty(self):
        col = ParquetTimeColumn(path="timestamp", format=TimeFormat.ABSOLUTE_RFC3339)
        assert col.custom_format == ""
        assert col._to_proto().custom_format == ""


class TestResolveDataTypeKey:
    def test_parquet_requires_data_type(self):
        with pytest.raises(ValueError, match="data_type"):
            resolve_data_type_key(".parquet", None)

    def test_parquet_with_explicit_data_type(self):
        result = resolve_data_type_key(".parquet", DataTypeKey.PARQUET_FLATDATASET)
        assert result == DataTypeKey.PARQUET_FLATDATASET

    def test_pqt_requires_data_type(self):
        with pytest.raises(ValueError, match="data_type"):
            resolve_data_type_key(".pqt", None)

    def test_known_extension_uses_map(self):
        assert resolve_data_type_key(".csv", None) == DataTypeKey.CSV

    def test_ulog_extension_uses_map(self):
        assert resolve_data_type_key(".ulg", None) == DataTypeKey.ULOG

    def test_mcap_extension_uses_map(self):
        assert resolve_data_type_key(".mcap", None) == DataTypeKey.MCAP

    def test_ch10_extension_uses_map(self):
        assert resolve_data_type_key(".ch10", None) == DataTypeKey.CH10
        assert resolve_data_type_key(".c10", None) == DataTypeKey.CH10

    def test_explicit_data_type_overrides_extension(self):
        result = resolve_data_type_key(".csv", DataTypeKey.TDMS)
        assert result == DataTypeKey.TDMS

    def test_unknown_extension_raises(self):
        with pytest.raises(ValueError, match="Unsupported file extension"):
            resolve_data_type_key(".xyz", None)


class TestInferTimeColumn:
    def test_picks_canonical_skips_other_columns(self):
        path = infer_time_column(
            [
                ("delta_time", ChannelDataType.INT_64, "delta_time"),
                ("voltage", ChannelDataType.DOUBLE, "voltage"),
                ("timestamp", ChannelDataType.INT_64, "timestamp"),
            ]
        )
        assert path == "timestamp"

    def test_accepts_uint64(self):
        path = infer_time_column([("time", ChannelDataType.UINT_64, "time")])
        assert path == "time"

    def test_case_insensitive(self):
        path = infer_time_column([("TimeStamp", ChannelDataType.INT_64, "TimeStamp")])
        assert path == "TimeStamp"

    def test_multiple_candidates_sorted_alphabetically(self):
        path = infer_time_column(
            [
                ("timestamp", ChannelDataType.INT_64, "timestamp"),
                ("time", ChannelDataType.INT_64, "time"),
                ("ts", ChannelDataType.INT_64, "ts"),
            ]
        )
        assert path == "time"

    def test_returns_none_when_no_canonical_int_column(self):
        path = infer_time_column(
            [
                ("timestamp", ChannelDataType.DOUBLE, "timestamp"),
                ("event_time", ChannelDataType.INT_64, "event_time"),
            ]
        )
        assert path is None


def _make_flat_dataset_response(
    time_path: str, data_columns: list[tuple[str, int]]
) -> ParquetConfig:
    return ParquetConfig(
        flat_dataset=ParquetFlatDatasetConfig(
            time_column=ParquetTimeColumnProto(path=time_path),
            data_columns=[
                ParquetDataColumnProto(
                    path=path,
                    channel_config=ChannelConfigProto(
                        name=path,
                        data_type=cast("ChannelDataTypeProto.ValueType", data_type),
                    ),
                )
                for path, data_type in data_columns
            ],
        )
    )


def _make_scpr_response(time_path: str, columns: list[tuple[str, int]]) -> ParquetConfig:
    return ParquetConfig(
        single_channel_per_row=ParquetSingleChannelPerRowConfig(
            time_column=ParquetTimeColumnProto(path=time_path),
            columns=[
                ParquetColumn(
                    path=path,
                    column_config=ChannelConfigProto(
                        name=path,
                        data_type=cast("ChannelDataTypeProto.ValueType", data_type),
                    ),
                )
                for path, data_type in columns
            ],
        )
    )


class TestParseParquetDetectResponseTimeFallback:
    def test_flat_dataset_infers_int64_time_column(self):
        proto = _make_flat_dataset_response(
            time_path="",
            data_columns=[
                ("voltage", ChannelDataType.DOUBLE.value),
                ("timestamp", ChannelDataType.INT_64.value),
                ("status", ChannelDataType.INT_32.value),
            ],
        )
        config = parse_parquet_detect_response(proto, "file.parquet", 0, 0)
        assert isinstance(config, ParquetFlatDatasetImportConfig)
        assert config.time_column.path == "timestamp"
        assert [dc.path for dc in config.data_columns] == ["voltage", "status"]

    def test_flat_dataset_keeps_server_time_column_when_set(self):
        proto = _make_flat_dataset_response(
            time_path="server_ts",
            data_columns=[
                ("server_ts", ChannelDataType.INT_64.value),
                ("timestamp", ChannelDataType.INT_64.value),
                ("voltage", ChannelDataType.DOUBLE.value),
            ],
        )
        config = parse_parquet_detect_response(proto, "file.parquet", 0, 0)
        assert config.time_column.path == "server_ts"
        assert [dc.path for dc in config.data_columns] == ["timestamp", "voltage"]

    def test_flat_dataset_no_int64_match_leaves_time_empty(self):
        proto = _make_flat_dataset_response(
            time_path="",
            data_columns=[("voltage", ChannelDataType.DOUBLE.value)],
        )
        config = parse_parquet_detect_response(proto, "file.parquet", 0, 0)
        assert config.time_column.path == ""
        assert [dc.path for dc in config.data_columns] == ["voltage"]

    def test_scpr_infers_int64_time_column(self):
        proto = _make_scpr_response(
            time_path="",
            columns=[
                ("voltage", ChannelDataType.DOUBLE.value),
                ("timestamp", ChannelDataType.INT_64.value),
            ],
        )
        config = parse_parquet_detect_response(proto, "file.parquet", 0, 0)
        assert isinstance(config, ParquetSingleChannelPerRowImportConfig)
        assert config.time_column.path == "timestamp"


def _csv_detect_response(time_format: TimeFormatProto.ValueType) -> DetectConfigResponse:
    return DetectConfigResponse(
        csv_config=CsvConfig(
            first_data_row=2,
            time_column=CsvTimeColumnProto(column_number=1, format=time_format),
            data_columns={
                2: ChannelConfigProto(name="voltage", data_type=ChannelDataType.DOUBLE.value)
            },
        )
    )


class TestUnspecifiedTimeFormat:
    def test_csv_from_proto_maps_unspecified_to_none(self):
        config = CsvImportConfig._from_proto(
            _csv_detect_response(TIME_FORMAT_UNSPECIFIED).csv_config
        )
        assert config.time_column.format is None

    @pytest.mark.asyncio
    async def test_csv_detect_falls_back_to_unix_nanoseconds(self, tmp_path):
        path = tmp_path / "data.csv"
        path.write_text("time,voltage\n2026-01-01,1.0\n")
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_UNSPECIFIED)
        )

        config = await api.detect_config(path)

        assert isinstance(config, CsvImportConfig)
        assert config.time_column.format == TimeFormat.ABSOLUTE_UNIX_NANOSECONDS
        assert [dc.name for dc in config.data_columns] == ["voltage"]

    @pytest.mark.asyncio
    async def test_csv_detect_uses_caller_time_format(self, tmp_path):
        path = tmp_path / "data.csv"
        path.write_text("time,voltage\n2026-01-01,1.0\n")
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_UNSPECIFIED)
        )

        config = await api.detect_config(path, time_format=TimeFormat.ABSOLUTE_RFC3339)

        assert config.time_column.format == TimeFormat.ABSOLUTE_RFC3339

    @pytest.mark.asyncio
    async def test_csv_detect_raises_without_time_column(self, tmp_path):
        path = tmp_path / "data.csv"
        path.write_text("elapsed,voltage\n0.5,1.0\n")
        response = _csv_detect_response(TIME_FORMAT_UNSPECIFIED)
        response.csv_config.time_column.column_number = 0
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(return_value=response)

        with pytest.raises(ValueError, match=r"No time column detected in 'data\.csv'"):
            await api.detect_config(path, time_format=TimeFormat.RELATIVE_SECONDS)

    def test_csv_to_proto_rejects_missing_format(self):
        col = CsvTimeColumn(column=1, format=None)
        with pytest.raises(ValueError, match="CsvTimeColumn.format must be set"):
            col._to_proto()

    def test_parquet_to_proto_rejects_missing_format(self):
        col = ParquetTimeColumn(path="timestamp", format=None)
        with pytest.raises(ValueError, match="ParquetTimeColumn.format must be set"):
            col._to_proto()

    def test_hdf5_to_proto_rejects_missing_format(self):
        config = Hdf5ImportConfig(asset_name="a", data=[], time_format=None)
        with pytest.raises(ValueError, match="time_format is required"):
            config._to_proto()

    def test_hdf5_to_proto_rejects_custom_format(self):
        config = Hdf5ImportConfig(asset_name="a", data=[], time_format=TimeFormat.CUSTOM)
        with pytest.raises(ValueError, match="only supported for CSV and Parquet"):
            config._to_proto()


class TestDetectConfigRelativeStartTime:
    START = pd.Timestamp("2026-01-01T00:00:00.000000001Z")

    @pytest.fixture
    def csv_path(self, tmp_path):
        path = tmp_path / "data.csv"
        path.write_text("time,voltage\n0,1.0\n")
        return path

    @pytest.mark.asyncio
    async def test_csv_detected_relative_format_uses_start_time(self, csv_path):
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_RELATIVE_SECONDS)
        )

        config = await api.detect_config(csv_path, relative_start_time=self.START)

        assert config.time_column.format == TimeFormat.RELATIVE_SECONDS
        assert config.time_column.relative_start_time == self.START

    @pytest.mark.asyncio
    async def test_csv_detected_relative_format_without_start_time_raises(self, csv_path):
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_RELATIVE_SECONDS)
        )

        with pytest.raises(ValueError, match="relative_start_time"):
            await api.detect_config(csv_path)

    @pytest.mark.asyncio
    async def test_csv_relative_time_format_override_uses_start_time(self, csv_path):
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_ABSOLUTE_RFC3339)
        )

        config = await api.detect_config(
            csv_path, time_format=TimeFormat.RELATIVE_SECONDS, relative_start_time=self.START
        )

        assert config.time_column.format == TimeFormat.RELATIVE_SECONDS
        assert config.time_column._to_proto().relative_start_time.nanos == 1

    @pytest.mark.asyncio
    async def test_relative_time_format_override_without_start_time_can_be_set_later(
        self, csv_path
    ):
        # Without relative_start_time, the caller sets it on the detected config.
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_ABSOLUTE_RFC3339)
        )

        config = await api.detect_config(csv_path, time_format=TimeFormat.RELATIVE_SECONDS)
        assert config.time_column.relative_start_time is None

        config.time_column.relative_start_time = self.START
        assert config._to_proto().time_column.relative_start_time.nanos == 1

    @pytest.mark.asyncio
    async def test_import_relative_time_format_without_start_time_raises(self, csv_path):
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_ABSOLUTE_RFC3339)
        )
        api._low_level_client.create_from_upload = AsyncMock()

        with pytest.raises(ValueError, match="relative_start_time"):
            await api.import_from_path(csv_path, asset="a", time_format=TimeFormat.RELATIVE_SECONDS)
        api._low_level_client.create_from_upload.assert_not_called()

    @pytest.mark.asyncio
    async def test_csv_absolute_format_warns_and_ignores_start_time(self, csv_path):
        api = _data_imports_api(MagicMock())
        api._low_level_client.detect_config = AsyncMock(
            return_value=_csv_detect_response(TIME_FORMAT_ABSOLUTE_RFC3339)
        )

        with pytest.warns(UserWarning, match="ABSOLUTE_RFC3339"):
            config = await api.detect_config(csv_path, relative_start_time=self.START)

        assert config.time_column.relative_start_time is None

    def test_single_channel_per_row_detected_relative_format_uses_start_time(self):
        proto = ParquetConfig(
            single_channel_per_row=ParquetSingleChannelPerRowConfig(
                time_column=ParquetTimeColumnProto(
                    path="timestamp", format=TIME_FORMAT_RELATIVE_SECONDS
                )
            )
        )

        config = parse_parquet_detect_response(
            proto, "file.parquet", 0, 0, relative_start_time=self.START
        )

        assert config.time_column.relative_start_time == self.START

    @pytest.mark.parametrize("config_cls", [Hdf5ImportConfig, TdmsImportConfig])
    def test_relative_time_format_uses_start_time(self, config_cls):
        config = config_cls(asset_name="a", data=[])
        config.time_format = TimeFormat.RELATIVE_SECONDS

        config._apply_relative_start_time(self.START)

        assert config.relative_start_time == self.START

    @pytest.mark.parametrize("config_cls", [Hdf5ImportConfig, TdmsImportConfig])
    def test_unset_time_format_warns_and_ignores_start_time(self, config_cls):
        config = config_cls(asset_name="a", data=[])

        with pytest.warns(UserWarning, match="unset"):
            config._apply_relative_start_time(self.START)

        assert config.relative_start_time is None

    @pytest.mark.parametrize("config_cls", [UlogImportConfig, McapImportConfig])
    def test_log_formats_always_use_start_time(self, config_cls):
        config = config_cls(asset_name="a")

        config._apply_relative_start_time(self.START)

        assert config.relative_start_time == self.START


_DETECTORS = {
    "hdf5": "sift_client._internal.util.hdf5.detect_hdf5_config",
    "tdms": "sift_client._internal.util.tdms.detect_tdms_config",
    "ulg": "sift_client._internal.util.ulog.detect_ulog_config",
    "mcap": "sift_client._internal.util.mcap.detect_mcap_config",
}


class TestDetectConfigRelativeStartTimeByFormat:
    """``relative_start_time`` through ``detect_config`` for client-detected formats."""

    START = pd.Timestamp("2026-01-01T00:00:00.000000001Z")

    async def _detect(self, tmp_path, monkeypatch, ext, detected, **kwargs):
        path = tmp_path / f"data.{ext}"
        path.write_bytes(b"")
        monkeypatch.setattr(_DETECTORS[ext], lambda *a, **k: detected)
        data_type = DataTypeKey.HDF5_ONE_D if ext == "hdf5" else None
        return await DataImportAPIAsync(MagicMock()).detect_config(
            path, data_type=data_type, **kwargs
        )

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("ext", "detected"),
        [
            ("hdf5", Hdf5ImportConfig(asset_name="a", data=[])),
            ("tdms", TdmsImportConfig(asset_name="a")),
        ],
    )
    async def test_relative_time_format_uses_start_time(self, tmp_path, monkeypatch, ext, detected):
        config = await self._detect(
            tmp_path,
            monkeypatch,
            ext,
            detected,
            time_format=TimeFormat.RELATIVE_SECONDS,
            relative_start_time="2026-01-01T00:00:00.000000001Z",
        )

        assert config.relative_start_time == self.START
        assert config._to_proto().relative_start_time.nanos == 1

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("ext", "detected"),
        [("ulg", UlogImportConfig(asset_name="a")), ("mcap", McapImportConfig(asset_name="a"))],
    )
    async def test_log_formats_use_start_time(self, tmp_path, monkeypatch, ext, detected):
        config = await self._detect(
            tmp_path, monkeypatch, ext, detected, relative_start_time=self.START
        )

        assert config.relative_start_time == self.START
        assert config._to_proto().relative_start_time.nanos == 1

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("ext", "detected"),
        [
            ("hdf5", Hdf5ImportConfig(asset_name="a", data=[])),
            ("tdms", TdmsImportConfig(asset_name="a")),
            ("ulg", UlogImportConfig(asset_name="a")),
            ("mcap", McapImportConfig(asset_name="a")),
        ],
    )
    async def test_without_start_time_is_unchanged(self, tmp_path, monkeypatch, ext, detected):
        with warnings.catch_warnings():
            warnings.simplefilter("error")
            config = await self._detect(tmp_path, monkeypatch, ext, detected)

        assert config.relative_start_time is None

    @pytest.mark.asyncio
    async def test_import_from_path_passes_start_time(self, tmp_path, monkeypatch):
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *a, **k: {"jobId": "j1"}
        )
        path = tmp_path / "log.ulg"
        path.write_bytes(b"")
        monkeypatch.setattr(_DETECTORS["ulg"], lambda *a, **k: UlogImportConfig(asset_name=""))
        api = DataImportAPIAsync(MagicMock())
        api._low_level_client = MagicMock()
        api._low_level_client.create_from_upload = AsyncMock(return_value=("import_1", "url"))
        api.client.async_.jobs.get = AsyncMock(return_value=MagicMock())

        await api.import_from_path(
            path, asset="a", relative_start_time=self.START, show_progress=False
        )

        (sent_config,) = api._low_level_client.create_from_upload.call_args.args
        assert sent_config.relative_start_time == self.START


def _data_import_proto(
    data_import_id: str = "data-import-1",
    status: DataImportStatusProto.ValueType = DATA_IMPORT_STATUS_SUCCEEDED,
) -> DataImportProto:
    proto = DataImportProto(
        data_import_id=data_import_id,
        source_url="https://example.com/data.csv",
        status=status,
        warning_messages=["skipped 3 records"],
        run_id="run-1",
        report_id="report-1",
        asset_id="asset-1",
    )
    proto.created_date.FromDatetime(datetime(2026, 1, 1, tzinfo=timezone.utc))
    proto.modified_date.FromDatetime(datetime(2026, 1, 2, tzinfo=timezone.utc))
    proto.data_start_time.FromDatetime(datetime(2025, 12, 31, tzinfo=timezone.utc))
    proto.data_stop_time.FromDatetime(datetime(2025, 12, 31, 1, tzinfo=timezone.utc))
    return proto


def _data_imports_api(mock_client) -> DataImportAPIAsync:
    api = DataImportAPIAsync(mock_client)
    api._low_level_client = MagicMock()
    return api


class TestDataImportStatus:
    def test_unspecified_maps_instead_of_raising(self):
        # A status the server never set must not break list_() parsing.
        assert DataImportStatus(DATA_IMPORT_STATUS_UNSPECIFIED) == DataImportStatus.UNSPECIFIED


class TestDataImportFromProto:
    def test_all_fields(self):
        data_import = DataImport._from_proto(_data_import_proto())

        assert data_import.id_ == "data-import-1"
        assert data_import.source_url == "https://example.com/data.csv"
        assert data_import.status == DataImportStatus.SUCCEEDED
        assert data_import.error_message is None
        assert data_import.warning_messages == ["skipped 3 records"]
        assert data_import.created_date == datetime(2026, 1, 1, tzinfo=timezone.utc)
        assert data_import.modified_date == datetime(2026, 1, 2, tzinfo=timezone.utc)
        assert data_import.run_id == "run-1"
        assert data_import.report_id == "report-1"
        assert data_import.asset_id == "asset-1"
        assert data_import.data_start_time == datetime(2025, 12, 31, tzinfo=timezone.utc)
        assert data_import.data_stop_time == datetime(2025, 12, 31, 1, tzinfo=timezone.utc)

    def test_unset_optionals_are_none(self):
        proto = DataImportProto(
            data_import_id="data-import-2",
            status=DATA_IMPORT_STATUS_FAILED,
            error_message="boom",
        )
        data_import = DataImport._from_proto(proto)

        assert data_import.source_url is None
        assert data_import.error_message == "boom"
        assert data_import.warning_messages == []
        assert data_import.run_id is None
        assert data_import.report_id is None
        assert data_import.asset_id is None
        assert data_import.data_start_time is None
        assert data_import.data_stop_time is None

    def test_bounds_match_channel_timestamp_resolution(self):
        """Import bounds use the same integer scale as channel data."""
        start = Timestamp(seconds=1735689600, nanos=123456789)
        stop = Timestamp(seconds=1735689601, nanos=0)
        proto = _data_import_proto()
        proto.data_start_time.CopyFrom(start)
        proto.data_stop_time.CopyFrom(stop)

        data_import = DataImport._from_proto(proto)

        assert_axis_matches_channel(
            data_import.data_start_time, data_import.data_stop_time, start, stop
        )


class TestDataImportsGet:
    @pytest.mark.asyncio
    async def test_returns_data_import(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.get = AsyncMock(
            return_value=DataImport._from_proto(_data_import_proto())
        )

        data_import = await api.get("data-import-1")

        api._low_level_client.get.assert_awaited_once_with("data-import-1")
        assert isinstance(data_import, DataImport)
        assert data_import.id_ == "data-import-1"
        assert data_import.client is mock_client


class TestDataImportsList:
    @pytest.mark.asyncio
    async def test_no_filters_sends_no_query(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.list_all_data_imports = AsyncMock(
            return_value=[DataImport._from_proto(_data_import_proto())]
        )

        data_imports = await api.list_()

        api._low_level_client.list_all_data_imports.assert_awaited_once_with(
            query_filter=None, order_by=None, max_results=None
        )
        assert data_imports[0].client is mock_client

    @pytest.mark.asyncio
    async def test_builds_cel_filter(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.list_all_data_imports = AsyncMock(return_value=[])

        await api.list_(
            data_import_ids=["di-1", "di-2"],
            source_url_contains="s3://bucket",
            status=DataImportStatus.FAILED,
            runs=["run-1"],
        )

        query_filter = api._low_level_client.list_all_data_imports.await_args.kwargs["query_filter"]
        assert query_filter == (
            "data_import_id in ['di-1','di-2'] && "
            "source_url.contains('s3://bucket') && "
            "status == 'DATA_IMPORT_STATUS_FAILED' && "
            "run_id in ['run-1']"
        )

    @pytest.mark.asyncio
    async def test_accepts_run_objects(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.list_all_data_imports = AsyncMock(return_value=[])
        run = MagicMock(spec=Run)
        run._id_or_error = "run-42"

        await api.list_(runs=[run])

        assert (
            api._low_level_client.list_all_data_imports.await_args.kwargs["query_filter"]
            == "run_id in ['run-42']"
        )

    @pytest.mark.asyncio
    async def test_forwards_pagination_and_ordering(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.list_all_data_imports = AsyncMock(return_value=[])

        await api.list_(order_by="created_date desc", limit=5, page_size=2)

        api._low_level_client.list_all_data_imports.assert_awaited_once_with(
            query_filter=None, order_by="created_date desc", max_results=5, page_size=2
        )


class TestDataImportsFind:
    @pytest.mark.asyncio
    async def test_raises_on_multiple_matches(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.list_all_data_imports = AsyncMock(
            return_value=[
                DataImport._from_proto(_data_import_proto("di-1")),
                DataImport._from_proto(_data_import_proto("di-2")),
            ]
        )

        with pytest.raises(ValueError, match="Multiple data imports found"):
            await api.find()


class TestDataImportsGetRun:
    @pytest.mark.asyncio
    async def test_resolves_run_id(self, mock_client):
        api = _data_imports_api(mock_client)
        api._low_level_client.get = AsyncMock(
            return_value=DataImport._from_proto(_data_import_proto())
        )
        run = MagicMock(spec=Run)
        mock_client.async_.runs.get = AsyncMock(return_value=run)

        assert await api.get_run("data-import-1") is run
        mock_client.async_.runs.get.assert_awaited_once_with(run_id="run-1")

    @pytest.mark.asyncio
    async def test_raises_without_run(self, mock_client):
        api = _data_imports_api(mock_client)
        proto = _data_import_proto()
        proto.ClearField("run_id")
        api._low_level_client.get = AsyncMock(return_value=DataImport._from_proto(proto))

        with pytest.raises(ValueError, match="does not have an associated run"):
            await api.get_run("data-import-1")


class TestImportFromPathDataImportId:
    """import_from_path must hand the returned job a way back to the import."""

    @staticmethod
    def _job(job_details):
        return Job(
            proto=MagicMock(),
            id_="job-1",
            organization_id="org-1",
            created_by_user_id="user-1",
            modified_by_user_id="user-1",
            created_date=datetime(2026, 1, 1, tzinfo=timezone.utc),
            modified_date=datetime(2026, 1, 1, tzinfo=timezone.utc),
            started_date=None,
            completed_date=None,
            job_type=JobType.DATA_IMPORT,
            job_status=JobStatus.RUNNING,
            job_status_details=None,
            job_details=job_details,
        )

    async def _run_import(self, mock_client, tmp_path):
        api = _data_imports_api(mock_client)
        api._low_level_client.create_from_upload = AsyncMock(
            return_value=("di-from-create", "https://upload.example/put")
        )
        job = self._job(job_details=None)
        job._apply_client_to_instance(mock_client)
        mock_client.async_.jobs.get = AsyncMock(return_value=job)

        csv_path = tmp_path / "data.csv"
        csv_path.write_text("time,value\n")
        config = CsvImportConfig(
            asset_name="test_asset",
            time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339),
            data_columns=[CsvDataColumn(column=2, name="value", data_type=ChannelDataType.DOUBLE)],
        )

        with patch(
            "sift_client.resources.data_imports.upload_file",
            return_value={"jobId": "job-1"},
        ):
            return await api.import_from_path(csv_path, config=config, show_progress=False)

    @pytest.mark.asyncio
    async def test_records_id_when_job_details_missing(self, mock_client, tmp_path):
        """The create call's ID reaches the job even when the server hasn't set details."""
        job = await self._run_import(mock_client, tmp_path)

        job.get_data_import()

        mock_client.data_import.get.assert_called_once_with("di-from-create")

    @pytest.mark.asyncio
    async def test_missing_job_id_raises(self, mock_client, tmp_path):
        """A response without a job ID is still an error."""
        api = _data_imports_api(mock_client)
        api._low_level_client.create_from_upload = AsyncMock(
            return_value=("di-from-create", "https://upload.example/put")
        )
        csv_path = tmp_path / "data.csv"
        csv_path.write_text("time,value\n")
        config = CsvImportConfig(
            asset_name="test_asset",
            time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339),
            data_columns=[CsvDataColumn(column=2, name="value", data_type=ChannelDataType.DOUBLE)],
        )

        with patch("sift_client.resources.data_imports.upload_file", return_value={}):
            with pytest.raises(RuntimeError, match="did not include a job ID"):
                await api.import_from_path(csv_path, config=config, show_progress=False)


ENUMS = {"IDLE": 0, "ARMED": 1}


def _enum_dict(channel_config: ChannelConfigProto) -> dict[str, int]:
    return {e.name: e.key for e in channel_config.enum_types}


class TestEnumTypes:
    def test_csv_round_trip(self):
        config = CsvImportConfig(
            asset_name="a",
            time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339),
            data_columns=[
                CsvDataColumn(
                    column=2, name="state", data_type=ChannelDataType.ENUM, enum_types=ENUMS
                )
            ],
        )
        proto = config._to_proto()
        assert _enum_dict(proto.data_columns[2]) == ENUMS
        assert CsvImportConfig._from_proto(proto)["state"].enum_types == ENUMS

    def test_parquet_flat_dataset_round_trip(self):
        config = ParquetFlatDatasetImportConfig(
            asset_name="a",
            time_column=ParquetTimeColumn(path="ts", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
            data_columns=[
                ParquetDataColumn(
                    path="state", name="state", data_type=ChannelDataType.ENUM, enum_types=ENUMS
                )
            ],
        )
        proto = config._to_proto()
        assert _enum_dict(proto.flat_dataset.data_columns[0].channel_config) == ENUMS
        round_tripped = ParquetFlatDatasetImportConfig._from_proto(proto)
        assert round_tripped["state"].enum_types == ENUMS

    def test_parquet_single_channel_per_row_round_trip(self):
        config = ParquetSingleChannelPerRowImportConfig(
            asset_name="a",
            time_column=ParquetTimeColumn(path="ts", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
            single_channel=ParquetSingleChannelConfig(
                data_path="value", name="state", data_type=ChannelDataType.ENUM, enum_types=ENUMS
            ),
        )
        proto = config._to_proto()
        assert _enum_dict(proto.single_channel_per_row.single_channel.channel) == ENUMS
        round_tripped = ParquetSingleChannelPerRowImportConfig._from_proto(proto)
        assert round_tripped.single_channel is not None
        assert round_tripped.single_channel.enum_types == ENUMS

    def test_tdms_round_trip(self):
        config = TdmsImportConfig(
            asset_name="a",
            data=[
                TdmsDataColumn(
                    group_name="g",
                    channel_name="state",
                    name="state",
                    data_type=ChannelDataType.ENUM,
                    enum_types=ENUMS,
                )
            ],
        )
        proto = config._to_proto()
        assert _enum_dict(proto.data[0].channel_config) == ENUMS
        assert TdmsImportConfig._from_proto(proto)["state"].enum_types == ENUMS

    def test_hdf5_to_proto(self):
        config = Hdf5ImportConfig(
            asset_name="a",
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
            data=[
                Hdf5DataColumn(
                    time_dataset="/time",
                    value_dataset="/state",
                    name="state",
                    data_type=ChannelDataType.ENUM,
                    enum_types=ENUMS,
                )
            ],
        )
        proto = config._to_proto()
        assert _enum_dict(proto.data[0].channel_config) == ENUMS

    def test_ulog_round_trip(self):
        config = UlogImportConfig(
            asset_name="a",
            data=[
                UlogDataColumn(
                    message_name="vehicle_status",
                    field_name="arming_state",
                    data_type=ChannelDataType.ENUM,
                    enum_types=ENUMS,
                )
            ],
        )
        proto = config._to_proto()
        assert _enum_dict(proto.data[0].channel_config) == ENUMS
        round_tripped = UlogImportConfig._from_proto(proto)
        assert round_tripped["vehicle_status_0.arming_state"].enum_types == ENUMS

    def test_enum_types_require_enum_data_type(self):
        with pytest.raises(ValueError, match="ENUM"):
            CsvDataColumn(
                column=2, name="state", data_type=ChannelDataType.DOUBLE, enum_types=ENUMS
            )

    def test_enum_data_type_requires_enum_types(self):
        with pytest.raises(ValueError, match="requires 'enum_types'"):
            CsvDataColumn(column=2, name="state", data_type=ChannelDataType.ENUM)

    def test_enum_types_reject_duplicate_keys(self):
        with pytest.raises(ValueError, match="[Dd]uplicate"):
            CsvDataColumn(
                column=2,
                name="state",
                data_type=ChannelDataType.ENUM,
                enum_types={"IDLE": 0, "ARMED": 0},
            )

    def test_no_enum_types_from_proto_is_none(self, csv_config):
        round_tripped = CsvImportConfig._from_proto(csv_config._to_proto())
        assert round_tripped["cpu_util"].enum_types is None

    def test_mcap_round_trip(self):
        config = McapImportConfig(
            asset_name="a",
            data=[
                McapDataColumn(
                    topic="/state",
                    field_path="mode",
                    data_type=ChannelDataType.ENUM,
                    enum_types=ENUMS,
                )
            ],
        )
        proto = config._to_proto()
        assert _enum_dict(proto.data[0].channel_config) == ENUMS
        assert McapImportConfig._from_proto(proto).data[0].enum_types == ENUMS

    def test_in_place_edit_is_validated_on_import(self, csv_config):
        csv_config["cpu_util"].data_type = ChannelDataType.ENUM
        with pytest.raises(ValueError, match="requires 'enum_types'"):
            csv_config._to_proto()


BIT_FIELDS = [
    ChannelBitFieldElement(name="armed", index=0, bit_count=1),
    ChannelBitFieldElement(name="error_code", index=1, bit_count=3),
    ChannelBitFieldElement(name="mode", index=4, bit_count=4),
]


def _bit_field_list(channel_config: ChannelConfigProto) -> list[ChannelBitFieldElement]:
    return [ChannelBitFieldElement._from_proto(el) for el in channel_config.bit_field_elements]


class TestBitFieldElements:
    def test_csv_round_trip(self):
        config = CsvImportConfig(
            asset_name="a",
            time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339),
            data_columns=[
                CsvDataColumn(
                    column=2,
                    name="status",
                    data_type=ChannelDataType.BIT_FIELD,
                    bit_field_elements=BIT_FIELDS,
                )
            ],
        )
        proto = config._to_proto()
        assert _bit_field_list(proto.data_columns[2]) == BIT_FIELDS
        assert CsvImportConfig._from_proto(proto)["status"].bit_field_elements == BIT_FIELDS

    def test_parquet_flat_dataset_round_trip(self):
        config = ParquetFlatDatasetImportConfig(
            asset_name="a",
            time_column=ParquetTimeColumn(path="ts", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
            data_columns=[
                ParquetDataColumn(
                    path="status",
                    name="status",
                    data_type=ChannelDataType.BIT_FIELD,
                    bit_field_elements=BIT_FIELDS,
                )
            ],
        )
        proto = config._to_proto()
        assert _bit_field_list(proto.flat_dataset.data_columns[0].channel_config) == BIT_FIELDS
        round_tripped = ParquetFlatDatasetImportConfig._from_proto(proto)
        assert round_tripped["status"].bit_field_elements == BIT_FIELDS

    def test_parquet_single_channel_per_row_round_trip(self):
        config = ParquetSingleChannelPerRowImportConfig(
            asset_name="a",
            time_column=ParquetTimeColumn(path="ts", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
            single_channel=ParquetSingleChannelConfig(
                data_path="value",
                name="status",
                data_type=ChannelDataType.BIT_FIELD,
                bit_field_elements=BIT_FIELDS,
            ),
        )
        proto = config._to_proto()
        assert _bit_field_list(proto.single_channel_per_row.single_channel.channel) == BIT_FIELDS
        round_tripped = ParquetSingleChannelPerRowImportConfig._from_proto(proto)
        assert round_tripped.single_channel is not None
        assert round_tripped.single_channel.bit_field_elements == BIT_FIELDS

    def test_tdms_round_trip(self):
        config = TdmsImportConfig(
            asset_name="a",
            data=[
                TdmsDataColumn(
                    group_name="g",
                    channel_name="status",
                    name="status",
                    data_type=ChannelDataType.BIT_FIELD,
                    bit_field_elements=BIT_FIELDS,
                )
            ],
        )
        proto = config._to_proto()
        assert _bit_field_list(proto.data[0].channel_config) == BIT_FIELDS
        round_tripped = TdmsImportConfig._from_proto(proto)
        assert round_tripped.data[0].bit_field_elements == BIT_FIELDS

    @pytest.mark.parametrize(
        "make_column",
        [
            pytest.param(
                lambda **kw: UlogDataColumn(
                    message_name="vehicle_status", field_name="flags", **kw
                ),
                id="ulog",
            ),
            pytest.param(
                lambda **kw: McapDataColumn(topic="/state", field_path="flags", **kw),
                id="mcap",
            ),
        ],
    )
    def test_unsupported_formats_reject_bit_fields(self, make_column):
        with pytest.raises(ValueError, match="doesn't support ChannelDataType.BIT_FIELD"):
            make_column(data_type=ChannelDataType.BIT_FIELD, bit_field_elements=BIT_FIELDS)

        column = make_column(data_type=ChannelDataType.UINT_32)
        column.data_type = ChannelDataType.BIT_FIELD
        column.bit_field_elements = BIT_FIELDS
        with pytest.raises(ValueError, match="doesn't support ChannelDataType.BIT_FIELD"):
            column._channel_config_proto()

    def test_hdf5_to_proto(self):
        config = Hdf5ImportConfig(
            asset_name="a",
            data=[
                Hdf5DataColumn(
                    name="status",
                    data_type=ChannelDataType.BIT_FIELD,
                    time_dataset="/t",
                    value_dataset="/status",
                    bit_field_elements=BIT_FIELDS,
                )
            ],
            time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
        )
        proto = config._to_proto()
        assert _bit_field_list(proto.data[0].channel_config) == BIT_FIELDS

    def test_elements_require_bit_field_data_type(self):
        with pytest.raises(ValueError, match="BIT_FIELD"):
            CsvDataColumn(
                column=2,
                name="status",
                data_type=ChannelDataType.UINT_32,
                bit_field_elements=BIT_FIELDS,
            )

    def test_bit_field_data_type_requires_elements(self):
        with pytest.raises(ValueError, match="requires 'bit_field_elements'"):
            CsvDataColumn(column=2, name="status", data_type=ChannelDataType.BIT_FIELD)

    def test_rejects_duplicate_names(self):
        with pytest.raises(ValueError, match="[Dd]uplicate"):
            CsvDataColumn(
                column=2,
                name="status",
                data_type=ChannelDataType.BIT_FIELD,
                bit_field_elements=[
                    ChannelBitFieldElement(name="a", index=0, bit_count=1),
                    ChannelBitFieldElement(name="a", index=1, bit_count=1),
                ],
            )

    @pytest.mark.parametrize(
        ("index", "bit_count"),
        [pytest.param(-1, 1, id="negative-index"), pytest.param(0, 0, id="zero-width")],
    )
    def test_rejects_invalid_range(self, index, bit_count):
        with pytest.raises(ValueError, match="index >= 0 and bit_count >= 1"):
            CsvDataColumn(
                column=2,
                name="status",
                data_type=ChannelDataType.BIT_FIELD,
                bit_field_elements=[
                    ChannelBitFieldElement(name="a", index=index, bit_count=bit_count)
                ],
            )

    def test_rejects_overlapping_elements(self):
        with pytest.raises(ValueError, match="overlaps"):
            CsvDataColumn(
                column=2,
                name="status",
                data_type=ChannelDataType.BIT_FIELD,
                bit_field_elements=[
                    ChannelBitFieldElement(name="a", index=0, bit_count=4),
                    ChannelBitFieldElement(name="b", index=3, bit_count=2),
                ],
            )

    def test_no_elements_from_proto_is_none(self, csv_config):
        round_tripped = CsvImportConfig._from_proto(csv_config._to_proto())
        assert round_tripped["cpu_util"].bit_field_elements is None

    def test_in_place_edit_is_validated_on_import(self, parquet_config):
        column = parquet_config.data_columns[0]
        column.data_type = ChannelDataType.BIT_FIELD
        with pytest.raises(ValueError, match="requires 'bit_field_elements'"):
            parquet_config._to_proto()
        column.bit_field_elements = BIT_FIELDS
        proto = parquet_config._to_proto()
        assert _bit_field_list(proto.flat_dataset.data_columns[0].channel_config) == BIT_FIELDS


class TestImportFromPathBitFieldCheck:
    @pytest.mark.asyncio
    async def test_unreadable_values_fail_before_upload(self, tmp_path, monkeypatch):
        upload = MagicMock()
        monkeypatch.setattr("sift_client.resources.data_imports.upload_file", upload)
        api = DataImportAPIAsync(MagicMock())
        low_level = MagicMock()
        low_level.create_from_upload = AsyncMock(return_value=("import_1", "url"))
        api._low_level_client = low_level
        path = tmp_path / "status.csv"
        path.write_text("time,status\nt0,53\n")
        config = CsvImportConfig(
            asset_name="a",
            time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_RFC3339),
            data_columns=[
                CsvDataColumn(
                    column=2,
                    name="status",
                    data_type=ChannelDataType.BIT_FIELD,
                    bit_field_elements=BIT_FIELDS,
                )
            ],
        )

        with pytest.raises(ValueError, match="value '53' in row 2"):
            await api.import_from_path(path, config=config, show_progress=False)

        low_level.create_from_upload.assert_not_called()
        upload.assert_not_called()


# Raw status values and their decoded elements under BIT_FIELDS:
# bit 0 is armed, bits 1-3 are error_code, bits 4-7 are mode.
STATUS_VALUES = [53, 0, 255, 1]
DECODED_STATUS = {
    "armed": [1, 0, 1, 1],
    "error_code": [2, 0, 7, 0],
    "mode": [3, 0, 15, 0],
}

# A 16-bit status word, to check that multi-byte values decode little-endian.
WIDE_BIT_FIELDS = [
    ChannelBitFieldElement(name="low", index=0, bit_count=8),
    ChannelBitFieldElement(name="high", index=8, bit_count=8),
]
WIDE_VALUES = [0x1234, 0x00FF, 0xFF00, 1]
DECODED_WIDE = {"low": [0x34, 0xFF, 0x00, 1], "high": [0x12, 0x00, 0xFF, 0]}

# TDMS and HDF5 store typed integers, which import as their two's complement bytes.
SIGNED_VALUES = [0x1234, -1, -256, 1]
DECODED_SIGNED = {"low": [0x34, 0xFF, 0x00, 1], "high": [0x12, 0xFF, 0xFF, 0]}
INTEGER_CASES = [
    pytest.param("uint8", STATUS_VALUES, BIT_FIELDS, DECODED_STATUS, id="uint8"),
    pytest.param("uint16", WIDE_VALUES, WIDE_BIT_FIELDS, DECODED_WIDE, id="uint16"),
    pytest.param("int16", SIGNED_VALUES, WIDE_BIT_FIELDS, DECODED_SIGNED, id="int16"),
]


def _import_and_wait(sift_client, path, config) -> DataImport:
    job = sift_client.data_import.import_from_path(path, config=config, show_progress=False)
    job.wait_until_complete(polling_interval_secs=1, timeout_secs=300)
    data_import = job.get_data_import()
    assert data_import.status == DataImportStatus.SUCCEEDED, data_import.error_message
    assert job.job_status == JobStatus.FINISHED
    return data_import


def _assert_decoded(sift_client, data_import: DataImport, elements, decoded, name="status"):
    run = sift_client.data_import.get_run(data_import.id_)
    channels = sift_client.channels.list_(run=run, name=name)
    assert len(channels) == 1
    status = channels[0]
    assert status.data_type == ChannelDataType.BIT_FIELD
    assert status.bit_field_elements == elements

    data = sift_client.channels.get_data(channels=[status], run=run, show_progress=False)
    for element, expected in decoded.items():
        frame = data[f"{name}.{element}"]
        assert frame.iloc[:, 0].astype(int).tolist() == expected, (element, frame)


def _import_parquet(sift_client, tmp_path, status, elements) -> DataImport:
    import pyarrow as pa
    import pyarrow.parquet as pq

    path = tmp_path / "status.parquet"
    start = 1_700_000_000_000_000_000
    pq.write_table(
        pa.table(
            {
                "timestamp": pa.array(
                    [start + i * 1_000_000_000 for i in range(len(status))], pa.int64()
                ),
                "status": status,
            }
        ),
        path,
    )

    config = sift_client.data_import.detect_config(path, data_type=DataTypeKey.PARQUET_FLATDATASET)
    assert isinstance(config, ParquetFlatDatasetImportConfig)
    config.asset_name = f"bit-field-import-{uuid.uuid4().hex[:8]}"
    config.time_column = ParquetTimeColumn(
        path="timestamp", format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS
    )
    config.data_columns = [dc for dc in config.data_columns if dc.path != "timestamp"]
    column = config["status"]
    column.data_type = ChannelDataType.BIT_FIELD
    column.bit_field_elements = elements
    return _import_and_wait(sift_client, path, config)


@pytest.mark.integration
class TestBitFieldImportIntegration:
    @pytest.mark.parametrize(
        "encoding", ["binary", "fixed-size-binary", "bit-string", "base64-string"]
    )
    def test_parquet_flat_dataset(self, sift_client, tmp_path, encoding):
        import base64

        import pyarrow as pa

        raw = [bytes([v]) for v in STATUS_VALUES]
        status = {
            "binary": pa.array(raw, pa.binary()),
            "fixed-size-binary": pa.array(raw, pa.binary(1)),
            "bit-string": pa.array([format(v, "08b") for v in STATUS_VALUES], pa.string()),
            "base64-string": pa.array(
                [base64.urlsafe_b64encode(b).decode() for b in raw], pa.string()
            ),
        }[encoding]

        data_import = _import_parquet(sift_client, tmp_path, status, BIT_FIELDS)
        _assert_decoded(sift_client, data_import, BIT_FIELDS, DECODED_STATUS)

    def test_parquet_multi_byte_status(self, sift_client, tmp_path):
        import pyarrow as pa

        status = pa.array([v.to_bytes(2, "little") for v in WIDE_VALUES], pa.binary())

        data_import = _import_parquet(sift_client, tmp_path, status, WIDE_BIT_FIELDS)
        _assert_decoded(sift_client, data_import, WIDE_BIT_FIELDS, DECODED_WIDE)

    @pytest.mark.parametrize("encoding", ["bit-strings", "base64"])
    def test_csv(self, sift_client, tmp_path, encoding):
        import base64

        path = tmp_path / "status.csv"
        times = pd.date_range("2024-01-01", periods=len(STATUS_VALUES), freq="s", tz="UTC")
        values = (
            [format(v, "08b") for v in STATUS_VALUES]
            if encoding == "bit-strings"
            else [base64.urlsafe_b64encode(bytes([v])).decode() for v in STATUS_VALUES]
        )
        pd.DataFrame(
            {"time": [t.strftime("%Y-%m-%dT%H:%M:%S.%fZ") for t in times], "status": values}
        ).to_csv(path, index=False)

        config = sift_client.data_import.detect_config(
            path, time_format=TimeFormat.ABSOLUTE_RFC3339
        )
        assert isinstance(config, CsvImportConfig)
        config.asset_name = f"bit-field-import-{uuid.uuid4().hex[:8]}"
        column = config["status"]
        column.data_type = ChannelDataType.BIT_FIELD
        column.bit_field_elements = BIT_FIELDS

        data_import = _import_and_wait(sift_client, path, config)
        _assert_decoded(sift_client, data_import, BIT_FIELDS, DECODED_STATUS)

    @pytest.mark.parametrize(("dtype", "values", "elements", "decoded"), INTEGER_CASES)
    def test_tdms(self, sift_client, tmp_path, dtype, values, elements, decoded):
        import numpy as np
        from nptdms import ChannelObject, GroupObject, RootObject, TdmsWriter

        path = tmp_path / "status.tdms"
        properties = {
            "wf_start_time": np.datetime64(1_700_000_000_000_000_000, "ns"),
            "wf_increment": 1.0,
            "wf_start_offset": 0.0,
        }
        with TdmsWriter(path) as writer:
            writer.write_segment(
                [
                    RootObject(),
                    GroupObject("g"),
                    ChannelObject("g", "status", np.array(values, dtype), properties=properties),
                ]
            )

        config = sift_client.data_import.detect_config(path)
        assert isinstance(config, TdmsImportConfig)
        config.asset_name = f"bit-field-import-{uuid.uuid4().hex[:8]}"
        column = config["g.status"]
        column.data_type = ChannelDataType.BIT_FIELD
        column.bit_field_elements = elements

        data_import = _import_and_wait(sift_client, path, config)
        _assert_decoded(sift_client, data_import, elements, decoded, name="g.status")

    @pytest.mark.parametrize(("dtype", "values", "elements", "decoded"), INTEGER_CASES)
    def test_hdf5(self, sift_client, tmp_path, dtype, values, elements, decoded):
        import h5py
        import numpy as np

        path = tmp_path / "status.h5"
        with h5py.File(path, "w") as f:
            start = 1_700_000_000_000_000_000
            f["time"] = np.array([start + i * 1_000_000_000 for i in range(len(values))])
            f["status"] = np.array(values, dtype)

        config = sift_client.data_import.detect_config(path, data_type=DataTypeKey.HDF5_ONE_D)
        assert isinstance(config, Hdf5ImportConfig)
        config.asset_name = f"bit-field-import-{uuid.uuid4().hex[:8]}"
        config.time_format = TimeFormat.ABSOLUTE_UNIX_NANOSECONDS
        column = config["status"]
        column.data_type = ChannelDataType.BIT_FIELD
        column.bit_field_elements = elements

        data_import = _import_and_wait(sift_client, path, config)
        _assert_decoded(sift_client, data_import, elements, decoded)


class TestImportFromPathUploads:
    """Single files can use gzip. A batch is always one ZIP upload."""

    def _csv(self) -> CsvImportConfig:
        return CsvImportConfig(
            asset_name="",
            time_column=CsvTimeColumn(column=1, format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS),
            data_columns=[CsvDataColumn(column=2, name="v", data_type=ChannelDataType.DOUBLE)],
        )

    def _api(self, client=None):
        detect = AsyncMock(return_value=self._csv())
        create_from_upload = AsyncMock(return_value=("import_1", "https://example.test/upload"))
        create_batch_from_upload = AsyncMock(return_value=("import_1", "url"))
        low_level = MagicMock()
        low_level.create_from_upload = create_from_upload
        low_level.create_batch_from_upload = create_batch_from_upload
        client = client or MagicMock()
        client.async_.jobs.get = AsyncMock(return_value=MagicMock())
        client.rest_client.post.return_value.json.return_value = {"jobId": "j1"}
        client.rest_client.request_timeout = 60.0
        api = DataImportAPIAsync(client)
        api.detect_config = detect
        api._low_level_client = low_level
        return api, detect, create_from_upload, create_batch_from_upload

    @pytest.mark.asyncio
    async def test_gzip_upload(self, tmp_path, mock_client):
        path = tmp_path / "test.tdms"
        original = bytes(range(256)) * 8193  # More than two 1 MiB chunks.
        path.write_bytes(original)
        api, _, _, _ = self._api(mock_client)
        post = mock_client.rest_client.post

        def capture(url, *, data, headers, timeout):
            request = Request("POST", url, data=data, headers=headers).prepare()
            body = data.read()
            assert timeout == (60.0, 300.0)
            assert request.headers["Content-Encoding"] == "gzip"
            assert request.headers["Content-Disposition"] == 'attachment; filename="test.tdms"'
            assert int(request.headers["Content-Length"]) == len(body) < len(original)
            assert gzip.decompress(body) == original
            return post.return_value

        post.side_effect = capture
        await api.import_from_path(
            path, config=TdmsImportConfig(asset_name="a"), compression="gzip"
        )
        assert path.read_bytes() == original
        assert not Path(post.call_args.kwargs["data"].name).exists()

    @pytest.mark.asyncio
    @pytest.mark.parametrize("show_progress", [True, False])
    async def test_gzip_progress_tracks_source_bytes(self, tmp_path, show_progress):
        path = tmp_path / "test.tdms"
        path.write_bytes(b"x" * (1024 * 1024 + 17))
        api, _, _, _ = self._api()
        api._job_for_upload = AsyncMock()

        with patch("sift_client._internal.util.file.alive_bar") as progress:
            await api.import_from_path(
                path,
                config=TdmsImportConfig(asset_name="a"),
                compression="gzip",
                show_progress=show_progress,
            )

        assert progress.call_args.args == (path.stat().st_size,)
        assert progress.call_args.kwargs["disable"] is not show_progress
        bar = progress.return_value.__enter__.return_value
        assert bar.call_args_list == [call(1024 * 1024), call(17)]

    @pytest.mark.asyncio
    async def test_concurrent_gzip_imports_keep_targets_separate(self, tmp_path):
        first = tmp_path / "first.tdms"
        second = tmp_path / "second.tdms"
        first.touch()
        second.touch()
        shared = TdmsImportConfig(asset_name="original")
        api, _, create, _ = self._api()

        await asyncio.gather(
            api.import_from_path(
                first, config=shared, asset="a", run="existing", compression="gzip"
            ),
            api.import_from_path(
                second, config=shared, asset="b", run_name="new", compression="gzip"
            ),
        )

        create.assert_has_awaits(
            [
                call(TdmsImportConfig(asset_name="a", run_id="existing"), leave_run_open=False),
                call(TdmsImportConfig(asset_name="b", run_name="new"), leave_run_open=False),
            ],
            any_order=True,
        )
        assert shared == TdmsImportConfig(asset_name="original")

    @pytest.mark.asyncio
    async def test_reused_parquet_config_extracts_footer_per_file(self, tmp_path, parquet_config):
        api, _, create, _ = self._api()
        for name, data, footer in [("a.parquet", b"PAR1a", b"x"), ("b.parquet", b"PAR1bb", b"yy")]:
            path = tmp_path / name
            path.write_bytes(data + footer + len(footer).to_bytes(4, "little") + b"PAR1")

            await api.import_from_path(path, config=parquet_config)

            uploaded = create.await_args.args[0]
            assert (uploaded.footer_offset, uploaded.footer_length) == (len(data), len(footer))
        assert (parquet_config.footer_offset, parquet_config.footer_length) == (0, 0)

    @pytest.mark.asyncio
    async def test_compression_failure_precedes_import_creation(self, tmp_path):
        path = tmp_path / "a.csv"
        path.touch()
        api, _, create, _ = self._api()
        with patch("sift_client.resources.data_imports._write_import_gzip") as compress:
            compress.side_effect = OSError("disk full")
            with pytest.raises(OSError, match="disk full"):
                await api.import_from_path(path, asset="a", compression="gzip")
        create.assert_not_awaited()
        assert not compress.call_args.args[0].parent.exists()

    @pytest.mark.asyncio
    async def test_gzip_cleanup_on_upload_failure(self, tmp_path, mock_client):
        path = tmp_path / "a.csv"
        path.touch()
        api, _, _, _ = self._api(mock_client)
        post = mock_client.rest_client.post
        post.side_effect = OSError("upload failed")
        with pytest.raises(OSError, match="upload failed"):
            await api.import_from_path([path], asset="a", compression="gzip")
        assert path.exists()
        assert not Path(post.call_args.kwargs["data"].name).exists()

    @pytest.mark.asyncio
    @pytest.mark.parametrize("compression", [None, "gzip"])
    async def test_list_uploads_one_zip(self, tmp_path, monkeypatch, compression):
        first = tmp_path / "a.csv"
        second = tmp_path / "b.csv"
        first.write_text("t,v\n")
        second.write_text("t,v\n")
        captured: dict[str, list[str]] = {}

        def upload(_url, file_path, **kwargs):
            import zipfile

            assert kwargs.get("content_encoding") is None
            with zipfile.ZipFile(file_path) as archive:
                captured["names"] = archive.namelist()
            return {"jobId": "j1"}

        monkeypatch.setattr("sift_client.resources.data_imports.upload_file", upload)
        api, _, create_from_upload, create_batch = self._api()

        await api.import_from_path(
            [first, second],
            asset="my_asset",
            show_progress=False,
            leave_run_open=True,
            compression=compression,
        )

        assert captured["names"] == ["a.csv", "b.csv"]
        create_from_upload.assert_not_awaited()
        call = create_batch.await_args
        assert call is not None
        args, kwargs = call
        assert set(args[0]) == {"a.csv", "b.csv"}
        assert kwargs["asset_name"] == "my_asset"
        assert kwargs["run_name"] == "a.csv"
        assert kwargs["run_id"] is None
        assert kwargs["leave_run_open"] is True

    @pytest.mark.asyncio
    @pytest.mark.parametrize(
        ("filename", "options"), [("a.csv", {}), ("data.ZIP", {"compression": "gzip"})]
    )
    async def test_one_path_uploads_original_file(self, tmp_path, mock_client, filename, options):
        path = tmp_path / filename
        path.write_text("t,v\n")
        api, _, create_from_upload, create_batch = self._api(mock_client)

        await api.import_from_path([path], asset="my_asset", config=self._csv(), **options)

        create_from_upload.assert_awaited()
        create_batch.assert_not_awaited()
        kwargs = mock_client.rest_client.post.call_args.kwargs
        assert "Content-Encoding" not in kwargs["headers"]
        assert "timeout" not in kwargs
        assert Path(kwargs["data"].name) == path

    @pytest.mark.asyncio
    async def test_invalid_import_arguments(self, tmp_path):
        first = tmp_path / "nested" / "a.csv"
        first.parent.mkdir()
        first.write_text("t,v\n")
        second = tmp_path / "a.csv"
        second.write_text("t,v\n")
        api, _, _, _ = self._api()

        with pytest.raises(ValueError, match="compression"):
            await api.import_from_path(first, asset="my_asset", compression="brotli")
        with pytest.raises(ValueError, match="distinct names"):
            await api.import_from_path([first, second], asset="my_asset", show_progress=False)
        with pytest.raises(ValueError, match="config"):
            await api.import_from_path(
                [first, tmp_path / "b.csv"],
                asset="my_asset",
                config=self._csv(),
                show_progress=False,
            )
        with pytest.raises(ValueError, match="At least one"):
            await api.import_from_path([], asset="my_asset", show_progress=False)

    @pytest.mark.asyncio
    async def test_data_type_skips_a_known_extension(self, tmp_path, monkeypatch):
        csv_path = tmp_path / "a.csv"
        parquet_path = tmp_path / "b.parquet"
        csv_path.write_text("t,v\n")
        parquet_path.write_bytes(b"")
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *_a, **_k: {"jobId": "j1"}
        )
        api, detect, _, _ = self._api()

        await api.import_from_path(
            [csv_path, parquet_path],
            asset="my_asset",
            data_type=DataTypeKey.PARQUET_FLATDATASET,
            show_progress=False,
        )

        calls = {call.args[0]: call.kwargs["data_type"] for call in detect.await_args_list}
        assert calls[csv_path] is None
        assert calls[parquet_path] is DataTypeKey.PARQUET_FLATDATASET

    @pytest.mark.asyncio
    async def test_missing_asset_raises_before_detect(self, tmp_path):
        first = tmp_path / "a.csv"
        second = tmp_path / "b.csv"
        first.write_text("t,v\n")
        second.write_text("t,v\n")
        api, detect, _, _ = self._api()

        with pytest.raises(ValueError, match="asset"):
            await api.import_from_path([first, second], show_progress=False)

        detect.assert_not_awaited()

    @pytest.mark.asyncio
    async def test_mapping_sets_one_file_and_detects_the_other(self, tmp_path, monkeypatch):
        first = tmp_path / "a.csv"
        second = tmp_path / "b.csv"
        first.write_text("t,v\n")
        second.write_text("t,v\n")
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *_a, **_k: {"jobId": "j1"}
        )
        api, detect, create_from_upload, create_batch = self._api()
        supplied = self._csv()
        supplied.data_columns[0].name = "supplied"
        detected = self._csv()
        detected.data_columns[0].name = "detected"
        detect.return_value = detected

        await api.import_from_path(
            [first, second],
            asset="my_asset",
            config={first.name: supplied},
            show_progress=False,
        )

        detect.assert_awaited_once()
        assert detect.await_args is not None
        assert detect.await_args.args[0] == second
        create_from_upload.assert_not_awaited()
        call = create_batch.await_args
        assert call is not None
        configs = call.args[0]
        assert configs["a.csv"] == supplied
        assert configs["a.csv"] is not supplied
        assert configs["b.csv"] is detected
        assert call.kwargs["asset_name"] == "my_asset"

    @pytest.mark.asyncio
    async def test_mapping_rejects_an_unknown_key_and_a_bare_config(self, tmp_path):
        first = tmp_path / "a.csv"
        second = tmp_path / "b.csv"
        first.write_text("t,v\n")
        second.write_text("t,v\n")
        api, detect, _, _ = self._api()

        with pytest.raises(ValueError, match="does not match"):
            await api.import_from_path(
                [first, second],
                asset="my_asset",
                config={"missing.csv": self._csv()},
                show_progress=False,
            )
        with pytest.raises(ValueError, match="one file"):
            await api.import_from_path(
                [first, second],
                asset="my_asset",
                config=self._csv(),
                show_progress=False,
            )
        detect.assert_not_awaited()

    @pytest.mark.asyncio
    async def test_one_path_accepts_a_config_or_a_mapping(self, tmp_path, monkeypatch):
        path = tmp_path / "a.csv"
        path.write_text("t,v\n")
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *_a, **_k: {"jobId": "j1"}
        )
        api, detect, create_from_upload, create_batch = self._api()
        supplied = self._csv()

        await api.import_from_path([path], asset="my_asset", config=supplied, show_progress=False)
        await api.import_from_path(
            path, asset="my_asset", config={path.name: supplied}, show_progress=False
        )

        detect.assert_not_awaited()
        create_batch.assert_not_awaited()
        assert create_from_upload.await_count == 2
        expected = self._csv()
        expected.asset_name = "my_asset"
        expected.run_name = path.name
        for upload in create_from_upload.await_args_list:
            assert upload.args[0] == expected
        assert supplied == self._csv()


class TestImportFromPathCh10:
    """A Chapter 10 file skips detection and imports with a default config."""

    def _api(self, tmp_path, *names):
        for name in names:
            (tmp_path / name).write_bytes(b"")
        detect = AsyncMock()
        create_from_upload = AsyncMock(return_value=("import_1", "url"))
        create_batch_from_upload = AsyncMock(return_value=("import_1", "url"))
        low_level = MagicMock()
        low_level.create_from_upload = create_from_upload
        low_level.create_batch_from_upload = create_batch_from_upload
        api = DataImportAPIAsync(MagicMock())
        api.detect_config = detect
        api._low_level_client = low_level
        api.client.async_.jobs.get = AsyncMock(return_value=MagicMock())
        return api, detect, create_from_upload, create_batch_from_upload

    @pytest.mark.asyncio
    async def test_default_config_without_detect(self, tmp_path, monkeypatch):
        monkeypatch.setattr(
            "sift_client.resources.data_imports.upload_file", lambda *_a, **_k: {"jobId": "j1"}
        )
        api, detect, create_from_upload, _ = self._api(tmp_path, "flight.ch10")

        await api.import_from_path(tmp_path / "flight.ch10", asset="my_asset", show_progress=False)

        detect.assert_not_awaited()
        call = create_from_upload.await_args
        assert call is not None
        assert call.args[0] == Ch10ImportConfig(asset_name="my_asset", run_name="flight.ch10")

    @pytest.mark.asyncio
    async def test_run_rejected_before_upload(self, tmp_path):
        api, _, _, _ = self._api(tmp_path, "flight.ch10")
        grpc_client = MagicMock()
        api._low_level_client = DataImportsLowLevelClient(grpc_client=grpc_client)

        with pytest.raises(ValueError, match="existing run"):
            await api.import_from_path(
                tmp_path / "flight.ch10", asset="my_asset", run="run_123", show_progress=False
            )

        grpc_client.get_stub.assert_not_called()

    @pytest.mark.asyncio
    async def test_list_rejected_before_detect(self, tmp_path):
        api, detect, _, create_batch_from_upload = self._api(tmp_path, "run.csv", "flight.ch10")

        with pytest.raises(ValueError, match="in a list"):
            await api.import_from_path(
                [tmp_path / "run.csv", tmp_path / "flight.ch10"],
                asset="my_asset",
                show_progress=False,
            )

        detect.assert_not_awaited()
        create_batch_from_upload.assert_not_awaited()

    @pytest.mark.asyncio
    async def test_list_rejects_supplied_ch10_config(self, tmp_path):
        api, detect, _, _ = self._api(tmp_path, "run.csv", "flight.bin")

        with pytest.raises(ValueError, match="in a list"):
            await api.import_from_path(
                [tmp_path / "run.csv", tmp_path / "flight.bin"],
                config={tmp_path / "flight.bin": Ch10ImportConfig(asset_name="")},
                asset="my_asset",
                show_progress=False,
            )

        detect.assert_not_awaited()

    @pytest.mark.asyncio
    async def test_detect_config_raises(self, tmp_path):
        (tmp_path / "flight.ch10").write_bytes(b"")

        with pytest.raises(ValueError, match="no config to detect"):
            await _data_imports_api(MagicMock()).detect_config(tmp_path / "flight.ch10")
