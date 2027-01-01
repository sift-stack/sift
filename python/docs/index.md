# Sift Python Client Library
Welcome to the official Python client library for Sift! This library provides a high-level Python API on top of Sift's protocol buffers, designed to ergonomically interface with the Sift gRPC API and simplify the process of streaming data.

Sift provides official client libraries for select languages, designed to simplify the process of streaming data over gRPC. These client libraries utilize ingestion-config-based streaming to facilitate data transmission.

Check out the [repository](https://github.com/sift-stack/sift) for a list of all available client libraries.

## Installation

!!! warning "Migrating from `sift_py`?"

    v0.30.0 removes `sift_py`. Follow the [migration guide](guides/migration.md)
    to switch to `sift_client`. Pin `sift-stack-py>=0.29.1,<0.30` while you migrate.

To install the Sift Python library:

```bash
pip install sift-stack-py
```

This library follows [semantic versioning](https://semver.org/) and is under active development.

## Sift Client API

Explore the [**Sift Client API**][sift_client] reference or
[call gRPC methods directly](guides/migration.md#call-a-grpc-method).

**Key features**

- **Ergonomic Design** - Pythonic interfaces instead of raw protocol buffers
- **Type Safety** - Full type hints and Pydantic model validation
- **Dual APIs** - Most operations support sync and async calls. Streaming is async only.
- **Auto Connection Management** - No manual gRPC connection handling
- **Rich Object Models** - Immutable types with convenient methods
- **Modern Patterns** - Context managers, iterators, and Python best practices

## Getting help

- **API Reference** - Browse the complete API documentation in the navigation
- **Examples** - Check out code examples throughout the documentation
- **GitHub** - Visit our [repository](https://github.com/sift-stack/sift) for issues and contributions

## What's next?

Ready to dive deeper? Explore the API documentation to learn about:

- **Sift Resources** - Creating, updating, and organizing your assets and other data
- **Data Streaming** - Efficient methods for ingesting data
- **Advanced Filtering** - Powerful query capabilities
- **Error Handling** - Best practices for robust applications
- **Performance Optimization** - Tips for high-throughput scenarios

Get started by exploring the API reference in the navigation menu!
