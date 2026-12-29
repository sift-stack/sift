"""Project-level conftest for the pytest plugin demo.

A single ``pytest_plugins`` declaration is all that's needed — the plugin's
fixtures, hooks, and CLI options register through standard pytest machinery
from there.

The default ``sift_client`` fixture uses your environment variables or
``sift-cli`` profile.
"""

pytest_plugins = ["sift_client.pytest_plugin"]
