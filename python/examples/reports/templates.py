"""Create a report template, update its description and use it to evaluate a run."""

from sift_client import SiftClient
from sift_client.sift_types import (
    ReportRuleStatus,
    ReportTemplateCreate,
    ReportTemplateUpdate,
)

RUN_ID = "paste the run ID printed by stream.py"
RULE_ID = "paste the rule ID printed by evaluate.py"

client = SiftClient()

# A template lists saved rules in the order they should appear on each report.
template = client.reports.templates.create(
    ReportTemplateCreate(name="Temperature checks", rule_ids=[RULE_ID])
)
print(f"Template ID: {template.id_}")
template = client.reports.templates.update(
    template, ReportTemplateUpdate(description="Review temperature excursions above 80 °C.")
)

job = client.reports.create_from_template(
    report_template=template, run=RUN_ID, name="Temperature report"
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
