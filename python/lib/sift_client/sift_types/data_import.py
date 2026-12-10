from __future__ import annotations

import warnings
from abc import ABC, abstractmethod
from datetime import datetime, timezone
from enum import Enum
from typing import TYPE_CHECKING, Any, ClassVar, Union

import pandas as pd  # noqa: TC002
from pydantic import BaseModel, ConfigDict, Field, model_validator
from sift.common.type.v1.channel_config_pb2 import ChannelConfig as ChannelConfigProto
from sift.common.type.v1.channel_enum_type_pb2 import ChannelEnumType as ChannelEnumTypeProto
from sift.data_imports.v2.data_imports_pb2 import (
    CH10_PARSE_ERROR_POLICY_FAIL_ON_ERROR,
    CH10_PARSE_ERROR_POLICY_IGNORE_ERROR,
    DATA_TYPE_KEY_CH10,
    DATA_TYPE_KEY_CSV,
    DATA_TYPE_KEY_HDF5,
    DATA_TYPE_KEY_MCAP,
    DATA_TYPE_KEY_PARQUET_FLATDATASET,
    DATA_TYPE_KEY_PARQUET_SINGLE_CHANNEL_PER_ROW,
    DATA_TYPE_KEY_TDMS,
    DATA_TYPE_KEY_ULOG,
    MCAP_COMPLEX_TYPES_IMPORT_MODE_BOTH,
    MCAP_COMPLEX_TYPES_IMPORT_MODE_BYTES,
    MCAP_COMPLEX_TYPES_IMPORT_MODE_IGNORE,
    MCAP_COMPLEX_TYPES_IMPORT_MODE_STRING,
    MCAP_PARSE_ERROR_POLICY_FAIL_ON_ERROR,
    MCAP_PARSE_ERROR_POLICY_IGNORE_ERROR,
    PARQUET_COMPLEX_TYPES_IMPORT_MODE_BOTH,
    PARQUET_COMPLEX_TYPES_IMPORT_MODE_BYTES,
    PARQUET_COMPLEX_TYPES_IMPORT_MODE_IGNORE,
    PARQUET_COMPLEX_TYPES_IMPORT_MODE_STRING,
    TDMS_COMPLEX_COMPONENT_IMAGINARY,
    TDMS_COMPLEX_COMPONENT_REAL,
    TDMS_COMPLEX_COMPONENT_UNSPECIFIED,
    TDMS_FALLBACK_METHOD_FAIL_ON_ERROR,
    TDMS_FALLBACK_METHOD_IGNORE_ERROR,
    TDMS_FALLBACK_METHOD_UNSPECIFIED,
    ULOG_PARSE_ERROR_POLICY_FAIL_ON_ERROR,
    ULOG_PARSE_ERROR_POLICY_IGNORE_ERROR,
)
from sift.data_imports.v2.data_imports_pb2 import Ch10Config as Ch10ConfigProto
from sift.data_imports.v2.data_imports_pb2 import Ch10ParseErrorPolicy as Ch10ParseErrorPolicyProto
from sift.data_imports.v2.data_imports_pb2 import CsvConfig as CsvConfigProto
from sift.data_imports.v2.data_imports_pb2 import CsvTimeColumn as CsvTimeColumnProto
from sift.data_imports.v2.data_imports_pb2 import DataImport as DataImportProto
from sift.data_imports.v2.data_imports_pb2 import DataImportStatus as DataImportStatusProto
from sift.data_imports.v2.data_imports_pb2 import Hdf5Config as Hdf5ConfigProto
from sift.data_imports.v2.data_imports_pb2 import Hdf5DataConfig as Hdf5DataConfigProto
from sift.data_imports.v2.data_imports_pb2 import (
    McapComplexTypesImportMode as McapComplexTypesImportModeProto,
)
from sift.data_imports.v2.data_imports_pb2 import McapConfig as McapConfigProto
from sift.data_imports.v2.data_imports_pb2 import McapDataConfig as McapDataConfigProto
from sift.data_imports.v2.data_imports_pb2 import McapParseErrorPolicy as McapParseErrorPolicyProto
from sift.data_imports.v2.data_imports_pb2 import McapRos2Selector as McapRos2SelectorProto
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetComplexTypesImportMode as ParquetComplexTypesImportModeProto,
)
from sift.data_imports.v2.data_imports_pb2 import ParquetConfig as ParquetConfigProto
from sift.data_imports.v2.data_imports_pb2 import ParquetDataColumn as ParquetDataColumnProto
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetFlatDatasetConfig as ParquetFlatDatasetConfigProto,
)
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetSingleChannelPerRowConfig as ParquetSingleChannelPerRowConfigProto,
)
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetSingleChannelPerRowMultiChannelConfig as ParquetSingleChannelPerRowMultiChannelConfigProto,
)
from sift.data_imports.v2.data_imports_pb2 import (
    ParquetSingleChannelPerRowSingleChannelConfig as ParquetSingleChannelPerRowSingleChannelConfigProto,
)
from sift.data_imports.v2.data_imports_pb2 import ParquetTimeColumn as ParquetTimeColumnProto
from sift.data_imports.v2.data_imports_pb2 import TdmsComplexComponent as TdmsComplexComponentProto
from sift.data_imports.v2.data_imports_pb2 import TDMSConfig as TDMSConfigProto
from sift.data_imports.v2.data_imports_pb2 import TdmsDataConfig as TdmsDataConfigProto
from sift.data_imports.v2.data_imports_pb2 import TdmsFallbackMethod as TdmsFallbackMethodProto
from sift.data_imports.v2.data_imports_pb2 import TimeFormat as TimeFormatProto
from sift.data_imports.v2.data_imports_pb2 import UlogConfig as UlogConfigProto
from sift.data_imports.v2.data_imports_pb2 import UlogDataConfig as UlogDataConfigProto
from sift.data_imports.v2.data_imports_pb2 import UlogParseErrorPolicy as UlogParseErrorPolicyProto

from sift_client._internal.time import to_timestamp_nanos, to_timestamp_pb
from sift_client._internal.util.util import caller_stacklevel
from sift_client.errors import SiftIgnoredInputWarning
from sift_client.sift_types._base import BaseType, SiftEnum
from sift_client.sift_types.channel import ChannelBitFieldElement, ChannelDataType

if TYPE_CHECKING:
    from google.protobuf.descriptor import EnumDescriptor

    from sift_client.client import SiftClient


class TimeFormat(SiftEnum):
    """Supported time formats for data import columns."""

    RELATIVE_NANOSECONDS = TimeFormatProto.TIME_FORMAT_RELATIVE_NANOSECONDS
    RELATIVE_MICROSECONDS = TimeFormatProto.TIME_FORMAT_RELATIVE_MICROSECONDS
    RELATIVE_MILLISECONDS = TimeFormatProto.TIME_FORMAT_RELATIVE_MILLISECONDS
    RELATIVE_SECONDS = TimeFormatProto.TIME_FORMAT_RELATIVE_SECONDS
    RELATIVE_MINUTES = TimeFormatProto.TIME_FORMAT_RELATIVE_MINUTES
    RELATIVE_HOURS = TimeFormatProto.TIME_FORMAT_RELATIVE_HOURS
    ABSOLUTE_RFC3339 = TimeFormatProto.TIME_FORMAT_ABSOLUTE_RFC3339
    ABSOLUTE_DATETIME = TimeFormatProto.TIME_FORMAT_ABSOLUTE_DATETIME
    ABSOLUTE_UNIX_SECONDS = TimeFormatProto.TIME_FORMAT_ABSOLUTE_UNIX_SECONDS
    ABSOLUTE_UNIX_MILLISECONDS = TimeFormatProto.TIME_FORMAT_ABSOLUTE_UNIX_MILLISECONDS
    ABSOLUTE_UNIX_MICROSECONDS = TimeFormatProto.TIME_FORMAT_ABSOLUTE_UNIX_MICROSECONDS
    ABSOLUTE_UNIX_NANOSECONDS = TimeFormatProto.TIME_FORMAT_ABSOLUTE_UNIX_NANOSECONDS
    CUSTOM = TimeFormatProto.TIME_FORMAT_CUSTOM

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return TimeFormatProto.DESCRIPTOR

    @property
    def is_relative(self) -> bool:
        """Checks if the time format is relative based on name prefix."""
        return self.name.startswith("RELATIVE_")


class DataTypeKey(Enum):
    """Supported file types and layouts for data import detection."""

    CSV = "csv"
    PARQUET_FLATDATASET = "parquet_flatdataset"
    PARQUET_SINGLE_CHANNEL_PER_ROW = "parquet_single_channel_per_row"
    TDMS = "tdms"
    HDF5_ONE_D = "hdf5_one_d"
    HDF5_TWO_D = "hdf5_two_d"
    HDF5_COMPOUND = "hdf5_compound"
    ULOG = "ulog"
    MCAP = "mcap"
    CH10 = "ch10"


DATA_TYPE_KEY_TO_PROTO = {
    DataTypeKey.CSV: DATA_TYPE_KEY_CSV,
    DataTypeKey.PARQUET_FLATDATASET: DATA_TYPE_KEY_PARQUET_FLATDATASET,
    DataTypeKey.PARQUET_SINGLE_CHANNEL_PER_ROW: DATA_TYPE_KEY_PARQUET_SINGLE_CHANNEL_PER_ROW,
    DataTypeKey.TDMS: DATA_TYPE_KEY_TDMS,
    DataTypeKey.HDF5_ONE_D: DATA_TYPE_KEY_HDF5,
    DataTypeKey.HDF5_TWO_D: DATA_TYPE_KEY_HDF5,
    DataTypeKey.HDF5_COMPOUND: DATA_TYPE_KEY_HDF5,
    DataTypeKey.ULOG: DATA_TYPE_KEY_ULOG,
    DataTypeKey.MCAP: DATA_TYPE_KEY_MCAP,
    DataTypeKey.CH10: DATA_TYPE_KEY_CH10,
}


EXTENSION_TO_DATA_TYPE_KEY: dict[str, DataTypeKey] = {
    ".csv": DataTypeKey.CSV,
    ".tdms": DataTypeKey.TDMS,
    ".ulg": DataTypeKey.ULOG,
    ".mcap": DataTypeKey.MCAP,
    ".ch10": DataTypeKey.CH10,
    ".c10": DataTypeKey.CH10,
}


class TimeColumnBase(BaseModel, ABC):
    """Base class for time column configurations.

    Attributes:
        format: The time format used in this column. Optional at construction
            so that ``detect_config`` can apply the standard precedence chain
            (caller-passed ``time_format`` > server-detected format >
            ``ABSOLUTE_UNIX_NANOSECONDS`` fallback). Importing without a
            format set raises ``ValueError``.
        custom_format: Unix date format, e.g. ``%m-%d-%Y %H:%M:%S``. Required at
            import when ``format`` is ``TimeFormat.CUSTOM``; ignored otherwise.
        relative_start_time: Required when using a relative time format.
            Pass a ``pd.Timestamp`` for nanosecond precision.
    """

    # pd.Timestamp has no pydantic schema, so it is validated with isinstance.
    model_config = ConfigDict(arbitrary_types_allowed=True)

    format: TimeFormat | None = None
    custom_format: str = ""
    relative_start_time: pd.Timestamp | datetime | None = None

    def _check_custom_format(self) -> None:
        """Raise if the format is custom with no format string.

        Runs at construction and again at import, because assigning ``format``
        or ``custom_format`` after construction is not validated.
        """
        if self.format == TimeFormat.CUSTOM and not self.custom_format.strip():
            raise ValueError(
                "'custom_format' is required when using TimeFormat.CUSTOM. "
                'Set config.time_column.custom_format, e.g. "%m-%d-%Y %H:%M:%S".'
            )

    @model_validator(mode="after")
    def _validate_custom_format(self) -> TimeColumnBase:
        self._check_custom_format()
        return self

    @model_validator(mode="after")
    def _check_relative_start_time(self) -> TimeColumnBase:
        if self.format is not None and self.format.is_relative and self.relative_start_time is None:
            raise ValueError(
                f"'relative_start_time' is required when using a relative time format ({self.format.name})."
            )
        return self


class DataColumnBase(BaseModel, ABC):
    """Base class for data column definitions.

    Attributes:
        name: Channel name.
        data_type: The data type of the channel values.
        units: Optional units string. On a bit field channel, every element
            shows these units.
        description: Optional channel description. On a bit field channel,
            every element shows this description.
        enum_types: Mapping of enum name to key. Only valid when ``data_type``
            is ``ChannelDataType.ENUM``.
        bit_field_elements: Named bit ranges within each value. Only valid when
            ``data_type`` is ``ChannelDataType.BIT_FIELD``, and only on formats
            that support bit fields. Each element reads back as an unsigned
            integer. Elements can't have their own units or description.
    """

    # The ULog and MCAP import jobs only accept the file's native scalar types
    # as overrides, so they reject BIT_FIELD after the upload.
    _supports_bit_fields: ClassVar[bool] = True

    name: str
    data_type: ChannelDataType
    units: str = ""
    description: str = ""
    enum_types: dict[str, int] | None = None
    bit_field_elements: list[ChannelBitFieldElement] | None = None

    @model_validator(mode="after")
    def _check_channel_type_fields(self) -> DataColumnBase:
        # mypy can't call a decorated validator directly, so the checks live in
        # a plain method that _channel_config_proto can also call.
        self._validate_channel_type_fields()
        return self

    def _validate_channel_type_fields(self) -> None:
        """Raise if ``enum_types`` or ``bit_field_elements`` don't match ``data_type``.

        Assigning fields bypasses the model validators, so this also runs when
        the column is converted to proto before an import.
        """
        if self.data_type == ChannelDataType.ENUM or self.enum_types:
            if self.data_type != ChannelDataType.ENUM:
                raise ValueError(
                    f"'enum_types' requires data_type ChannelDataType.ENUM "
                    f"({self.name} is {self.data_type.name})."
                )
            if not self.enum_types:
                raise ValueError(
                    f"data_type ChannelDataType.ENUM requires 'enum_types' ({self.name})."
                )
            if len(set(self.enum_types.values())) != len(self.enum_types):
                raise ValueError(f"'enum_types' contains duplicate keys ({self.name}).")
        if self.data_type == ChannelDataType.BIT_FIELD or self.bit_field_elements:
            if not self._supports_bit_fields:
                raise ValueError(
                    f"{type(self).__name__} doesn't support ChannelDataType.BIT_FIELD "
                    f"({self.name})."
                )
            if self.data_type != ChannelDataType.BIT_FIELD:
                raise ValueError(
                    f"'bit_field_elements' requires data_type ChannelDataType.BIT_FIELD "
                    f"({self.name} is {self.data_type.name})."
                )
            if not self.bit_field_elements:
                raise ValueError(
                    f"data_type ChannelDataType.BIT_FIELD requires 'bit_field_elements' "
                    f"({self.name})."
                )
            names = [el.name for el in self.bit_field_elements]
            if len(set(names)) != len(names):
                raise ValueError(f"'bit_field_elements' contains duplicate names ({self.name}).")
            next_free_bit = 0
            for el in sorted(self.bit_field_elements, key=lambda el: el.index):
                if el.index < 0 or el.bit_count < 1:
                    raise ValueError(
                        f"bit field element '{el.name}' needs index >= 0 and bit_count >= 1 "
                        f"({self.name})."
                    )
                if el.index < next_free_bit:
                    raise ValueError(
                        f"bit field element '{el.name}' overlaps another element ({self.name})."
                    )
                next_free_bit = el.index + el.bit_count

    def _channel_config_proto(self) -> ChannelConfigProto:
        self._validate_channel_type_fields()
        proto = ChannelConfigProto(
            name=self.name,
            data_type=self.data_type.value,
            units=self.units,
            description=self.description,
        )
        if self.enum_types:
            proto.enum_types.extend(
                ChannelEnumTypeProto(name=name, key=key) for name, key in self.enum_types.items()
            )
        if self.bit_field_elements:
            proto.bit_field_elements.extend(el._to_proto() for el in self.bit_field_elements)
        return proto


def _enum_types_from_proto(channel_config: ChannelConfigProto) -> dict[str, int] | None:
    return {e.name: e.key for e in channel_config.enum_types} or None


def _bit_field_elements_from_proto(
    channel_config: ChannelConfigProto,
) -> list[ChannelBitFieldElement] | None:
    return [
        ChannelBitFieldElement._from_proto(el) for el in channel_config.bit_field_elements
    ] or None


class ImportConfigBase(BaseModel, ABC):
    """Base class for all import configurations.

    Attributes:
        asset_name: Name of the asset to import data into.
        run_name: Name for the run. Ignored if ``run_id`` is set.
        run_id: ID of an existing run to append data to.
        proto: The proto this config was built from, if any. For reference
            only. Edits to the config don't change it.
    """

    # pd.Timestamp (relative_start_time) has no pydantic schema, so it is
    # validated with isinstance.
    model_config = ConfigDict(arbitrary_types_allowed=True)

    asset_name: str
    run_name: str | None = None
    run_id: str | None = None
    proto: Any | None = Field(default=None, exclude=True)

    @abstractmethod
    def _get_time_format(self) -> TimeFormat | None:
        """Return the time format, wherever this config type stores it."""

    @abstractmethod
    def _set_time_format(self, time_format: TimeFormat) -> None:
        """Set the time format. A no-op for formats with no configurable time format."""

    @abstractmethod
    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        """Return the relative start time, wherever this config type stores it."""

    @abstractmethod
    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        """Set the relative start time, wherever this config type stores it."""

    def _apply_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        """Set the relative start time on a detected config.

        It is set only when the current time format is relative; otherwise it
        is ignored with a warning.
        """
        time_format = self._get_time_format()
        if time_format is None or not time_format.is_relative:
            warnings.warn(
                "'relative_start_time' is ignored because the time format "
                f"({time_format.name if time_format else 'unset'}) is not relative.",
                SiftIgnoredInputWarning,
                stacklevel=caller_stacklevel(),
            )
            return
        self._set_relative_start_time(relative_start_time)

    def _validate_relative_start_time(self) -> None:
        """Raise if the time format is relative with no start time.

        Assigning a time format bypasses the config validators, so a
        ``time_format`` override is checked here before an auto-detected
        config is imported.
        """
        time_format = self._get_time_format()
        if (
            time_format is not None
            and time_format.is_relative
            and self._get_relative_start_time() is None
        ):
            raise ValueError(
                f"'relative_start_time' is required when using a relative time format ({time_format.name})."
            )


class CsvTimeColumn(TimeColumnBase):
    """Time column configuration for CSV imports.

    Attributes:
        column: The 1-indexed column number of the time column.
    """

    column: int

    def _to_proto(self) -> CsvTimeColumnProto:
        if self.format is None:
            raise ValueError(
                "CsvTimeColumn.format must be set before importing. "
                "Pass time_format to detect_config/import_from_path, or set "
                "config.time_column.format explicitly."
            )
        self._check_custom_format()
        proto = CsvTimeColumnProto(
            column_number=self.column,
            format=self.format.value,
            custom_format=self.custom_format,
        )
        if self.relative_start_time is not None:
            proto.relative_start_time.CopyFrom(to_timestamp_pb(self.relative_start_time))
        return proto


class CsvDataColumn(DataColumnBase):
    """A data column definition for CSV imports.

    Attributes:
        column: The 1-indexed column number.
    """

    column: int


class CsvImportConfig(ImportConfigBase):
    """Configuration for importing a CSV file.

    Attributes:
        first_data_row: The first row containing data (1-indexed). Defaults to 2 to skip a header row.
        time_column: Time column configuration.
        data_columns: List of data column definitions.
    """

    first_data_row: int = 2
    time_column: CsvTimeColumn
    data_columns: list[CsvDataColumn]

    def __getitem__(self, name: str) -> CsvDataColumn:
        """Look up a data column by channel name.

        Example::

            config["temperature"].data_type = ChannelDataType.FLOAT
        """
        for dc in self.data_columns:
            if dc.name == name:
                return dc
        raise KeyError(f"No data column named '{name}'")

    def _get_time_format(self) -> TimeFormat | None:
        return self.time_column.format

    def _set_time_format(self, time_format: TimeFormat) -> None:
        self.time_column.format = time_format

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.time_column.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.time_column.relative_start_time = relative_start_time

    def _to_proto(self) -> CsvConfigProto:
        if not self.data_columns:
            raise ValueError("Config has no data columns. Add at least one before importing.")
        return CsvConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            first_data_row=self.first_data_row,
            time_column=self.time_column._to_proto(),
            data_columns={dc.column: dc._channel_config_proto() for dc in self.data_columns},
        )

    @classmethod
    def _from_proto(cls, proto: CsvConfigProto) -> CsvImportConfig:
        """Create from a proto CsvConfig (e.g. from DetectConfig response)."""
        relative_start_time = None
        if proto.time_column.HasField("relative_start_time"):
            relative_start_time = to_timestamp_nanos(proto.time_column.relative_start_time)
        time_format = TimeFormat._from_proto_or_none(proto.time_column.format)
        time_column = CsvTimeColumn(
            column=proto.time_column.column_number,
            format=time_format,
            custom_format=proto.time_column.custom_format,
            relative_start_time=relative_start_time,
        )
        data_columns = [
            CsvDataColumn(
                column=col_num,
                name=ch_cfg.name,
                data_type=ChannelDataType(ch_cfg.data_type),
                units=ch_cfg.units,
                description=ch_cfg.description,
                enum_types=_enum_types_from_proto(ch_cfg),
                bit_field_elements=_bit_field_elements_from_proto(ch_cfg),
            )
            for col_num, ch_cfg in proto.data_columns.items()
        ]
        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            run_id=proto.run_id or None,
            first_data_row=proto.first_data_row or 2,
            time_column=time_column,
            data_columns=data_columns,
        )


class ParquetComplexTypesImportMode(SiftEnum):
    """Controls how complex Parquet types (maps, lists, structs) are imported."""

    IGNORE = PARQUET_COMPLEX_TYPES_IMPORT_MODE_IGNORE
    BOTH = PARQUET_COMPLEX_TYPES_IMPORT_MODE_BOTH
    STRING = PARQUET_COMPLEX_TYPES_IMPORT_MODE_STRING
    BYTES = PARQUET_COMPLEX_TYPES_IMPORT_MODE_BYTES

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return ParquetComplexTypesImportModeProto.DESCRIPTOR


class ParquetTimeColumn(TimeColumnBase):
    """Time column configuration for Parquet imports.

    Attributes:
        path: The column path in the Parquet schema (e.g. ``"timestamp"``).
    """

    path: str

    def _to_proto(self) -> ParquetTimeColumnProto:
        if not self.path:
            raise ValueError("ParquetTimeColumn.path must be set before importing.")
        if self.format is None:
            raise ValueError(
                "ParquetTimeColumn.format must be set before importing. "
                "Pass time_format to detect_config/import_from_path, or set "
                "config.time_column.format explicitly."
            )
        self._check_custom_format()
        proto = ParquetTimeColumnProto(
            path=self.path,
            format=self.format.value,
            custom_format=self.custom_format,
        )
        if self.relative_start_time is not None:
            proto.relative_start_time.CopyFrom(to_timestamp_pb(self.relative_start_time))
        return proto

    @classmethod
    def _from_proto(cls, proto: ParquetTimeColumnProto) -> ParquetTimeColumn:
        relative_start_time = None
        if proto.HasField("relative_start_time"):
            relative_start_time = to_timestamp_nanos(proto.relative_start_time)

        fmt = TimeFormat._from_proto_or_none(proto.format)
        return cls(
            path=proto.path or "",
            format=fmt,
            custom_format=proto.custom_format,
            relative_start_time=relative_start_time,
        )


class ParquetDataColumn(DataColumnBase):
    """A data column definition for Parquet flat dataset imports.

    Attributes:
        path: The column path in the Parquet schema.
    """

    path: str


class ParquetFlatDatasetImportConfig(ImportConfigBase):
    """Configuration for importing a Parquet file with a flat dataset layout.

    Each column in the file maps to a separate channel.

    Attributes:
        time_column: Time column configuration.
        data_columns: List of data column definitions.
        footer_offset: Byte offset where the Parquet footer begins. Populated
            automatically when using ``detect_config``.
        footer_length: Length of the Parquet footer in bytes. Populated
            automatically when using ``detect_config``.
        complex_types_import_mode: How to handle complex Parquet types.
    """

    time_column: ParquetTimeColumn
    data_columns: list[ParquetDataColumn]
    footer_offset: int = 0
    footer_length: int = 0
    complex_types_import_mode: ParquetComplexTypesImportMode = ParquetComplexTypesImportMode.IGNORE

    def __getitem__(self, name: str) -> ParquetDataColumn:
        """Look up a data column by channel name.

        Example::

            config["temperature"].data_type = ChannelDataType.FLOAT
        """
        for dc in self.data_columns:
            if dc.name == name:
                return dc
        raise KeyError(f"No data column named '{name}'")

    def _get_time_format(self) -> TimeFormat | None:
        return self.time_column.format

    def _set_time_format(self, time_format: TimeFormat) -> None:
        self.time_column.format = time_format

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.time_column.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.time_column.relative_start_time = relative_start_time

    def _to_proto(self) -> ParquetConfigProto:
        if not self.data_columns:
            raise ValueError("Config has no data columns. Add at least one before importing.")
        flat_dataset = ParquetFlatDatasetConfigProto(
            time_column=self.time_column._to_proto(),
            data_columns=[
                ParquetDataColumnProto(
                    path=dc.path,
                    channel_config=dc._channel_config_proto(),
                )
                for dc in self.data_columns
            ],
        )
        return ParquetConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            flat_dataset=flat_dataset,
            footer_offset=self.footer_offset,
            footer_length=self.footer_length,
            complex_types_import_mode=self.complex_types_import_mode.value,
        )

    @classmethod
    def _from_proto(
        cls,
        proto: ParquetConfigProto,
        footer_offset: int = 0,
        footer_length: int = 0,
    ) -> ParquetFlatDatasetImportConfig:
        """Create from a proto ParquetConfig with a flat_dataset config."""
        fd = proto.flat_dataset
        time_column = ParquetTimeColumn._from_proto(fd.time_column)
        data_columns = [
            ParquetDataColumn(
                path=dc.path,
                name=dc.channel_config.name,
                data_type=ChannelDataType(dc.channel_config.data_type),
                units=dc.channel_config.units,
                description=dc.channel_config.description,
                enum_types=_enum_types_from_proto(dc.channel_config),
                bit_field_elements=_bit_field_elements_from_proto(dc.channel_config),
            )
            for dc in fd.data_columns
        ]
        mode = proto.complex_types_import_mode
        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            run_id=proto.run_id or None,
            time_column=time_column,
            data_columns=data_columns,
            footer_offset=footer_offset or proto.footer_offset,
            footer_length=footer_length or proto.footer_length,
            complex_types_import_mode=ParquetComplexTypesImportMode(mode)
            if mode
            else ParquetComplexTypesImportMode.IGNORE,
        )


class ParquetSingleChannelConfig(DataColumnBase):
    """Configuration for a single-channel Parquet single-channel-per-row import.

    Attributes:
        data_path: The column path containing channel data.
    """

    data_path: str


class ParquetMultiChannelConfig(BaseModel):
    """Configuration for a multi-channel Parquet single-channel-per-row import.

    Attributes:
        name_path: The column path that identifies the channel name per row.
        data_path: The column path containing channel data.
    """

    name_path: str
    data_path: str


class ParquetSingleChannelPerRowImportConfig(ImportConfigBase):
    """Configuration for importing a Parquet file where each row represents
    a single channel's data point.

    Exactly one of ``single_channel`` or ``multi_channel`` must be set before
    importing. When returned by ``detect_config()``, neither field is populated
    and must be filled in before passing the config to ``import_from_path()``.

    Attributes:
        time_column: Time column configuration.
        single_channel: Set when the entire file contains data for one channel.
        multi_channel: Set when each row identifies its channel via a name column.
        footer_offset: Byte offset where the Parquet footer begins. Populated
            automatically when using ``detect_config``.
        footer_length: Length of the Parquet footer in bytes. Populated
            automatically when using ``detect_config``.
        complex_types_import_mode: How to handle complex Parquet types.
    """

    time_column: ParquetTimeColumn
    single_channel: ParquetSingleChannelConfig | None = None
    multi_channel: ParquetMultiChannelConfig | None = None
    footer_offset: int = 0
    footer_length: int = 0
    complex_types_import_mode: ParquetComplexTypesImportMode = ParquetComplexTypesImportMode.IGNORE

    @model_validator(mode="after")
    def _check_channel_config(self) -> ParquetSingleChannelPerRowImportConfig:
        if self.single_channel is not None and self.multi_channel is not None:
            raise ValueError(
                "Exactly one of 'single_channel' or 'multi_channel' must be set, not both."
            )
        return self

    def _get_time_format(self) -> TimeFormat | None:
        return self.time_column.format

    def _set_time_format(self, time_format: TimeFormat) -> None:
        self.time_column.format = time_format

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.time_column.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.time_column.relative_start_time = relative_start_time

    def _to_proto(self) -> ParquetConfigProto:
        if self.single_channel is None and self.multi_channel is None:
            raise ValueError(
                "Either 'single_channel' or 'multi_channel' must be set before importing. "
                "If this config was returned by detect_config(), set one of these fields "
                "to specify the channel layout."
            )
        scpr = ParquetSingleChannelPerRowConfigProto(
            time_column=self.time_column._to_proto(),
        )
        if self.single_channel is not None:
            sc = self.single_channel
            scpr.single_channel.CopyFrom(
                ParquetSingleChannelPerRowSingleChannelConfigProto(
                    data_path=sc.data_path,
                    channel=sc._channel_config_proto(),
                )
            )
        elif self.multi_channel is not None:
            scpr.multi_channel.CopyFrom(
                ParquetSingleChannelPerRowMultiChannelConfigProto(
                    name_path=self.multi_channel.name_path,
                    data_path=self.multi_channel.data_path,
                )
            )
        return ParquetConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            single_channel_per_row=scpr,
            footer_offset=self.footer_offset,
            footer_length=self.footer_length,
            complex_types_import_mode=self.complex_types_import_mode.value,
        )

    @classmethod
    def _from_proto(
        cls,
        proto: ParquetConfigProto,
        footer_offset: int = 0,
        footer_length: int = 0,
    ) -> ParquetSingleChannelPerRowImportConfig:
        """Create from a proto ParquetConfig with a single_channel_per_row config."""
        scpr = proto.single_channel_per_row

        time_column = ParquetTimeColumn._from_proto(scpr.time_column)

        single_channel = None
        multi_channel = None
        if scpr.HasField("single_channel"):
            sc = scpr.single_channel
            single_channel = ParquetSingleChannelConfig(
                data_path=sc.data_path,
                name=sc.channel.name,
                data_type=ChannelDataType(sc.channel.data_type),
                units=sc.channel.units,
                description=sc.channel.description,
                enum_types=_enum_types_from_proto(sc.channel),
                bit_field_elements=_bit_field_elements_from_proto(sc.channel),
            )
        elif scpr.HasField("multi_channel"):
            mc = scpr.multi_channel
            multi_channel = ParquetMultiChannelConfig(
                name_path=mc.name_path,
                data_path=mc.data_path,
            )

        mode = proto.complex_types_import_mode
        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            run_id=proto.run_id or None,
            time_column=time_column,
            single_channel=single_channel,
            multi_channel=multi_channel,
            footer_offset=footer_offset or proto.footer_offset,
            footer_length=footer_length or proto.footer_length,
            complex_types_import_mode=ParquetComplexTypesImportMode(mode)
            if mode
            else ParquetComplexTypesImportMode.IGNORE,
        )


class TdmsFallbackMethod(SiftEnum):
    """Controls handling of TDMS channels without timing information
    during auto-detection.

    Auto-detection runs when you call ``detect_tdms_config`` or when
    you import a ``TdmsImportConfig`` with empty ``data``.

    A channel has timing information when the group defines an
    ``xchannel``, the first channel is a ``TimeStamp`` type, or the
    channel has waveform properties (``wf_start_offset`` +
    ``wf_increment``).

    Use ``IGNORE_ERROR`` when a file mixes timeseries and
    non-timeseries data (e.g., binary blobs, spectra) and you want the
    non-timeseries channels skipped. Alternatively, build
    ``TdmsImportConfig.data`` explicitly to import only the valid
    timeseries channels.
    """

    FAIL_ON_ERROR = TDMS_FALLBACK_METHOD_FAIL_ON_ERROR
    """Raise if any channel lacks timing information."""

    IGNORE_ERROR = TDMS_FALLBACK_METHOD_IGNORE_ERROR
    """Skip channels that lack timing information."""

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return TdmsFallbackMethodProto.DESCRIPTOR


class TdmsComplexComponent(SiftEnum):
    """Selects which component to import from complex-valued TDMS data."""

    REAL = TDMS_COMPLEX_COMPONENT_REAL
    IMAGINARY = TDMS_COMPLEX_COMPONENT_IMAGINARY

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return TdmsComplexComponentProto.DESCRIPTOR


class TdmsDataColumn(DataColumnBase):
    """Per-channel configuration for TDMS imports.

    Attributes:
        group_name: The TDMS group name.
        channel_name: The TDMS channel name.
        time_channel_name: Explicit time channel. If unset, assumes waveform properties.
        scaled: Whether to import scaled or raw values. Defaults to True.
        complex_component: Which component to import for complex types. Defaults to real.
    """

    group_name: str
    channel_name: str
    time_channel_name: str | None = None
    scaled: bool | None = None
    complex_component: TdmsComplexComponent | None = None


class TdmsImportConfig(ImportConfigBase):
    """Configuration for importing a TDMS file.

    Attributes:
        start_time_override: Override the ``wf_start_time`` metadata field for all channels.
            Useful when waveform channels have ``wf_increment`` but no ``wf_start_time``.
        data: Per-channel configurations. If empty, ingests everything using the fallback method.
        fallback_method: How to handle channels with missing timing information.
        time_format: Time format for time channels not using the TDMS timestamp type.
        relative_start_time: Relative start time for channels using a non-standard time channel.
            Pass a ``pd.Timestamp`` for nanosecond precision.
        import_file_properties: If true, imports TDMS file properties as run metadata.
    """

    start_time_override: datetime | None = None
    data: list[TdmsDataColumn] = []
    fallback_method: TdmsFallbackMethod = TdmsFallbackMethod.FAIL_ON_ERROR
    time_format: TimeFormat | None = None
    relative_start_time: pd.Timestamp | datetime | None = None
    import_file_properties: bool = False

    def __getitem__(self, name: str) -> TdmsDataColumn:
        """Look up a data column by channel name."""
        for d in self.data:
            if d.name == name:
                return d
        raise KeyError(f"No data column named '{name}'")

    def _get_time_format(self) -> TimeFormat | None:
        return self.time_format

    def _set_time_format(self, time_format: TimeFormat) -> None:
        self.time_format = time_format

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.relative_start_time = relative_start_time

    def _validate_relative_start_time(self) -> None:
        # TDMS uses the start time only for non-standard time channels, so it is never required.
        pass

    def _to_proto(self) -> TDMSConfigProto:
        proto = TDMSConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            import_file_properties=self.import_file_properties,
        )
        if self.start_time_override is not None:
            proto.start_time_override.CopyFrom(to_timestamp_pb(self.start_time_override))
        proto.fallback_method = self.fallback_method.value
        if self.time_format is not None:
            if self.time_format == TimeFormat.CUSTOM:
                raise ValueError("TimeFormat.CUSTOM is only supported for CSV and Parquet imports.")
            proto.time_format = self.time_format.value
        if self.relative_start_time is not None:
            proto.relative_start_time.CopyFrom(to_timestamp_pb(self.relative_start_time))
        for d in self.data:
            entry = TdmsDataConfigProto(
                group_name=d.group_name,
                channel_name=d.channel_name,
                channel_config=d._channel_config_proto(),
            )
            if d.time_channel_name is not None:
                entry.time_channel_name = d.time_channel_name
            if d.scaled is not None:
                entry.scaled = d.scaled
            if d.complex_component is not None:
                entry.complex_component = d.complex_component.value
            proto.data.append(entry)
        return proto

    @classmethod
    def _from_proto(cls, proto: TDMSConfigProto) -> TdmsImportConfig:
        """Create from a proto TDMSConfig (e.g. from DetectConfig response)."""
        start_time_override = None
        if proto.HasField("start_time_override"):
            from datetime import timezone

            start_time_override = proto.start_time_override.ToDatetime(tzinfo=timezone.utc)

        relative_start_time = None
        if proto.HasField("relative_start_time"):
            relative_start_time = to_timestamp_nanos(proto.relative_start_time)

        data = []
        for d in proto.data:
            ch = d.channel_config
            complex_component = None
            if d.complex_component and d.complex_component != TDMS_COMPLEX_COMPONENT_UNSPECIFIED:
                complex_component = TdmsComplexComponent(d.complex_component)
            data.append(
                TdmsDataColumn(
                    group_name=d.group_name,
                    channel_name=d.channel_name,
                    name=ch.name,
                    data_type=ChannelDataType(ch.data_type),
                    units=ch.units,
                    description=ch.description,
                    time_channel_name=d.time_channel_name
                    if d.HasField("time_channel_name")
                    else None,
                    scaled=d.scaled if d.HasField("scaled") else None,
                    complex_component=complex_component,
                    enum_types=_enum_types_from_proto(ch),
                    bit_field_elements=_bit_field_elements_from_proto(ch),
                )
            )

        fallback_method = TdmsFallbackMethod.FAIL_ON_ERROR
        if proto.fallback_method and proto.fallback_method != TDMS_FALLBACK_METHOD_UNSPECIFIED:
            fallback_method = TdmsFallbackMethod(proto.fallback_method)

        time_format = None
        if proto.HasField("time_format"):
            time_format = TimeFormat(proto.time_format)

        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            run_id=proto.run_id or None,
            start_time_override=start_time_override,
            data=data,
            fallback_method=fallback_method,
            time_format=time_format,
            relative_start_time=relative_start_time,
            import_file_properties=proto.import_file_properties,
        )


class Hdf5DataColumn(DataColumnBase):
    """A dataset mapping for HDF5 imports.

    Each entry maps a time/value dataset pair to a channel.

    Attributes:
        time_dataset: HDF5 path to the time dataset.
        time_index: Column index within the time dataset. Defaults to 0.
        value_dataset: HDF5 path to the value dataset.
        value_index: Column index within the value dataset. Defaults to 0.
        time_field: For compound dataset types, the field name to use for time.
        value_field: For compound dataset types, the field name to use for value.
    """

    time_dataset: str
    time_index: int = 0
    value_dataset: str
    value_index: int = 0
    time_field: str | None = None
    value_field: str | None = None


class Hdf5ImportConfig(ImportConfigBase):
    """Configuration for importing an HDF5 file.

    Attributes:
        data: List of dataset mappings, each pairing a time and value dataset to a channel.
        time_format: The time format used across all time datasets. Always
            left unset by ``detect_config``: HDF5 timestamps aren't self-describing,
            so the caller must set this before importing. Importing without it
            raises ``ValueError``.
        relative_start_time: Required when using a relative time format.
            Pass a ``pd.Timestamp`` for nanosecond precision.
    """

    data: list[Hdf5DataColumn]
    time_format: TimeFormat | None = None
    relative_start_time: pd.Timestamp | datetime | None = None

    def __getitem__(self, name: str) -> Hdf5DataColumn:
        """Look up a data column by channel name.

        Example::

            config["temperature"].data_type = ChannelDataType.FLOAT
        """
        for dc in self.data:
            if dc.name == name:
                return dc
        raise KeyError(f"No data column named '{name}'")

    @model_validator(mode="after")
    def _check_relative_start_time(self) -> Hdf5ImportConfig:
        if (
            self.time_format is not None
            and self.time_format.is_relative
            and self.relative_start_time is None
        ):
            raise ValueError(
                f"'relative_start_time' is required when using a relative time format ({self.time_format.name})."
            )
        return self

    def _get_time_format(self) -> TimeFormat | None:
        return self.time_format

    def _set_time_format(self, time_format: TimeFormat) -> None:
        self.time_format = time_format

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.relative_start_time = relative_start_time

    def _to_proto(self) -> Hdf5ConfigProto:
        if self.time_format is None:
            raise ValueError(
                "time_format is required to import HDF5 files. Set "
                "config.time_format explicitly (e.g. TimeFormat.ABSOLUTE_UNIX_NANOSECONDS "
                "or TimeFormat.ABSOLUTE_DATETIME) before importing."
            )
        if self.time_format == TimeFormat.CUSTOM:
            raise ValueError("TimeFormat.CUSTOM is only supported for CSV and Parquet imports.")
        proto = Hdf5ConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            time_format=self.time_format.value,
            data=[
                Hdf5DataConfigProto(
                    time_dataset=d.time_dataset,
                    time_index=d.time_index,
                    value_dataset=d.value_dataset,
                    value_index=d.value_index,
                    channel_config=d._channel_config_proto(),
                    time_field=d.time_field,
                    value_field=d.value_field,
                )
                for d in self.data
            ],
        )
        if self.relative_start_time is not None:
            proto.relative_start_time.CopyFrom(to_timestamp_pb(self.relative_start_time))
        return proto


class UlogParseErrorPolicy(SiftEnum):
    """Controls how ULog import handles recoverable parse errors.

    Recoverable errors include a truncated final record or bytes skipped while
    resynchronizing the log. The policy applies when the file is imported, not
    during ``detect_config``.
    """

    FAIL_ON_ERROR = ULOG_PARSE_ERROR_POLICY_FAIL_ON_ERROR
    """Fail the import on the first recoverable parse error."""

    IGNORE_ERROR = ULOG_PARSE_ERROR_POLICY_IGNORE_ERROR

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return UlogParseErrorPolicyProto.DESCRIPTOR

    """Skip bad records and import the rest of the file."""


class UlogDataColumn(DataColumnBase):
    """A single ULog channel selection.

    Channels are selected by message name, instance, and field, as returned
    by ``detect_config``. Log-message channels (``"log_messages"``,
    ``"log_messages_<tag>"``) set ``message_name`` to the channel name, with
    ``instance`` 0 and an empty ``field_name``.

    Attributes:
        message_name: The ULog message name (e.g. ``"sensor_accel"``).
        instance: The message instance for multi-instance topics. Defaults to 0.
        field_name: The flattened ULog field name (e.g. ``"x"``, ``"esc[0].v"``).
            Empty for log-message channels.
        name: Sift channel name to create. Defaults to ``default_channel_name``,
            e.g. ``"sensor_accel_0.x"``.
    """

    _supports_bit_fields: ClassVar[bool] = False

    message_name: str
    instance: int = 0
    field_name: str = ""
    name: str = ""

    @property
    def default_channel_name(self) -> str:
        """The default Sift channel name for this selection,
        ``<message_name>_<instance>.<field_name>`` (e.g. ``"sensor_accel_0.x"``),
        or just ``message_name`` for log-message channels.
        """
        if not self.field_name:
            return self.message_name
        return f"{self.message_name}_{self.instance}.{self.field_name}"

    @model_validator(mode="after")
    def _apply_default_name(self) -> UlogDataColumn:
        if not self.name:
            self.name = self.default_channel_name
        return self


class UlogImportConfig(ImportConfigBase):
    """Configuration for importing a PX4 ULog (``.ulg``) file.

    ULog files describe their own channels. Leave ``data`` empty to import every
    detected channel, or call ``detect_config`` and edit the returned ``data``
    list to skip, rename, retype, or annotate channels before importing.

    Attributes:
        data: Channel selections. If empty, imports all detected channels with
            default names and data types. If non-empty, imports only these
            channels.
        relative_start_time: Absolute UTC time of log start. ULog timestamps
            are relative to boot time. When set, this anchors the timeline and
            takes precedence over the log's GPS fix; otherwise the GPS fix
            anchors the timeline. The import fails if neither is available.
            Pass a ``pd.Timestamp`` for nanosecond precision.
        info_keys: Info (``I``/``M``) message keys to import as run metadata,
            stored as ``info.<key>``. Requires ``run_name`` or ``run_id``.
        param_keys: Parameter (``P``) names to import as run metadata, stored
            as ``param.<name>``. Requires ``run_name`` or ``run_id``.
        parse_error_policy: How to handle recoverable parse errors. Defaults to
            failing the import.
    """

    data: list[UlogDataColumn] = []
    relative_start_time: pd.Timestamp | datetime | None = None
    info_keys: list[str] = []
    param_keys: list[str] = []
    parse_error_policy: UlogParseErrorPolicy = UlogParseErrorPolicy.FAIL_ON_ERROR

    def __getitem__(self, name: str) -> UlogDataColumn:
        """Look up a configured ULog channel by Sift channel name.

        Example::

            config["sensor_accel_0.x"].data_type = ChannelDataType.DOUBLE
        """
        for dc in self.data:
            if dc.name == name:
                return dc
        raise KeyError(f"No data column named '{name}'")

    def _get_time_format(self) -> TimeFormat | None:
        return None

    def _set_time_format(self, time_format: TimeFormat) -> None:
        pass

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.relative_start_time = relative_start_time

    def _apply_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        # Always used, as the log start time, regardless of time format.
        self._set_relative_start_time(relative_start_time)

    def _to_proto(self) -> UlogConfigProto:
        proto = UlogConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            info_keys=self.info_keys,
            param_keys=self.param_keys,
            parse_error_policy=self.parse_error_policy.value,
        )
        if self.relative_start_time is not None:
            proto.relative_start_time.CopyFrom(to_timestamp_pb(self.relative_start_time))
        for dc in self.data:
            proto.data.append(
                UlogDataConfigProto(
                    message_name=dc.message_name,
                    instance=dc.instance,
                    field_name=dc.field_name,
                    channel_config=dc._channel_config_proto(),
                )
            )
        return proto

    @classmethod
    def _from_proto(cls, proto: UlogConfigProto) -> UlogImportConfig:
        """Create from a proto UlogConfig (e.g. from a GetDataImport response)."""
        relative_start_time = None
        if proto.HasField("relative_start_time"):
            relative_start_time = to_timestamp_nanos(proto.relative_start_time)

        # The server treats an unspecified policy (0) as FAIL_ON_ERROR.
        parse_error_policy = (
            UlogParseErrorPolicy(proto.parse_error_policy)
            if proto.parse_error_policy
            else UlogParseErrorPolicy.FAIL_ON_ERROR
        )

        data = [
            UlogDataColumn(
                message_name=d.message_name,
                instance=d.instance,
                field_name=d.field_name,
                name=d.channel_config.name,
                data_type=ChannelDataType(d.channel_config.data_type),
                units=d.channel_config.units,
                description=d.channel_config.description,
                enum_types=_enum_types_from_proto(d.channel_config),
            )
            for d in proto.data
        ]
        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            run_id=proto.run_id or None,
            data=data,
            relative_start_time=relative_start_time,
            info_keys=list(proto.info_keys),
            param_keys=list(proto.param_keys),
            parse_error_policy=parse_error_policy,
        )


class McapParseErrorPolicy(SiftEnum):
    """Controls how MCAP import handles recoverable parse errors.

    Recoverable errors include truncated or undecodable records and
    unsupported topics. The policy applies when the file is imported, not
    during ``detect_config``.
    """

    FAIL_ON_ERROR = MCAP_PARSE_ERROR_POLICY_FAIL_ON_ERROR
    """Fail the import on any recoverable parse error."""

    IGNORE_ERROR = MCAP_PARSE_ERROR_POLICY_IGNORE_ERROR

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return McapParseErrorPolicyProto.DESCRIPTOR

    """Import what decoded. Skipped topics and records surface as warnings."""


# Suffix given to the JSON channel of a variable-cardinality field.
MCAP_JSON_CHANNEL_SUFFIX = ".json"


class McapComplexTypesImportMode(SiftEnum):
    """Controls how variable-cardinality MCAP fields (dynamic and bounded
    arrays) are imported.

    Under ``BOTH``, each such field imports as two channels: Arrow IPC bytes
    under the field's base name and a JSON string under ``<base name>.json``.
    """

    IGNORE = MCAP_COMPLEX_TYPES_IMPORT_MODE_IGNORE
    BOTH = MCAP_COMPLEX_TYPES_IMPORT_MODE_BOTH
    STRING = MCAP_COMPLEX_TYPES_IMPORT_MODE_STRING
    BYTES = MCAP_COMPLEX_TYPES_IMPORT_MODE_BYTES

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return McapComplexTypesImportModeProto.DESCRIPTOR


class McapDataColumn(DataColumnBase):
    """A single MCAP channel selection.

    Channels are selected by topic and flattened field path, as returned by
    ``detect_config``. A variable-cardinality field is selected whole by its
    base path and imports per its ``data_type``: ``BYTES`` (Arrow IPC) or
    ``STRING`` (JSON), which ``complex_types_import_mode`` must allow.

    Attributes:
        topic: The topic the channel comes from (e.g. ``"/imu/data"``).
        field_path: The dot-delimited field path within the decoded message
            (e.g. ``"orientation.x"``, ``"orientation_covariance[0]"``).
        name: Sift channel name to create. Defaults to ``default_channel_name``,
            e.g. ``"/imu/data.orientation.x"``.
    """

    _supports_bit_fields: ClassVar[bool] = False

    topic: str
    field_path: str
    name: str = ""

    @property
    def default_channel_name(self) -> str:
        """The default Sift channel name for this selection,
        ``<topic>.<field_path>`` (e.g. ``"/imu/data.orientation.x"``).
        """
        return f"{self.topic}.{self.field_path}"

    @model_validator(mode="after")
    def _apply_default_name(self) -> McapDataColumn:
        if not self.name:
            self.name = self.default_channel_name
        return self


class McapImportConfig(ImportConfigBase):
    """Configuration for importing an MCAP (``.mcap``) file.

    MCAP files describe their own channels. Leave ``data`` empty to import
    every detected channel, or call ``detect_config`` and edit the returned
    ``data`` list to skip, rename, retype, or annotate channels before
    importing.

    Attributes:
        data: Channel selections. If empty, imports all detected channels with
            default names and data types. If non-empty, imports only these
            channels.
        relative_start_time: Log-start UTC, only for logs on a non-Unix epoch.
            When set, ``log_time`` is reinterpreted as elapsed nanoseconds from
            this start. Pass a ``pd.Timestamp`` for nanosecond precision.
        metadata_records: Metadata records to import as run metadata. Every key
            of each named record is stored as ``<record_name>.<key>``. Empty
            imports none.
        parse_error_policy: How to handle recoverable parse errors. Defaults to
            failing the import.
        complex_types_import_mode: How to import variable-cardinality fields.
            Defaults to importing them as both Arrow IPC bytes and JSON strings.
            ``data`` lists one entry per field; the mode decides which channels
            that entry becomes, so it can be changed on a detected config.
    """

    data: list[McapDataColumn] = []
    relative_start_time: pd.Timestamp | datetime | None = None
    metadata_records: list[str] = []
    parse_error_policy: McapParseErrorPolicy = McapParseErrorPolicy.FAIL_ON_ERROR
    complex_types_import_mode: McapComplexTypesImportMode = McapComplexTypesImportMode.BOTH

    def __getitem__(self, name: str) -> McapDataColumn:
        """Look up a configured MCAP channel by Sift channel name.

        Example::

            config["/imu/data.orientation.x"].data_type = ChannelDataType.FLOAT
        """
        for dc in self.data:
            if dc.name == name:
                return dc
        raise KeyError(f"No data column named '{name}'")

    def _get_time_format(self) -> TimeFormat | None:
        return None

    def _set_time_format(self, time_format: TimeFormat) -> None:
        pass

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return self.relative_start_time

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        self.relative_start_time = relative_start_time

    def _apply_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        # Always used, as the start non-Unix-epoch log_time values are measured from.
        self._set_relative_start_time(relative_start_time)

    def _to_proto(self) -> McapConfigProto:
        proto = McapConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            run_id=self.run_id or "",
            metadata_records=self.metadata_records,
            parse_error_policy=self.parse_error_policy.value,
            complex_types_import_mode=self.complex_types_import_mode.value,
        )
        if self.relative_start_time is not None:
            proto.relative_start_time.CopyFrom(to_timestamp_pb(self.relative_start_time))

        mode = self.complex_types_import_mode
        # Channel names are unique per asset and compare case-insensitively.
        taken_names: dict[str, str] = {}

        def add(dc: McapDataColumn, name: str, data_type: ChannelDataType) -> None:
            source = taken_names.get(name.lower())
            if source is not None:
                raise ValueError(
                    f"channels '{source}' and '{dc.name}' would both be imported as "
                    f"'{name}'. Rename or remove one before importing."
                )
            taken_names[name.lower()] = dc.name
            channel_config = dc._channel_config_proto()
            channel_config.name = name
            channel_config.data_type = data_type.value
            proto.data.append(
                McapDataConfigProto(
                    topic=dc.topic,
                    ros2=McapRos2SelectorProto(field_path=dc.field_path),
                    channel_config=channel_config,
                )
            )

        for dc in self.data:
            # Only variable-cardinality fields can be BYTES, and the mode
            # decides which channels they become.
            if dc.data_type != ChannelDataType.BYTES:
                add(dc, dc.name, dc.data_type)
                continue
            if mode is McapComplexTypesImportMode.IGNORE:
                continue
            if mode in (McapComplexTypesImportMode.BYTES, McapComplexTypesImportMode.BOTH):
                add(dc, dc.name, ChannelDataType.BYTES)
            if mode in (McapComplexTypesImportMode.STRING, McapComplexTypesImportMode.BOTH):
                add(dc, dc.name + MCAP_JSON_CHANNEL_SUFFIX, ChannelDataType.STRING)

        if self.data and not proto.data:
            # An empty list means "import everything", which is not what
            # selecting channels and then dropping them all should do.
            raise ValueError(
                "complex_types_import_mode is IGNORE and every configured channel is "
                "variable-cardinality, so nothing would be imported. Choose another mode "
                "or clear 'data' to import the whole file."
            )
        return proto

    @classmethod
    def _from_proto(cls, proto: McapConfigProto) -> McapImportConfig:
        """Create from a proto McapConfig (e.g. from a GetDataImport response)."""
        relative_start_time = None
        if proto.HasField("relative_start_time"):
            relative_start_time = to_timestamp_nanos(proto.relative_start_time)

        # The server treats an unspecified policy (0) as FAIL_ON_ERROR.
        parse_error_policy = (
            McapParseErrorPolicy(proto.parse_error_policy)
            if proto.parse_error_policy
            else McapParseErrorPolicy.FAIL_ON_ERROR
        )

        mode = proto.complex_types_import_mode
        data = [
            McapDataColumn(
                topic=d.topic,
                field_path=d.ros2.field_path,
                name=d.channel_config.name,
                data_type=ChannelDataType(d.channel_config.data_type),
                units=d.channel_config.units,
                description=d.channel_config.description,
                enum_types=_enum_types_from_proto(d.channel_config),
            )
            for d in proto.data
        ]
        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            run_id=proto.run_id or None,
            data=data,
            relative_start_time=relative_start_time,
            metadata_records=list(proto.metadata_records),
            parse_error_policy=parse_error_policy,
            complex_types_import_mode=McapComplexTypesImportMode(mode)
            if mode
            else McapComplexTypesImportMode.BOTH,
        )


class Ch10ParseErrorPolicy(SiftEnum):
    """Controls how Chapter 10 import handles analog channels it can't decode."""

    FAIL_ON_ERROR = CH10_PARSE_ERROR_POLICY_FAIL_ON_ERROR
    """Fail the import when a channel can't be decoded."""

    IGNORE_ERROR = CH10_PARSE_ERROR_POLICY_IGNORE_ERROR
    """Import what decoded. Skipped channels surface as warnings."""

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return Ch10ParseErrorPolicyProto.DESCRIPTOR


class Ch10ImportConfig(ImportConfigBase):
    """Configuration for importing an IRIG 106 Chapter 10 (``.ch10`` or ``.c10``) file.

    The server decodes the file and finds its channels during the import, so
    there is nothing to detect. A Chapter 10 import can't append to an
    existing run, so ``run_id`` is not supported.

    Attributes:
        scale_values: Convert raw values to engineering units with the file's
            TMATS data conversions. Defaults to False, which imports raw values.
        parse_error_policy: How to handle analog channels that can't be
            decoded. Defaults to failing the import.
    """

    scale_values: bool = False
    parse_error_policy: Ch10ParseErrorPolicy = Ch10ParseErrorPolicy.FAIL_ON_ERROR

    def _get_time_format(self) -> TimeFormat | None:
        return None

    def _set_time_format(self, time_format: TimeFormat) -> None:
        pass

    def _get_relative_start_time(self) -> pd.Timestamp | datetime | None:
        return None

    def _set_relative_start_time(self, relative_start_time: pd.Timestamp | datetime) -> None:
        pass

    def _to_proto(self) -> Ch10ConfigProto:
        if self.run_id:
            raise ValueError(
                "Chapter 10 imports can't append to an existing run. "
                "Set 'run_name' to create a new run instead."
            )
        return Ch10ConfigProto(
            asset_name=self.asset_name,
            run_name=self.run_name or "",
            scale_values=self.scale_values,
            parse_error_policy=self.parse_error_policy.value,
        )

    @classmethod
    def _from_proto(cls, proto: Ch10ConfigProto) -> Ch10ImportConfig:
        """Create from a proto Ch10Config (e.g. from a GetDataImport response)."""
        # The server treats an unspecified policy (0) as FAIL_ON_ERROR.
        parse_error_policy = (
            Ch10ParseErrorPolicy(proto.parse_error_policy)
            if proto.parse_error_policy
            else Ch10ParseErrorPolicy.FAIL_ON_ERROR
        )
        return cls(
            proto=proto,
            asset_name=proto.asset_name,
            run_name=proto.run_name or None,
            scale_values=proto.scale_values,
            parse_error_policy=parse_error_policy,
        )


ImportConfig = Union[
    CsvImportConfig,
    ParquetFlatDatasetImportConfig,
    ParquetSingleChannelPerRowImportConfig,
    TdmsImportConfig,
    Hdf5ImportConfig,
    UlogImportConfig,
    McapImportConfig,
    Ch10ImportConfig,
]


class DataImportStatus(SiftEnum):
    """Status of a data import."""

    UNSPECIFIED = DataImportStatusProto.DATA_IMPORT_STATUS_UNSPECIFIED  # 0
    PENDING = DataImportStatusProto.DATA_IMPORT_STATUS_PENDING  # 1
    IN_PROGRESS = DataImportStatusProto.DATA_IMPORT_STATUS_IN_PROGRESS  # 2
    SUCCEEDED = DataImportStatusProto.DATA_IMPORT_STATUS_SUCCEEDED  # 3
    FAILED = DataImportStatusProto.DATA_IMPORT_STATUS_FAILED  # 4

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return DataImportStatusProto.DESCRIPTOR


class DataImport(BaseType[DataImportProto, "DataImport"]):
    """Model of a Sift data import.

    The format-specific import config is not modeled here; read it off
    ``data_import.proto`` (e.g. ``data_import.proto.csv_config``).

    ``data_start_time`` and ``data_stop_time`` are nanosecond timestamps,
    the same resolution as channel data from ``get_data``.
    """

    # pandas.Timestamp has no pydantic schema, so it is validated with isinstance.
    model_config = ConfigDict(arbitrary_types_allowed=True)

    source_url: str | None
    status: DataImportStatus
    error_message: str | None
    # What the import skipped. A succeeding import can still have warnings.
    warning_messages: list[str]
    created_date: datetime
    modified_date: datetime
    # Set once the run, report, and asset exist.
    run_id: str | None
    report_id: str | None
    asset_id: str | None
    # Time range of the imported data, not of the import itself.
    data_start_time: pd.Timestamp | datetime | None
    data_stop_time: pd.Timestamp | datetime | None

    @classmethod
    def _from_proto(
        cls, proto: DataImportProto, sift_client: SiftClient | None = None
    ) -> DataImport:
        """Create from proto."""
        return cls(
            proto=proto,
            id_=proto.data_import_id,
            source_url=proto.source_url or None,
            status=DataImportStatus(proto.status),
            error_message=proto.error_message or None,
            warning_messages=list(proto.warning_messages),
            created_date=proto.created_date.ToDatetime(tzinfo=timezone.utc),
            modified_date=proto.modified_date.ToDatetime(tzinfo=timezone.utc),
            run_id=proto.run_id or None,
            report_id=proto.report_id or None,
            asset_id=proto.asset_id or None,
            data_start_time=(
                to_timestamp_nanos(proto.data_start_time)
                if proto.HasField("data_start_time")
                else None
            ),
            data_stop_time=(
                to_timestamp_nanos(proto.data_stop_time)
                if proto.HasField("data_stop_time")
                else None
            ),
            _client=sift_client,
        )

    def refresh(self) -> DataImport:
        """Refresh this data import with the latest data from the API.

        Returns:
            The updated DataImport object.
        """
        updated = self.client.data_import.get(self._id_or_error)
        self._update(updated)
        return self
