# Importing Chapter 10

```
sift-cli import ch10 <PATH> --asset <NAME> [OPTIONS]
```

IRIG 106 Chapter 10 (`.ch10`) is a recording format for flight test data. The
CLI uploads the file as is and Sift decodes it during the import. Sift finds
the channels while it decodes, so `--preview` shows only the asset and run.

## Quick start

```sh
sift-cli import ch10 ./flight.ch10 --asset aircraft-1
```

Create a run and wait for processing:

```sh
sift-cli import ch10 ./flight.ch10 \
  --asset aircraft-1 \
  --run "flight 2026-12-09" \
  --wait
```

A Chapter 10 import can't add data to an existing run, so `--run-id` is not
supported.

## Scaled values

By default the import keeps raw values. Pass `--scale-values` to convert them
to engineering units with the file's TMATS data conversions:

```sh
sift-cli import ch10 ./flight.ch10 \
  --asset aircraft-1 \
  --scale-values
```

## Undecodable channels

By default the import fails when an analog channel cannot be decoded. Pass
`--parse-error-policy ignore-error` to import what decoded instead. Skipped
channels surface as warnings.

```sh
sift-cli import ch10 ./flight.ch10 \
  --asset aircraft-1 \
  --parse-error-policy ignore-error
```

## Options

| Flag                   | Description                                                       |
| ---------------------- | ----------------------------------------------------------------- |
| `--asset`, `-a`        | Asset the data belongs to (required).                             |
| `--run`, `-r`          | Name of the run to create for the import.                         |
| `--scale-values`       | Convert raw values to engineering units with TMATS conversions.   |
| `--parse-error-policy` | Handling for undecodable analog channels (default `fail-on-error`). |
| `--preview`, `-p`      | Print the asset and run without uploading.                        |
| `--wait`, `-w`         | Block until Sift finishes processing.                             |
| `--leave-run-open`     | Don't mark the run stopped when the import finishes.              |
