# Sift Python

## Running Integration Tests Locally

1. Create Environmental Variables
   a. Create or open a .env file in /python
   b. Add an API key for SIFT_API_KEY
2. Start Local Sift
3. Asset Data: NostromoLV426
   a. Ensure that your local Sift instance contains data for the asset NostromoLV426
   b. If it doesn't them export data for NostromoLV426 from development
4. Run tests
   a. From /python, run tests using `just {test, test-integration, test-all}`

## Checking the Python examples

`just test` runs the example scripts with a mocked client. The live test
creates its own vehicle data, so it needs no preloaded assets. From `python/`,
set `SIFT_GRPC_URI`, `SIFT_REST_URI` and `SIFT_API_KEY` for a test organization
in the environment or in `python/.env`, then run

```sh
uv run pytest --sift-disabled -m integration lib/sift_client/_tests/test_examples_live.py
```

`--sift-disabled` turns off pytest report uploads. The scripts still connect
to Sift. The test archives its assets, runs, calculated channel, reports,
template and standard rules. Sift does not allow archiving external rules.

For trusted pushes to `main`, the `live-examples` job uses the repository
variables `SIFT_EXAMPLES_GRPC_URI` and `SIFT_EXAMPLES_REST_URI` and the secret
`SIFT_EXAMPLES_API_KEY`. Use a dedicated test organization. Setting the gRPC
variable enables the job.
