"""Evaluate a standard rule and an external rule together in a saved report."""

import argparse
from uuid import uuid4

from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    ReportRuleStatus,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RuleEvaluationDetails,
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", required=True, help="Run from ingestion/stream.py")
    args = parser.parse_args()

    load_dotenv()
    client = SiftClient()
    run = client.runs.get(run_id=args.run_id)
    if len(run.asset_ids) != 1:
        parser.error("Choose a single-asset run with temperature and velocity channels.")

    suffix = uuid4().hex[:8]
    review = RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[])
    standard = RuleCreate(
        name=f"High temperature {suffix}",
        description="Review intervals above 80 °C.",
        asset_ids=[run.asset_ids[0]],
        expression="$1 > 80",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
        action=review,
    )
    # External rules are managed outside Sift and have no client key.
    external = RuleCreate(
        name=f"High velocity {suffix}",
        description="Review intervals above 5 m/s.",
        is_external=True,
        asset_ids=[run.asset_ids[0]],
        expression="$1 > 5",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="velocity")
        ],
        action=review,
    )
    rules = client.rules.batch_update_or_create_rules([standard, external])
    for rule in rules:
        label = "External rule" if rule.is_external else "Rule"
        print(f"{label} ID: {rule.id_}")

    job = client.reports.create_from_rules(name=f"Vehicle checks {suffix}", run=run, rules=rules)
    if job is None or not isinstance(job.job_details, RuleEvaluationDetails):
        raise RuntimeError("Sift did not return a rule evaluation job.")
    print(f"Report ID: {job.job_details.report_id}")

    report = client.reports.wait_until_complete(job=job, timeout_secs=120)
    names = {rule.id_: rule.name for rule in rules}
    if {summary.rule_id for summary in report.summaries} != set(names):
        raise RuntimeError("Expected a report summary for each rule.")
    for summary in report.summaries:
        if summary.status != ReportRuleStatus.FINISHED:
            raise RuntimeError(f"Rule {summary.rule_id} ended with status {summary.status.name}.")
        print(
            f"{names[summary.rule_id]}: {summary.num_open} open, "
            f"{summary.num_passed} passed, {summary.num_failed} failed"
        )


if __name__ == "__main__":
    main()
