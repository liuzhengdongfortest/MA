use std::time::SystemTime;

use super::auth::AuthMethod;
use super::protocol::Protocol;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerToolCapability {
    WebSearch,
    CodeExecution,
    FileSearch,
}

impl ServerToolCapability {
    pub fn as_db_value(self) -> &'static str {
        match self {
            Self::WebSearch => "web_search",
            Self::CodeExecution => "code_execution",
            Self::FileSearch => "file_search",
        }
    }

    pub fn from_db_value(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "web_search" => Some(Self::WebSearch),
            "code_execution" => Some(Self::CodeExecution),
            "file_search" => Some(Self::FileSearch),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerToolFormat {
    Anthropic,
    OpenAiResponses,
    OpenAiChatCompletions,
    Gemini,
}

impl ServerToolFormat {
    pub fn as_db_value(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAiResponses => "openai_responses",
            Self::OpenAiChatCompletions => "openai_chat_completions",
            Self::Gemini => "gemini",
        }
    }

    pub fn from_db_value(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "anthropic" => Some(Self::Anthropic),
            "openai_responses" => Some(Self::OpenAiResponses),
            "openai_chat_completions" => Some(Self::OpenAiChatCompletions),
            "gemini" => Some(Self::Gemini),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerToolConfig {
    pub capability: ServerToolCapability,
    pub format: ServerToolFormat,
}

/// Provider 记录。`protocol` + `vendor_preset_id` 是厂牌身份的正式字段；
/// `auth` 持有认证凭据；`base_url_override` 是用户手填的端点覆盖。
///
/// DB 仍保留 legacy `provider_type` / `api_key` / `base_url` 列，但仅作为 migration
/// 读取入口——不再镜像到内存结构上。
#[derive(Debug, Clone)]
pub struct ProviderRecord {
    pub id: i64,
    pub name: String,
    pub protocol: Protocol,
    /// 稳定 slug，指向 `VENDOR_PRESETS` 里某条记录；`None` 表示纯自定义（旧 `OpenAiCompat`）
    pub vendor_preset_id: Option<String>,
    pub auth: AuthMethod,
    /// 用户手填的 base_url override；`None` 表示用 preset 的 default / protocol 的 fallback
    pub base_url_override: Option<String>,
    pub created_at: SystemTime,
}

#[derive(Debug, Clone)]
pub struct ModelConfigRecord {
    pub id: i64,
    pub provider_id: i64,
    pub model_id: String,
    pub display_name: Option<String>,
    pub context_window: usize,
    pub max_output_tokens: usize,
    pub supports_tool_use: bool,
    pub supports_vision: bool,
    pub supports_audio: bool,
    pub supports_pdf: bool,
    pub probed_at: Option<i64>,
    pub server_tools: Vec<ServerToolConfig>,
}

pub type ProviderModelRecord = ModelConfigRecord;

#[derive(Debug, Clone)]
pub struct ProviderSettingsSnapshot {
    pub providers: Vec<ProviderRecord>,
    pub model_configs: Vec<ModelConfigRecord>,
    pub agent_profiles: Vec<AgentProfileRecord>,
    pub default_model_config_id: Option<i64>,
    pub custom_system_core: Option<String>,
    pub use_custom_system_core: bool,
}

#[derive(Debug, Clone)]
pub struct AgentProfileRecord {
    pub id: i64,
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub system_prompt: String,
    pub avatar_color: String,
    pub model_config_id: Option<i64>,
    pub provider_id: Option<i64>,
    pub model_id: Option<String>,
    pub created_at: SystemTime,
    pub updated_at: SystemTime,
}
