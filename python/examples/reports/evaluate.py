"""Evaluate a standard rule and an external rule together in a saved report."""

from __future__ import annotations

from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    ReportRuleStatus,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RuleUpdate,
)

RUN_ID = "your run ID"  # A single-asset run with temperature (°C) and velocity (m/s).

client = SiftClient()
run = client.runs.get(run_id=RUN_ID)
(asset_id,) = run.asset_ids

review = RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[])
standard: RuleCreate | RuleUpdate = RuleCreate(
    name=f"High temperature {asset_id[:8]}",
    client_key=f"example-high-temperature-{asset_id}",
    description="Review intervals above 80 °C.",
    asset_ids=[asset_id],
    expression="$1 > 80",
    channel_references=[ChannelReference(channel_reference="$1", channel_identifier="temperature")],
    action=review,
)
# Use the same rule for every run of this asset, even if it was archived.
existing = client.rules.find(client_keys=[standard.client_key], include_archived=True)
if existing:
    standard = RuleUpdate(**standard.model_dump(exclude_unset=True))
    standard.resource_id = existing.id_
(temperature_rule,) = client.rules.batch_update_or_create_rules([standard])
print(f"Rule ID: {temperature_rule.id_}")

# Save the external rule separately because it has no client key.
external = RuleCreate(
    name="High velocity",
    description="Review intervals above 5 m/s.",
    is_external=True,
    asset_ids=[asset_id],
    expression="$1 > 5",
    channel_references=[ChannelReference(channel_reference="$1", channel_identifier="velocity")],
    action=review,
)
(velocity_rule,) = client.rules.batch_update_or_create_rules([external])
print(f"External rule ID: {velocity_rule.id_}")

rules = [temperature_rule, velocity_rule]
job = client.reports.create_from_rules(name="Vehicle checks", run=run, rules=rules)
if job is None:
    raise RuntimeError("Sift did not create a report.")

report = client.reports.wait_until_complete(job=job, timeout_secs=120)
if not job.is_finished:
    raise RuntimeError(f"Report job ended with status {job.job_status.name}.")
print(f"Report ID: {report.id_}")

names = {rule.id_: rule.name for rule in rules}
for summary in report.summaries:
    if summary.status != ReportRuleStatus.FINISHED:
        raise RuntimeError(f"Rule {summary.rule_id} ended with status {summary.status.name}.")
    print(
        f"{names[summary.rule_id]}: {summary.num_open} open, "
        f"{summary.num_passed} passed, {summary.num_failed} failed"
    )
