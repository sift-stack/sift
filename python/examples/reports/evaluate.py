"""Evaluate a standard rule and an external rule together in a saved report."""

from __future__ import annotations

import argparse
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    ReportRuleStatus,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RuleEvaluationDetails,
    RuleUpdate,
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--run-id", required=True, help="Run with temperature and velocity channels"
    )
    args = parser.parse_args()

    client = SiftClient()
    run = client.runs.get(run_id=args.run_id)
    if len(run.asset_ids) != 1:
        parser.error("Choose a single-asset run with temperature and velocity channels.")

    asset_id = run.asset_ids[0]
    review = RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[])
    standard: RuleCreate | RuleUpdate = RuleCreate(
        name=f"High temperature {asset_id[:8]}",
        client_key=f"example-high-temperature-{asset_id}",
        description="Review intervals above 80 °C.",
        asset_ids=[asset_id],
        expression="$1 > 80",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
        action=review,
    )
    # Use the same rule for every run of this asset, including in templates.py.
    existing = client.rules.find(client_keys=[standard.client_key], include_archived=True)
    if existing:
        standard = RuleUpdate(**standard.model_dump(exclude_unset=True))
        standard.resource_id = existing.id_
    (temperature_rule,) = client.rules.batch_update_or_create_rules([standard])
    print(f"Rule ID: {temperature_rule.id_}")

    # Save the external rule separately because it has no client key.
    suffix = uuid4().hex[:8]
    external = RuleCreate(
        name=f"High velocity {suffix}",
        description="Review intervals above 5 m/s.",
        is_external=True,
        asset_ids=[asset_id],
        expression="$1 > 5",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="velocity")
        ],
        action=review,
    )
    (velocity_rule,) = client.rules.batch_update_or_create_rules([external])
    print(f"External rule ID: {velocity_rule.id_}")

    rules = [temperature_rule, velocity_rule]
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
