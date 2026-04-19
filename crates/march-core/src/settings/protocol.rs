//! Protocol：协议族的闭枚举。
//!
//! 一一对应一个 WireAdapter：AnthropicWire / OpenAiWire / GeminiWire。
//! 只在真出新协议时才加变体；不承担"厂牌身份"语义（那是 VendorPreset 的事）。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Protocol {
    Anthropic,
    OpenAi,
    Gemini,
}

impl Protocol {
    pub fn as_db_value(self) -> &'static str {
        match self {
            Protocol::Anthropic => "anthropic",
            Protocol::OpenAi => "openai",
            Protocol::Gemini => "gemini",
        }
    }

    pub fn from_db_value(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "anthropic" => Some(Self::Anthropic),
            "openai" => Some(Self::OpenAi),
            "gemini" => Some(Self::Gemini),
            _ => None,
        }
    }

    /// 无 VendorPreset 身份、也无 `base_url_override` 时的兜底端点。
    /// OpenAi 协议允许不绑 preset 的纯自定义用法（旧 `openai_compat`），此时需要用户显式填 base_url，
    /// 所以返回 `None` 表示"请调用方报错"；Anthropic / Gemini 协议的自定义场景极少，同样返回 `None`。
    pub fn fallback_base_url(self) -> Option<&'static str> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_value_roundtrip() {
        for p in [Protocol::Anthropic, Protocol::OpenAi, Protocol::Gemini] {
            assert_eq!(Protocol::from_db_value(p.as_db_value()), Some(p));
        }
        assert_eq!(Protocol::from_db_value("unknown"), None);
        assert_eq!(Protocol::from_db_value("  OpenAI  "), Some(Protocol::OpenAi));
    }
}
