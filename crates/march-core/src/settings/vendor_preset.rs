//! VendorPreset：March 预置的供应商目录。
//!
//! **数据表，不是枚举**——新增/调整厂牌只需往 `VENDOR_PRESETS` 加一行，
//! 不动代码路由。ID 用稳定字符串 slug，长期绑定在 `ProviderRecord.vendor_preset_id` 上。
//!
//! 当 `ProviderRecord.vendor_preset_id` 指向的 slug 在当前版本的 const 表里查不到时
//! （用户从更新版本 March 回退到旧版），代码降级为"仅用 protocol + base_url_override"，
//! 不报错——见 `lookup_preset` 文档。

use super::auth::AuthMethodKind;
use super::protocol::Protocol;

/// Preset 里只声明 auth 的"种类"；实际凭据存在 `ProviderRecord.auth`。
#[derive(Debug, Clone, Copy)]
pub struct VendorPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub protocol: Protocol,
    pub default_base_url: &'static str,
    pub auth_method: AuthMethodKind,
    pub default_capabilities: Option<ModelCapabilityOverrides>,
    pub suggested_models: &'static [&'static str],
    /// 供"探测连通性/默认模型选择"使用——UI 在用户没填模型时回退到这个。
    pub probe_model: &'static str,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ModelCapabilityOverrides {
    pub supports_vision: Option<bool>,
    pub supports_tool_use: Option<bool>,
}

const fn overrides(
    supports_vision: Option<bool>,
    supports_tool_use: Option<bool>,
) -> Option<ModelCapabilityOverrides> {
    Some(ModelCapabilityOverrides {
        supports_vision,
        supports_tool_use,
    })
}

/// 15 条 preset 覆盖旧 `ProviderType` 枚举里所有带厂牌身份的变体。
/// 旧的 `openai_compat` 不在此列——它对应 `vendor_preset_id = None` 的纯自定义场景。
pub const VENDOR_PRESETS: &[VendorPreset] = &[
    VendorPreset {
        id: "anthropic",
        display_name: "Anthropic",
        protocol: Protocol::Anthropic,
        default_base_url: "https://api.anthropic.com/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &[
            "claude-sonnet-4-5",
            "claude-3-7-sonnet-latest",
            "claude-3-5-haiku-latest",
        ],
        probe_model: "claude-3-5-haiku-latest",
    },
    VendorPreset {
        id: "openai",
        display_name: "OpenAI",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.openai.com/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["gpt-5.4", "gpt-5", "gpt-5-mini"],
        probe_model: "gpt-5-mini",
    },
    VendorPreset {
        id: "gemini",
        display_name: "Google Gemini",
        protocol: Protocol::Gemini,
        default_base_url: "https://generativelanguage.googleapis.com/v1beta",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: overrides(Some(true), None),
        suggested_models: &["gemini-2.5-pro", "gemini-2.5-flash", "gemini-2.0-flash"],
        probe_model: "gemini-2.0-flash",
    },
    VendorPreset {
        id: "fireworks",
        display_name: "Fireworks",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.fireworks.ai/inference/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &[
            "accounts/fireworks/models/deepseek-v3",
            "accounts/fireworks/models/llama-v3p1-70b-instruct",
        ],
        probe_model: "accounts/fireworks/models/llama-v3p1-70b-instruct",
    },
    VendorPreset {
        id: "together",
        display_name: "Together",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.together.xyz/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &[
            "meta-llama/Meta-Llama-3.1-70B-Instruct-Turbo",
            "deepseek-ai/DeepSeek-V3",
        ],
        probe_model: "meta-llama/Meta-Llama-3.1-70B-Instruct-Turbo",
    },
    VendorPreset {
        id: "groq",
        display_name: "Groq",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.groq.com/openai/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &[
            "llama-3.3-70b-versatile",
            "deepseek-r1-distill-llama-70b",
        ],
        probe_model: "llama-3.3-70b-versatile",
    },
    VendorPreset {
        id: "mimo",
        display_name: "Mimo",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.mimo.org/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["moonshot-v1-8k", "moonshot-v1-32k"],
        probe_model: "moonshot-v1-8k",
    },
    VendorPreset {
        id: "nebius",
        display_name: "Nebius",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.studio.nebius.com/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &[
            "nebius::Qwen/Qwen2.5-Coder-32B-Instruct",
            "nebius::meta-llama/Meta-Llama-3.1-70B-Instruct",
        ],
        probe_model: "nebius::Qwen/Qwen2.5-Coder-32B-Instruct",
    },
    VendorPreset {
        id: "xai",
        display_name: "xAI",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.x.ai/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["grok-3-mini", "grok-3"],
        probe_model: "grok-3-mini",
    },
    VendorPreset {
        id: "deepseek",
        display_name: "DeepSeek",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.deepseek.com/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["deepseek-chat", "deepseek-reasoner"],
        probe_model: "deepseek-chat",
    },
    VendorPreset {
        id: "zai",
        display_name: "Z.ai",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.z.ai/api/paas/v4",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["glm-4.6", "coding::glm-4.6"],
        probe_model: "glm-4.6",
    },
    VendorPreset {
        id: "bigmodel",
        display_name: "BigModel (智谱)",
        protocol: Protocol::OpenAi,
        default_base_url: "https://open.bigmodel.cn/api/paas/v4",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["glm-4-plus", "glm-4-air"],
        probe_model: "glm-4-air",
    },
    VendorPreset {
        id: "cohere",
        display_name: "Cohere",
        protocol: Protocol::OpenAi,
        default_base_url: "https://api.cohere.com/v2",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: overrides(None, Some(false)),
        suggested_models: &["command-r-plus", "command-r"],
        probe_model: "command-r",
    },
    VendorPreset {
        id: "ollama",
        display_name: "Ollama",
        protocol: Protocol::OpenAi,
        default_base_url: "http://localhost:11434/v1",
        auth_method: AuthMethodKind::None,
        default_capabilities: None,
        suggested_models: &[
            "qwen2.5-coder:32b",
            "llama3.3:70b",
            "deepseek-r1:32b",
        ],
        probe_model: "qwen2.5-coder:32b",
    },
];

/// 通过稳定 slug 查找 preset。未命中返回 `None`，调用方需要降级到"仅 protocol + override"语义。
pub fn lookup_preset(id: &str) -> Option<&'static VendorPreset> {
    VENDOR_PRESETS.iter().find(|p| p.id == id)
}

/// 查某 preset 的 per-vendor 默认能力覆盖。没有 preset 或 preset 没定义覆盖时返回 `Default::default()`。
pub fn default_capabilities_for(vendor_preset_id: Option<&str>) -> ModelCapabilityOverrides {
    vendor_preset_id
        .and_then(lookup_preset)
        .and_then(|p| p.default_capabilities)
        .unwrap_or_default()
}

/// 返回 (protocol, vendor_preset_id) 对应的默认 base_url；
/// 自定义（vendor_preset_id=None）且 protocol 没 fallback 时返回空串——normalize 会退化为裸 trim。
pub fn default_base_url_for(protocol: Protocol, vendor_preset_id: Option<&str>) -> &'static str {
    vendor_preset_id
        .and_then(lookup_preset)
        .map(|p| p.default_base_url)
        .or_else(|| protocol.fallback_base_url())
        .unwrap_or("")
}

/// UI 用：某 preset 的推荐模型列表；自定义场景（vendor_preset_id=None）返回空。
pub fn suggested_models_for_preset(vendor_preset_id: Option<&str>) -> Vec<String> {
    vendor_preset_id
        .and_then(lookup_preset)
        .map(|p| p.suggested_models.iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

/// UI 用：某 preset 的默认探测模型；自定义场景返回通用保守值 `gpt-4o-mini`。
pub fn probe_model_for_preset(vendor_preset_id: Option<&str>) -> &'static str {
    vendor_preset_id
        .and_then(lookup_preset)
        .map(|p| p.probe_model)
        .unwrap_or("gpt-4o-mini")
}

/// UI 用：是否需要探测模型能力。对于 March 内置能力表覆盖的三家官方厂牌
/// （anthropic / openai / gemini）直接用内置表，其他一律走探测。
pub fn should_probe_vendor(vendor_preset_id: Option<&str>) -> bool {
    !matches!(
        vendor_preset_id,
        Some("openai") | Some("anthropic") | Some("gemini")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_known() {
        let preset = lookup_preset("deepseek").expect("deepseek preset exists");
        assert_eq!(preset.protocol, Protocol::OpenAi);
        assert_eq!(preset.default_base_url, "https://api.deepseek.com/v1");
        assert_eq!(preset.auth_method, AuthMethodKind::ApiKey);
    }

    #[test]
    fn lookup_unknown() {
        assert!(lookup_preset("does-not-exist").is_none());
    }

    #[test]
    fn all_presets_non_empty_fields() {
        assert!(!VENDOR_PRESETS.is_empty());
        for preset in VENDOR_PRESETS {
            assert!(!preset.id.is_empty(), "preset id must be non-empty");
            assert!(
                !preset.display_name.is_empty(),
                "preset {} display_name must be non-empty",
                preset.id
            );
            assert!(
                !preset.default_base_url.is_empty(),
                "preset {} default_base_url must be non-empty",
                preset.id
            );
        }
    }

    #[test]
    fn preset_ids_unique() {
        let mut seen = std::collections::HashSet::new();
        for preset in VENDOR_PRESETS {
            assert!(seen.insert(preset.id), "duplicate preset id: {}", preset.id);
        }
    }

    #[test]
    fn ollama_has_no_auth() {
        let ollama = lookup_preset("ollama").expect("ollama preset");
        assert_eq!(ollama.auth_method, AuthMethodKind::None);
    }

    #[test]
    fn per_vendor_overrides() {
        let gemini = lookup_preset("gemini").unwrap();
        assert_eq!(
            gemini.default_capabilities.unwrap().supports_vision,
            Some(true),
        );

        let cohere = lookup_preset("cohere").unwrap();
        assert_eq!(
            cohere.default_capabilities.unwrap().supports_tool_use,
            Some(false),
        );
    }
}
