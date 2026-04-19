use anyhow::{Context, Result};
use reqwest::Client as HttpClient;
use serde::Deserialize;
use serde_json::Value;

use crate::settings::{Protocol, lookup_preset};

use super::RuntimeProviderConfig;

pub(super) async fn list_model_descriptors(
    http: &HttpClient,
    config: &RuntimeProviderConfig,
) -> Result<Vec<ModelDescriptor>> {
    let Some(mut endpoint) = model_list_endpoint(config) else {
        return Ok(Vec::new());
    };
    let api_key = config.auth.api_key_str();
    if matches!(config.protocol, Protocol::Gemini) && !api_key.trim().is_empty() {
        endpoint.push_str("?key=");
        endpoint.push_str(api_key);
    }

    let mut request = http.get(endpoint);
    if !api_key.trim().is_empty() {
        request = match config.protocol {
            Protocol::Anthropic => request.header("x-api-key", api_key),
            Protocol::Gemini => request,
            Protocol::OpenAi => request.bearer_auth(api_key),
        };
    }
    if matches!(config.protocol, Protocol::Anthropic) {
        request = request.header("anthropic-version", "2023-06-01");
    }

    let response = request
        .send()
        .await
        .context("failed to request model list")?
        .error_for_status()
        .context("model list request failed")?;

    let payload: ModelListResponse = response
        .json()
        .await
        .context("failed to decode model list response")?;

    let entries = if payload.data.is_empty() {
        payload.models
    } else {
        payload.data
    };

    entries
        .into_iter()
        .map(ModelDescriptor::from_value)
        .collect()
}

pub(super) fn provider_base_url(config: &RuntimeProviderConfig) -> String {
    if let Some(raw) = config.base_url.as_deref() {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(preset_id) = config.vendor_preset_id.as_deref() {
        if let Some(preset) = lookup_preset(preset_id) {
            return preset.default_base_url.trim_end_matches('/').to_string();
        }
    }
    if let Some(fallback) = config.protocol.fallback_base_url() {
        return fallback.trim_end_matches('/').to_string();
    }
    // 极端情况：无 override / 未知 preset / 协议无 fallback——返回空串让下游 URL 拼接报错而非 panic
    String::new()
}

fn model_list_endpoint(config: &RuntimeProviderConfig) -> Option<String> {
    match config.protocol {
        Protocol::Anthropic => None,
        _ => Some(format!("{}/models", provider_base_url(config))),
    }
}

#[derive(Debug, Deserialize)]
struct ModelListResponse {
    #[serde(default)]
    data: Vec<Value>,
    #[serde(default)]
    models: Vec<Value>,
}

#[derive(Debug, Clone)]
pub(super) struct ModelDescriptor {
    pub id: String,
    pub context_window_tokens: Option<usize>,
}

impl ModelDescriptor {
    fn from_value(value: Value) -> Result<Self> {
        let object = value
            .as_object()
            .context("provider model entry was not an object")?;
        let id = object
            .get("id")
            .or_else(|| object.get("name"))
            .and_then(Value::as_str)
            .context("provider model entry missing string id")?
            .to_string();

        let context_window_tokens = [
            object.get("context_window"),
            object.get("max_input_tokens"),
            object.get("input_token_limit"),
        ]
        .into_iter()
        .flatten()
        .find_map(parse_context_window_value);

        Ok(Self {
            id,
            context_window_tokens,
        })
    }
}

fn parse_context_window_value(value: &Value) -> Option<usize> {
    match value {
        Value::Number(number) => number
            .as_u64()
            .and_then(|value| usize::try_from(value).ok()),
        Value::String(text) => text.trim().parse::<usize>().ok(),
        _ => None,
    }
}
