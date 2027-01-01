"""Create a report template, update its description and use it to evaluate a run."""

from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    ReportRuleStatus,
    ReportTemplateCreate,
    ReportTemplateUpdate,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
)

RUN_ID = "your run ID"  # A single-asset run with a temperature channel in °C.

client = SiftClient()
run = client.runs.get(run_id=RUN_ID)
(asset_id,) = run.asset_ids

# Create the temperature rule once per asset and reuse it on later runs.
key = f"example-high-temperature-{asset_id}"
rule = client.rules.find(client_keys=[key], include_archived=True)
if rule is None:
    check = RuleCreate(
        name=f"High temperature {asset_id[:8]}",
        client_key=key,
        description="Review intervals above 80 °C.",
        asset_ids=[asset_id],
        expression="$1 > 80",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
    )
    rule = client.rules.create(check, override_expression_validation=False)

# A template lists saved rules in the order they should appear on each report.
template = client.reports.templates.create(
    ReportTemplateCreate(name="Temperature checks", rule_ids=[rule])
)
print(f"Template ID: {template.id_}")
template = client.reports.templates.update(
    template, ReportTemplateUpdate(description="Review temperature excursions above 80 °C.")
)

job = client.reports.create_from_template(
    report_template=template, run=run, name="Temperature report"
)
if job is None:
    raise RuntimeError("Sift did not create a report.")

report = client.reports.wait_until_complete(job=job, timeout_secs=120)
if not job.is_finished:
    raise RuntimeError(f"Report job ended with status {job.job_status.name}.")
print(f"Report ID: {report.id_}")

for summary in report.summaries:
    if summary.status != ReportRuleStatus.FINISHED:
        raise RuntimeError(f"Rule {summary.rule_id} ended with status {summary.status.name}.")
    print(f"Open annotations for {summary.rule_id}: {summary.num_open}")
