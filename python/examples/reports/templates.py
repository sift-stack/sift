"""Create a report template, update its description and use it to evaluate a run."""

from __future__ import annotations

import argparse
from uuid import uuid4

from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    ReportRuleStatus,
    ReportTemplateCreate,
    ReportTemplateUpdate,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RuleEvaluationDetails,
    RuleUpdate,
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", required=True, help="Run from ingestion/stream.py")
    args = parser.parse_args()

    load_dotenv()
    client = SiftClient()
    run = client.runs.get(run_id=args.run_id)
    if len(run.asset_ids) != 1:
        parser.error("Choose a run with one asset and a temperature channel.")

    asset_id = run.asset_ids[0]
    temperature_check: RuleCreate | RuleUpdate = RuleCreate(
        name=f"High temperature {asset_id[:8]}",
        client_key=f"example-high-temperature-{asset_id}",
        description="Review intervals above 80 °C.",
        asset_ids=[asset_id],
        expression="$1 > 80",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
    )
    # Use the same rule for every run of this asset, including in evaluate.py.
    existing = client.rules.find(client_keys=[temperature_check.client_key])
    if existing:
        temperature_check = RuleUpdate(**temperature_check.model_dump(exclude_unset=True))
        temperature_check.resource_id = existing.id_
    (rule,) = client.rules.batch_update_or_create_rules([temperature_check])
    print(f"Rule ID: {rule.id_}")

    # A template collects saved rules in the order they should appear on each report.
    suffix = uuid4().hex[:8]
    template = client.reports.templates.create(
        ReportTemplateCreate(name=f"Temperature checks {suffix}", rule_ids=[rule])
    )
    print(f"Template ID: {template.id_}")
    template = client.reports.templates.update(
        template, ReportTemplateUpdate(description="Review temperature excursions above 80 °C.")
    )

    job = client.reports.create_from_template(
        report_template=template, run=run, name=f"Temperature report {suffix}"
    )
    if job is None or not isinstance(job.job_details, RuleEvaluationDetails):
        raise RuntimeError("Sift did not return a rule evaluation job.")
    print(f"Report ID: {job.job_details.report_id}")
    report = client.reports.wait_until_complete(job=job, timeout_secs=120)
    if not report.summaries:
        raise RuntimeError("The template produced no rule summaries.")
    summary = report.summaries[0]
    if summary.status != ReportRuleStatus.FINISHED:
        raise RuntimeError(f"Rule {summary.rule_id} ended with status {summary.status.name}.")
    print(f"Open annotations for {rule.name}: {summary.num_open}")


if __name__ == "__main__":
    main()
