# Command Reference

A flat overview of every command. Append `--help` to any command for the full,
authoritative set of flags for your installed version.

## Global flags

These apply to any command that talks to Sift:

| Flag            | Description                                  |
| --------------- | -------------------------------------------- |
| `--profile`     | Use a named profile from the config file.    |
| `--disable-tls` | Disable TLS for non-cloud Sift environments. |

## `config`

Manage CLI configuration. See [Configuration](../getting-started/configuration.md).

| Command                 | Description                                       |
| ----------------------- | ------------------------------------------------- |
| `config create`         | Create the config file or a new profile, then prompt for its values. |
| `config show`           | Print the current config file.                    |
| `config where`          | Print the path to the config file.                |
| `config update`         | Edit an existing profile. Prompts when run without field flags. |

## `import`

Import time-series files. See [Importing Data](../data/importing.md).

| Command                        | Description                  |
| ------------------------------ | ---------------------------- |
| `import csv`                   | Import a CSV file.           |
| `import parquet flat-dataset`  | Import a flat Parquet file.  |
| `import tdms`                  | Import a TDMS file.          |
| `import hdf5`                  | Import an HDF5 file.         |
| `import ulog`                  | Import a PX4 ULog file.      |
| `import mcap`                  | Import an MCAP file.         |
| `import ch10`                  | Import a Chapter 10 file.    |
| `import backups`              | Replay `sift_stream` backups.|
| `import backups ls`           | List backup files.           |

## `export`

Export data from Sift. See [Exporting Data](../data/exporting.md).

| Command         | Description                |
| --------------- | -------------------------- |
| `export run`    | Export data for a run.     |
| `export asset`  | Export data for an asset.  |

## `ping`

Verify credentials and connectivity. See
[Verifying Your Setup](../getting-started/verifying.md).

## `install`

Install optional tooling.

| Command                          | Description                                  |
| -------------------------------- | -------------------------------------------- |
| `install completions print`      | Print shell completions to stdout.           |
| `install completions update`     | Update the completions file for your shell.  |
