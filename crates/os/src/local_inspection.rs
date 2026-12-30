use reqwest::{Client, Error as RequestError, header::CONTENT_TYPE, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, time::Duration};
use thiserror::Error;
use tokio::time::sleep;
use url::Url;

mod browser;

const MAXIMUM_INSPECTION_EXCERPT_BYTES: usize = 8192;
const HTTP_INSPECTION_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum LocalInspectionError {
    #[error("inspection requires an explicit HTTP loopback URL with a port")]
    InvalidUrl,
    #[error("local port {0} is not authorized for inspection")]
    UnauthorizedPort(u16),
    #[error("local HTTP inspection failed: {0}")]
    Transport(#[from] RequestError),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalInspection {
    pub mode: String,
    pub http_status: u16,
    pub content_type: String,
    pub body_excerpt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_is_empty: Option<bool>,
    #[serde(default)]
    pub console_errors: Vec<String>,
    #[serde(default)]
    pub page_errors: Vec<String>,
    pub vite_error_overlay_detected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interaction_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_fallback_reason: Option<String>,
}

#[derive(Debug)]
pub struct LocalInspectionResult {
    pub inspection: LocalInspection,
    pub screenshot: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
#[must_use]
pub struct LocalInspectionOptions {
    wait_milliseconds: u64,
    capture_screenshot: bool,
    click_text: Option<String>,
}

impl Default for LocalInspectionOptions {
    fn default() -> Self {
        Self {
            wait_milliseconds: 1000,
            capture_screenshot: false,
            click_text: None,
        }
    }
}

impl LocalInspectionOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn wait_milliseconds(mut self, wait_milliseconds: u64) -> Self {
        self.wait_milliseconds = wait_milliseconds.min(5000);
        self
    }

    pub fn capture_screenshot(mut self, capture_screenshot: bool) -> Self {
        self.capture_screenshot = capture_screenshot;
        self
    }

    pub fn click_text(mut self, click_text: impl Into<String>) -> Self {
        self.click_text = Some(click_text.into());
        self
    }
}

pub fn local_inspection_port(local_url: &str) -> Result<u16, LocalInspectionError> {
    let (_, local_port) = parse_local_inspection_url(local_url)?;
    Ok(local_port)
}

fn parse_local_inspection_url(local_url: &str) -> Result<(Url, u16), LocalInspectionError> {
    let authority = local_url
        .strip_prefix("http://")
        .ok_or(LocalInspectionError::InvalidUrl)?
        .split(['/', '?', '#'])
        .next()
        .ok_or(LocalInspectionError::InvalidUrl)?;
    let (host, port_text) = authority.rsplit_once(':').ok_or(LocalInspectionError::InvalidUrl)?;

    if !matches!(host, "localhost" | "127.0.0.1" | "[::1]")
        || port_text.is_empty()
        || !port_text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(LocalInspectionError::InvalidUrl);
    }

    let port = port_text
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or(LocalInspectionError::InvalidUrl)?;
    let mut parsed_url = Url::parse(local_url).map_err(|_| LocalInspectionError::InvalidUrl)?;

    if parsed_url.port_or_known_default() != Some(port)
        || parsed_url.host_str() != Some(host)
        || !parsed_url.username().is_empty()
        || parsed_url.password().is_some()
        || local_url.contains('\\')
    {
        return Err(LocalInspectionError::InvalidUrl);
    }

    if host == "localhost" {
        parsed_url
            .set_host(Some("127.0.0.1"))
            .map_err(|_| LocalInspectionError::InvalidUrl)?;
    }

    Ok((parsed_url, port))
}

pub async fn inspect_local_url(
    local_url: &str,
    authorized_local_ports: &BTreeSet<u16>,
    inspection_options: LocalInspectionOptions,
) -> Result<LocalInspectionResult, LocalInspectionError> {
    let (parsed_url, port) = parse_local_inspection_url(local_url)?;

    if !authorized_local_ports.contains(&port) {
        return Err(LocalInspectionError::UnauthorizedPort(port));
    }

    let browser_fallback_reason = match browser::inspect_with_browser(&parsed_url, &inspection_options).await {
        Ok(browser_result) => return Ok(browser_result),
        Err(browser_fallback_reason) => browser_fallback_reason,
    };

    sleep(Duration::from_millis(inspection_options.wait_milliseconds)).await;
    let mut inspection = inspect_http(parsed_url).await?;
    inspection.browser_fallback_reason = Some(browser_fallback_reason);

    if inspection_options.click_text.is_some() {
        inspection.interaction_error = Some("Click verification requires a headless browser".into());
    }

    Ok(LocalInspectionResult {
        inspection,
        screenshot: None,
    })
}

async fn inspect_http(parsed_url: Url) -> Result<LocalInspection, LocalInspectionError> {
    let http_client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(HTTP_INSPECTION_TIMEOUT)
        .build()?;
    let mut response = http_client.get(parsed_url).send().await?;
    let http_status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|header| header.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let mut body_excerpt = Vec::new();

    while let Some(response_chunk) = response.chunk().await? {
        let remaining_bytes = MAXIMUM_INSPECTION_EXCERPT_BYTES.saturating_sub(body_excerpt.len());
        body_excerpt.extend_from_slice(&response_chunk[..response_chunk.len().min(remaining_bytes)]);

        if body_excerpt.len() >= MAXIMUM_INSPECTION_EXCERPT_BYTES {
            break;
        }
    }

    let body_excerpt = String::from_utf8_lossy(&body_excerpt).into_owned();
    let vite_error_overlay_detected =
        body_excerpt.contains("vite-error-overlay") || body_excerpt.contains("Internal server error");
    Ok(LocalInspection {
        mode: "http_fallback".into(),
        http_status,
        content_type,
        body_excerpt,
        title: None,
        visible_text: None,
        root_is_empty: None,
        console_errors: Vec::new(),
        page_errors: Vec::new(),
        vite_error_overlay_detected,
        before_text: None,
        after_text: None,
        interaction_error: None,
        browser_fallback_reason: None,
    })
}
