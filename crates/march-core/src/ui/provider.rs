use anyhow::Result;
use std::time::Duration;

use crate::agent::{AgentSession, DEFAULT_CONTEXT_WINDOW_TOKENS};
use crate::model_capabilities::get_model_capabilities;
use crate::provider::{OpenAiCompatibleClient, OpenAiCompatibleConfig};
use crate::settings::{
    AuthMethod, Protocol, ProviderModelRecord, ProviderRecord, SettingsStorage,
    default_capabilities_for, probe_model_for_preset, should_probe_vendor,
    suggested_models_for_preset,
};
use crate::storage::TaskRecord;

use super::util::normalize_ui_optional_string;
use super::{
    UiModelCapabilitiesView, UiProbeProviderModelCapabilitiesRequest,
    UiProbeProviderModelCapabilitiesView, UiProbeProviderModelsRequest, UiProviderModelsView,
    UiTaskModelItemView, UiTaskModelSelectorView, UiTestProviderConnectionRequest,
    UiTestProviderConnectionResult,
};

pub(super) fn provider_config_for_task(task: &TaskRecord) -> Result<OpenAiCompatibleConfig> {
    resolve_active_provider_config(Some(task))
}

pub(super) fn provider_config_for_session(
    task: &TaskRecord,
    session: &AgentSession,
) -> Result<OpenAiCompatibleConfig> {
    let Some(profile) = session.active_agent_profile() else {
        return provider_config_for_task(task);
    };
    let Some(provider_id) = profile.provider_id else {
        return provider_config_for_task(task);
    };

    let settings = SettingsStorage::open()?;
    let Ok(provider) = settings.load_provider(provider_id) else {
        return provider_config_for_task(task);
    };

    let model = profile
        .model_id
        .clone()
        .or_else(|| task.selected_model.clone())
        .or(settings.default_model()?)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("missing agent model in settings"))?;
    let (protocol, vendor_preset_id, auth, base_url) = runtime_fields_from_record(&provider)?;
    Ok(OpenAiCompatibleConfig {
        protocol,
        vendor_preset_id,
        auth,
        base_url,
        model: model.clone(),
        server_tools: resolve_server_tools(&settings, provider.id, &model)?,
        temperature: task.model_temperature,
        top_p: task.model_top_p,
        presence_penalty: task.model_presence_penalty,
        frequency_penalty: task.model_frequency_penalty,
        max_output_tokens: task.model_max_output_tokens,
    })
}

pub async fn fetch_provider_models_for_task(
    task: Option<&TaskRecord>,
) -> Result<UiProviderModelsView> {
    let config = resolve_active_provider_config(task)?;
    let (legacy_db, vendor_preset_id) = resolve_active_provider_legacy(task)?;
    let current_model = config.model.clone();
    let suggested_models = suggested_models_for_preset(vendor_preset_id.as_deref());
    let provider_cache_key = provider_cache_key(&legacy_db, config.base_url.as_deref());
    let client = OpenAiCompatibleClient::new(config);
    let mut available_models = client.list_models().await.unwrap_or_default();
    ensure_model_in_list(&mut available_models, &current_model);

    Ok(UiProviderModelsView {
        current_model,
        available_models,
        suggested_models,
        provider_cache_key,
    })
}

pub async fn fetch_task_model_selector(
    task: Option<&TaskRecord>,
) -> Result<UiTaskModelSelectorView> {
    let settings = SettingsStorage::open()?;
    let snapshot = settings.snapshot()?;
    let default_model_config = settings.default_model_config()?;
    let current_model_config_id = task
        .and_then(|value| value.selected_model_config_id)
        .or_else(|| default_model_config.as_ref().map(|model| model.id));
    let current_model = task
        .and_then(|value| value.selected_model.clone())
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            default_model_config
                .as_ref()
                .map(|model| model.model_id.clone())
        })
        .or_else(|| {
            resolve_active_provider_config(task)
                .ok()
                .map(|config| config.model)
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_default();

    let provider_map = snapshot
        .providers
        .into_iter()
        .map(|provider| (provider.id, provider))
        .collect::<std::collections::HashMap<_, _>>();
    let models = snapshot
        .model_configs
        .into_iter()
        .filter_map(|model| {
            let provider = provider_map.get(&model.provider_id)?;
            Some(UiTaskModelItemView {
                model_config_id: model.id,
                provider_id: provider.id,
                provider_name: provider.name.clone(),
                protocol: provider.protocol.as_db_value().to_string(),
                vendor_preset_id: provider.vendor_preset_id.clone(),
                display_name: model
                    .display_name
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| model.model_id.clone()),
                model_id: model.model_id,
            })
        })
        .collect();

    Ok(UiTaskModelSelectorView {
        current_model_config_id,
        current_model,
        current_temperature: task.and_then(|value| value.model_temperature),
        current_top_p: task.and_then(|value| value.model_top_p),
        current_presence_penalty: task.and_then(|value| value.model_presence_penalty),
        current_frequency_penalty: task.and_then(|value| value.model_frequency_penalty),
        current_max_output_tokens: task.and_then(|value| value.model_max_output_tokens),
        current_model_capabilities: resolve_current_model_capabilities(task)?,
        models,
    })
}

pub async fn fetch_provider_models_for_provider(provider_id: i64) -> Result<UiProviderModelsView> {
    let settings = SettingsStorage::open()?;
    let provider = settings.load_provider(provider_id)?;
    let persisted_models = settings.list_provider_models_for_provider(provider_id)?;
    let current_model = settings.default_model()?.unwrap_or_default();
    let suggested_models = suggested_models_for_preset(provider.vendor_preset_id.as_deref());
    let provider_cache_key =
        provider_cache_key(legacy_db_for_provider(&provider), provider.base_url_override.as_deref());
    let (protocol, vendor_preset_id, auth, base_url) = runtime_fields_from_record(&provider)?;
    let client = OpenAiCompatibleClient::new(OpenAiCompatibleConfig {
        protocol,
        vendor_preset_id,
        auth,
        base_url,
        model: current_model.clone(),
        server_tools: resolve_server_tools(&settings, provider_id, &current_model)?,
        temperature: None,
        top_p: None,
        presence_penalty: None,
        frequency_penalty: None,
        max_output_tokens: None,
    });
    let mut available_models = client.list_models().await.unwrap_or_default();
    available_models.extend(persisted_models.into_iter().map(|model| model.model_id));
    ensure_model_in_list(&mut available_models, &current_model);

    Ok(UiProviderModelsView {
        current_model,
        available_models,
        suggested_models,
        provider_cache_key,
    })
}

pub async fn fetch_probe_models(
    request: UiProbeProviderModelsRequest,
) -> Result<UiProviderModelsView> {
    let protocol = Protocol::from_db_value(&request.protocol)
        .ok_or_else(|| anyhow::anyhow!("unsupported protocol {}", request.protocol))?;
    let vendor_preset_id = request.vendor_preset_id.as_deref();
    let settings = SettingsStorage::open()?;
    let api_key = resolve_api_key(&settings, request.id, &request.api_key)?;
    let base_url = normalize_ui_optional_string(protocol, vendor_preset_id, request.base_url);
    let suggested_models = suggested_models_for_preset(vendor_preset_id);
    let current_model = request
        .probe_model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| suggested_models.first().cloned())
        .or(settings.default_model()?)
        .unwrap_or_else(|| probe_model_for_preset(vendor_preset_id).to_string());
    let provider_cache_key = provider_cache_key(
        vendor_preset_id.unwrap_or("openai_compat"),
        base_url.as_deref(),
    );
    let (protocol, vendor_preset_id, auth, base_url) =
        runtime_fields_from_legacy(protocol, vendor_preset_id, api_key, base_url);
    let client = OpenAiCompatibleClient::new(OpenAiCompatibleConfig {
        protocol,
        vendor_preset_id,
        auth,
        base_url,
        model: current_model.clone(),
        server_tools: Vec::new(),
        temperature: None,
        top_p: None,
        presence_penalty: None,
        frequency_penalty: None,
        max_output_tokens: None,
    });
    let mut available_models = client.list_models().await.unwrap_or_default();
    ensure_model_in_list(&mut available_models, &current_model);

    Ok(UiProviderModelsView {
        current_model,
        available_models,
        suggested_models,
        provider_cache_key,
    })
}

pub async fn fetch_probe_model_capabilities(
    request: UiProbeProviderModelCapabilitiesRequest,
) -> Result<UiProbeProviderModelCapabilitiesView> {
    let settings = SettingsStorage::open()?;
    let provider = settings.load_provider(request.provider_id)?;
    let model_id = request.model_id.trim().to_string();
    if model_id.is_empty() {
        anyhow::bail!("probe model_id cannot be empty");
    }

    let mut capabilities =
        resolve_model_capabilities(provider.vendor_preset_id.as_deref(), &model_id, None);
    let mut warnings = Vec::new();
    let source = if should_probe_vendor(provider.vendor_preset_id.as_deref()) {
        let (protocol, vendor_preset_id, auth, base_url) = runtime_fields_from_record(&provider)?;
        let client = OpenAiCompatibleClient::new(OpenAiCompatibleConfig {
            protocol,
            vendor_preset_id,
            auth,
            base_url,
            model: model_id.clone(),
            server_tools: Vec::new(),
            temperature: None,
            top_p: None,
            presence_penalty: None,
            frequency_penalty: None,
            max_output_tokens: None,
        });

        match client.resolve_model_context_window(&model_id).await {
            Ok(Some(context_window)) => capabilities.context_window = context_window,
            Ok(None) => {}
            Err(error) => {
                warnings.push(format!("未能读取上下文窗口，已回退到内置/保守值：{error}"))
            }
        }

        match client.probe_tool_use_support(&model_id).await {
            Ok(supports) => capabilities.supports_tool_use = supports,
            Err(error) => warnings.push(format!("工具调用探测失败，保留当前默认值：{error}")),
        }

        match client.probe_vision_support(&model_id).await {
            Ok(supports) => capabilities.supports_vision = supports,
            Err(error) => warnings.push(format!("图片能力探测失败，保留当前默认值：{error}")),
        }

        warnings.push("音频与 PDF 自动探测尚未接入当前请求层，本次先按保守值关闭。".to_string());
        "probed"
    } else {
        warnings.push(
            "官方 provider 目前直接使用 March 内置模型能力表，无需额外网络探测。".to_string(),
        );
        "builtin"
    };

    capabilities.server_tools = Vec::new();

    Ok(UiProbeProviderModelCapabilitiesView {
        context_window: capabilities.context_window,
        max_output_tokens: capabilities.max_output_tokens,
        supports_tool_use: capabilities.supports_tool_use,
        supports_vision: capabilities.supports_vision,
        supports_audio: capabilities.supports_audio,
        supports_pdf: capabilities.supports_pdf,
        warnings,
        source: source.to_string(),
    })
}

pub async fn test_provider_connection(
    request: UiTestProviderConnectionRequest,
) -> Result<UiTestProviderConnectionResult> {
    const PROVIDER_CONNECTION_TEST_TIMEOUT: Duration = Duration::from_secs(10);

    tokio::time::timeout(PROVIDER_CONNECTION_TEST_TIMEOUT, async move {
        let protocol = Protocol::from_db_value(&request.protocol)
            .ok_or_else(|| anyhow::anyhow!("unsupported protocol {}", request.protocol))?;
        let vendor_preset_id = request.vendor_preset_id.as_deref();
        let settings = SettingsStorage::open()?;
        let suggested_model = suggested_models_for_preset(vendor_preset_id)
            .into_iter()
            .next();
        let api_key = resolve_api_key(&settings, request.id, &request.api_key)?;
        let base_url = normalize_ui_optional_string(protocol, vendor_preset_id, request.base_url);
        let model = request
            .probe_model
            .as_deref()
            .map(str::trim)
            .filter(|model| !model.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| suggested_model.clone())
            .or(settings.default_model()?)
            .unwrap_or_else(|| probe_model_for_preset(vendor_preset_id).to_string());
        let (protocol, vendor_preset_id, auth, base_url) =
            runtime_fields_from_legacy(protocol, vendor_preset_id, api_key, base_url);
        let provider = OpenAiCompatibleClient::new(OpenAiCompatibleConfig {
            protocol,
            vendor_preset_id,
            auth,
            base_url,
            model: model.clone(),
            server_tools: Vec::new(),
            temperature: None,
            top_p: None,
            presence_penalty: None,
            frequency_penalty: None,
            max_output_tokens: None,
        });
        let message = provider.test_connection().await?;
        Ok(UiTestProviderConnectionResult {
            success: true,
            message,
            suggested_model: Some(model),
        })
    })
    .await
    .map_err(|_| {
        anyhow::anyhow!("测试连通性超时（10s），请检查端点、网络或 probe model 是否可用")
    })?
}

fn resolve_active_provider_config(task: Option<&TaskRecord>) -> Result<OpenAiCompatibleConfig> {
    let settings = SettingsStorage::open()?;
    if let Some(task) = task {
        if let Some(model_config_id) = task.selected_model_config_id {
            if let Ok(model_config) = settings.load_model_config(model_config_id) {
                let provider = settings.load_provider(model_config.provider_id)?;
                let model = task
                    .selected_model
                    .clone()
                    .or_else(|| Some(model_config.model_id.clone()))
                    .or(settings.default_model()?)
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| anyhow::anyhow!("missing task model in settings"))?;
                let (protocol, vendor_preset_id, auth, base_url) =
                    runtime_fields_from_record(&provider)?;
                return Ok(OpenAiCompatibleConfig {
                    protocol,
                    vendor_preset_id,
                    auth,
                    base_url,
                    model: model.clone(),
                    server_tools: model_config.server_tools,
                    temperature: task.model_temperature,
                    top_p: task.model_top_p,
                    presence_penalty: task.model_presence_penalty,
                    frequency_penalty: task.model_frequency_penalty,
                    max_output_tokens: task.model_max_output_tokens,
                });
            }
        }
    }

    if let Some(model_config) = settings.default_model_config()? {
        let provider = settings.load_provider(model_config.provider_id)?;
        let model = task
            .and_then(|value| value.selected_model.clone())
            .or_else(|| Some(model_config.model_id.clone()))
            .or(settings.default_model()?)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("missing default model in settings"))?;
        let (protocol, vendor_preset_id, auth, base_url) = runtime_fields_from_record(&provider)?;
        return Ok(OpenAiCompatibleConfig {
            protocol,
            vendor_preset_id,
            auth,
            base_url,
            model: model.clone(),
            server_tools: model_config.server_tools,
            temperature: task.and_then(|value| value.model_temperature),
            top_p: task.and_then(|value| value.model_top_p),
            presence_penalty: task.and_then(|value| value.model_presence_penalty),
            frequency_penalty: task.and_then(|value| value.model_frequency_penalty),
            max_output_tokens: task.and_then(|value| value.model_max_output_tokens),
        });
    }

    let mut config = OpenAiCompatibleConfig::from_env()?;
    if let Some(model) = task
        .and_then(|value| value.selected_model.clone())
        .filter(|value| !value.trim().is_empty())
    {
        config.model = model;
    }
    Ok(config)
}

fn ensure_model_in_list(models: &mut Vec<String>, current: &str) {
    if !current.is_empty() && !models.iter().any(|model| model == current) {
        models.insert(0, current.to_string());
    }
    models.sort();
    models.dedup();
}

fn resolve_api_key(
    settings: &SettingsStorage,
    provider_id: Option<i64>,
    provided: &str,
) -> Result<String> {
    let provided = provided.trim();
    if !provided.is_empty() {
        return Ok(provided.to_string());
    }

    Ok(match provider_id {
        Some(provider_id) => settings
            .load_provider(provider_id)?
            .auth
            .api_key_str()
            .to_string(),
        None => String::new(),
    })
}

fn resolve_server_tools(
    settings: &SettingsStorage,
    provider_id: i64,
    model: &str,
) -> Result<Vec<crate::settings::ServerToolConfig>> {
    Ok(settings
        .load_provider_model_by_model_id(provider_id, model)?
        .map(|record| record.server_tools)
        .unwrap_or_default())
}

fn provider_cache_key(legacy_db: &str, base_url: Option<&str>) -> String {
    match base_url {
        Some(base_url) if !base_url.trim().is_empty() => {
            format!("{}::{}", legacy_db, base_url.trim())
        }
        _ => legacy_db.to_string(),
    }
}

fn legacy_db_for_provider(provider: &ProviderRecord) -> &str {
    provider
        .vendor_preset_id
        .as_deref()
        .unwrap_or("openai_compat")
}

fn resolve_current_model_capabilities(
    task: Option<&TaskRecord>,
) -> Result<UiModelCapabilitiesView> {
    let config = resolve_active_provider_config(task)?;
    let (_, vendor_preset_id) = resolve_active_provider_legacy(task)?;
    let settings = SettingsStorage::open()?;
    let persisted = task
        .and_then(|value| value.selected_model_config_id)
        .map(|model_config_id| settings.load_model_config(model_config_id))
        .transpose()?
        .or(settings.default_model_config()?);

    Ok(resolve_model_capabilities(
        vendor_preset_id.as_deref(),
        &config.model,
        persisted.as_ref(),
    ))
}

/// 拿到 task 当前 provider 的 (legacy_db, vendor_preset_id)。
/// 没有任务 / 没有匹配 provider 时退化为 ("openai_compat", None)。
fn resolve_active_provider_legacy(
    task: Option<&TaskRecord>,
) -> Result<(String, Option<String>)> {
    let settings = SettingsStorage::open()?;
    if let Some(task) = task {
        if let Some(model_config_id) = task.selected_model_config_id {
            if let Ok(model_config) = settings.load_model_config(model_config_id) {
                let provider = settings.load_provider(model_config.provider_id)?;
                return Ok((
                    legacy_db_for_provider(&provider).to_string(),
                    provider.vendor_preset_id.clone(),
                ));
            }
        }
    }
    if let Some(model_config) = settings.default_model_config()? {
        let provider = settings.load_provider(model_config.provider_id)?;
        return Ok((
            legacy_db_for_provider(&provider).to_string(),
            provider.vendor_preset_id.clone(),
        ));
    }
    Ok(("openai_compat".to_string(), None))
}

fn resolve_model_capabilities(
    vendor_preset_id: Option<&str>,
    model_id: &str,
    persisted: Option<&ProviderModelRecord>,
) -> UiModelCapabilitiesView {
    if let Some(model) = persisted {
        return UiModelCapabilitiesView {
            context_window: model.context_window,
            max_output_tokens: model.max_output_tokens,
            supports_tool_use: model.supports_tool_use,
            supports_vision: model.supports_vision,
            supports_audio: model.supports_audio,
            supports_pdf: model.supports_pdf,
            server_tools: model
                .server_tools
                .iter()
                .map(|tool| super::UiServerToolView {
                    capability: tool.capability.as_db_value().to_string(),
                    format: tool.format.as_db_value().to_string(),
                })
                .collect(),
        };
    }

    let builtin = get_model_capabilities(model_id);
    let normalized = model_id.trim().to_ascii_lowercase();
    let context_window = builtin
        .as_ref()
        .map(|value| value.context_window)
        .or_else(|| guess_context_window_from_model_name(&normalized))
        .unwrap_or(DEFAULT_CONTEXT_WINDOW_TOKENS);
    let max_output_tokens = builtin
        .as_ref()
        .map(|value| value.max_output_tokens)
        .unwrap_or(4_096);

    let overrides = default_capabilities_for(vendor_preset_id);
    let supports_vision = overrides.supports_vision.unwrap_or_else(|| {
        normalized.contains("gpt-4o")
            || normalized.contains("claude-3")
            || normalized.contains("claude-sonnet-4")
            || normalized.contains("gemini")
            || normalized.contains("vision")
            || normalized.contains("vl")
    });
    let supports_tool_use = overrides.supports_tool_use.unwrap_or(true);

    UiModelCapabilitiesView {
        context_window,
        max_output_tokens,
        supports_tool_use,
        supports_vision,
        supports_audio: false,
        supports_pdf: false,
        server_tools: Vec::new(),
    }
}

fn guess_context_window_from_model_name(model_id: &str) -> Option<usize> {
    for suffix in ['k', 'm'] {
        if let Some(index) = model_id.find(suffix) {
            let digits = model_id[..index]
                .chars()
                .rev()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>();
            if digits.is_empty() {
                continue;
            }
            if let Ok(base) = digits.parse::<usize>() {
                return Some(match suffix {
                    'k' => base * 1_000,
                    'm' => base * 1_000_000,
                    _ => unreachable!(),
                });
            }
        }
    }

    None
}

/// 从 `ProviderRecord` 读出运行时所需的新四元组字段。
/// 遇到 `AuthMethod::OAuth` 立刻 bail——本 feature 只留形状占位，不接半成品 flow。
fn runtime_fields_from_record(
    provider: &ProviderRecord,
) -> Result<(Protocol, Option<String>, AuthMethod, Option<String>)> {
    if matches!(provider.auth, AuthMethod::OAuth { .. }) {
        anyhow::bail!("oauth auth not yet implemented");
    }
    Ok((
        provider.protocol,
        provider.vendor_preset_id.clone(),
        provider.auth.clone(),
        provider.base_url_override.clone(),
    ))
}

/// 用户还没保存 provider 就测连通性时，从 UI 请求的 (protocol, vendor_preset_id) + api_key / base_url
/// 派生新四元组。
fn runtime_fields_from_legacy(
    protocol: Protocol,
    vendor_preset_id: Option<&str>,
    api_key: String,
    base_url: Option<String>,
) -> (Protocol, Option<String>, AuthMethod, Option<String>) {
    let auth = if api_key.trim().is_empty() {
        if vendor_preset_id == Some("ollama") {
            AuthMethod::None
        } else {
            AuthMethod::ApiKey { key: String::new() }
        }
    } else {
        AuthMethod::ApiKey { key: api_key }
    };
    (
        protocol,
        vendor_preset_id.map(str::to_string),
        auth,
        base_url,
    )
}
