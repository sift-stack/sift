use rmcp::ErrorData;

#[cfg(test)]
mod test;

const KNOWN_PANEL_TYPES: &[&str] = &[
    "timeseries",
    "histogram",
    "table",
    "fft",
    "metrics",
    "scatter-plot",
    "geo-map",
];

const VALUE_ENCODE_SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b':');

#[derive(Clone)]
pub struct UrlService {
    app_uri: String,
}

#[derive(Debug, Default)]
pub struct ExploreUrlRequest {
    pub asset_ids: Option<Vec<String>>,
    pub run_ids: Option<Vec<String>>,
    pub channels: Option<Vec<String>>,
    pub panel_type: Option<String>,
    pub start_time_unix_nanos: Option<i64>,
    pub end_time_unix_nanos: Option<i64>,
    pub include_assets_and_runs: bool,
}

impl UrlService {
    pub fn new(app_uri: String) -> Self {
        Self { app_uri }
    }

    pub fn build_explore_url(&self, request: ExploreUrlRequest) -> Result<String, ErrorData> {
        let ExploreUrlRequest {
            asset_ids,
            run_ids,
            channels,
            panel_type,
            start_time_unix_nanos,
            end_time_unix_nanos,
            include_assets_and_runs,
        } = request;

        let has_assets = asset_ids.as_ref().is_some_and(|v| !v.is_empty());
        let has_runs = run_ids.as_ref().is_some_and(|v| !v.is_empty());

        let no_selection = !has_assets
            && !has_runs
            && channels.as_ref().is_none_or(|v| v.is_empty())
            && panel_type.is_none()
            && start_time_unix_nanos.is_none()
            && end_time_unix_nanos.is_none();
        if no_selection {
            return Err(ErrorData::invalid_params(
                "at least one of `assets`, `runs`, `channels`, `panel_type`, \
                 `start_time_unix_nanos`, or `end_time_unix_nanos` must be set",
                None,
            ));
        }

        if has_assets && has_runs && !include_assets_and_runs {
            return Err(ErrorData::invalid_params(
                "`asset_ids` and `run_ids` were both set. An Explore link that mixes \
                 asset-scoped and run-scoped sources is not the default: pass `run_ids` alone \
                 when the request names a run, or `asset_ids` alone otherwise. Set \
                 `include_assets_and_runs` to true only when the user explicitly asked to see \
                 runs and assets together in one view.",
                None,
            ));
        }

        if let (Some(start), Some(end)) = (start_time_unix_nanos, end_time_unix_nanos)
            && end < start
        {
            return Err(ErrorData::invalid_params(
                "`end_time_unix_nanos` must be greater than or equal to `start_time_unix_nanos`",
                None,
            ));
        }

        if let Some(ref p) = panel_type
            && !KNOWN_PANEL_TYPES.contains(&p.as_str())
        {
            return Err(ErrorData::invalid_params(
                format!(
                    "unknown `panel_type` `{p}`; expected one of: {}",
                    KNOWN_PANEL_TYPES.join(", ")
                ),
                None,
            ));
        }

        let host = self.app_host()?;

        let mut query = String::from("method=single");
        if let Some(v) = asset_ids.as_ref().filter(|v| !v.is_empty()) {
            query.push_str("&assets=");
            query.push_str(&Self::join_encoded(v));
        }
        if let Some(v) = run_ids.as_ref().filter(|v| !v.is_empty()) {
            query.push_str("&runs=");
            query.push_str(&Self::join_encoded(v));
        }
        if let Some(v) = channels.as_ref().filter(|v| !v.is_empty()) {
            query.push_str("&channels=");
            query.push_str(&Self::join_encoded(v));
        }
        if let Some(p) = panel_type {
            query.push_str("&panelType=");
            query.push_str(&Self::encode_value(&p));
        }
        if let Some(start) = start_time_unix_nanos {
            query.push_str("&startTime=");
            query.push_str(&Self::encode_value(
                &chrono::DateTime::from_timestamp_nanos(start)
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            ));
        }
        if let Some(end) = end_time_unix_nanos {
            query.push_str("&endTime=");
            query.push_str(&Self::encode_value(
                &chrono::DateTime::from_timestamp_nanos(end)
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            ));
        }

        Ok(format!("{host}/explore?{query}"))
    }

    pub fn build_share_url(&self, short_link: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!("{host}/share/{}", Self::encode_value(short_link)))
    }

    pub fn build_report_url(&self, report_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!("{host}/reports/{}", Self::encode_value(report_id)))
    }

    pub fn build_report_template_url(&self, report_template_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!(
            "{host}/report-templates/{}",
            Self::encode_value(report_template_id)
        ))
    }

    pub fn build_test_report_url(&self, test_report_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!(
            "{host}/test-results/{}",
            Self::encode_value(test_report_id)
        ))
    }

    pub fn build_rule_url(&self, rule_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!("{host}/rules/{}", Self::encode_value(rule_id)))
    }

    pub fn build_annotation_url(&self, annotation_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!(
            "{host}/annotation/{}",
            Self::encode_value(annotation_id)
        ))
    }

    pub fn build_asset_url(&self, asset_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!("{host}/asset/{}", Self::encode_value(asset_id)))
    }

    pub fn build_run_url(&self, run_id: &str) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        Ok(format!("{host}/run/{}", Self::encode_value(run_id)))
    }

    /// The artifact page follows the latest version unless `artifact_version_id`
    /// pins it to one.
    pub fn build_artifact_url(
        &self,
        artifact_id: &str,
        artifact_version_id: Option<&str>,
    ) -> Result<String, ErrorData> {
        let host = self.app_host()?;
        let url = format!("{host}/artifacts/{}", Self::encode_value(artifact_id));
        Ok(match artifact_version_id {
            Some(version_id) => {
                format!("{url}?artifactVersionId={}", Self::encode_value(version_id))
            }
            None => url,
        })
    }

    fn app_host(&self) -> Result<&str, ErrorData> {
        let host = self.app_uri.trim().trim_end_matches('/');
        (!host.is_empty()).then_some(host).ok_or_else(|| {
            ErrorData::invalid_params(
                "could not build a Sift web URL because `app_uri` is not configured in the \
                     selected sift-cli profile",
                None,
            )
        })
    }

    fn encode_value(s: &str) -> String {
        percent_encoding::utf8_percent_encode(s, VALUE_ENCODE_SET).to_string()
    }

    fn join_encoded(values: &[String]) -> String {
        values
            .iter()
            .map(|v| Self::encode_value(v))
            .collect::<Vec<_>>()
            .join(",")
    }
}
