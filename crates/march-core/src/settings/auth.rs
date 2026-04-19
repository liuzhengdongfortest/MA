//! AuthMethod：认证方式枚举。
//!
//! 本 feature 只实装 `None` / `ApiKey`；`OAuth` 变体仅保留形状占位，
//! 运行时 match 到时 bail，不接半成品 flow。后续 OAuth feature 接入时再落地 flow 和存储。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthMethod {
    None,
    ApiKey { key: String },
    OAuth {
        access_token: String,
        refresh_token: Option<String>,
        /// Unix 秒。
        expires_at: Option<i64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethodKind {
    None,
    ApiKey,
    OAuth,
}

impl AuthMethod {
    pub fn kind(&self) -> AuthMethodKind {
        match self {
            AuthMethod::None => AuthMethodKind::None,
            AuthMethod::ApiKey { .. } => AuthMethodKind::ApiKey,
            AuthMethod::OAuth { .. } => AuthMethodKind::OAuth,
        }
    }

    pub fn requires_credential(&self) -> bool {
        !matches!(self, AuthMethod::None)
    }

    /// 对外暴露 api_key 字符串——仅 `ApiKey` 变体有意义，其他返回空串。
    /// 供兼容现有 `api_key: &str` 读取位点（`RuntimeProviderConfig`、wire 层）使用。
    pub fn api_key_str(&self) -> &str {
        match self {
            AuthMethod::ApiKey { key } => key.as_str(),
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_matches_variant() {
        assert_eq!(AuthMethod::None.kind(), AuthMethodKind::None);
        assert_eq!(
            AuthMethod::ApiKey { key: "sk".into() }.kind(),
            AuthMethodKind::ApiKey,
        );
        assert_eq!(
            AuthMethod::OAuth {
                access_token: "tok".into(),
                refresh_token: None,
                expires_at: None,
            }
            .kind(),
            AuthMethodKind::OAuth,
        );
    }

    #[test]
    fn requires_credential() {
        assert!(!AuthMethod::None.requires_credential());
        assert!(AuthMethod::ApiKey { key: "sk".into() }.requires_credential());
    }

    #[test]
    fn api_key_str() {
        assert_eq!(AuthMethod::None.api_key_str(), "");
        assert_eq!(AuthMethod::ApiKey { key: "sk-123".into() }.api_key_str(), "sk-123");
    }
}
