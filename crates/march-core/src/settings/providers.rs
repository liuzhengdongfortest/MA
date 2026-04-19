use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};

use super::{
    AuthMethod, Protocol, ProviderRecord, SettingsStorage, default_base_url_for, delete_setting,
    lookup_preset, normalize_optional_string, normalize_provider_base_url, system_time_from_unix,
    unix_timestamp,
};
use super::auth::AuthMethodKind;

/// 根据 (vendor_preset_id, api_key) 组装 `AuthMethod`。`ollama` preset 的用户在 DB 里
/// `api_key` 列通常是空串；非 ollama 非空的 api_key 视作 `AuthMethod::ApiKey`。
fn auth_from_legacy(vendor_preset_id: Option<&str>, api_key: &str) -> AuthMethod {
    let requires_key = !matches!(vendor_preset_id, Some("ollama"));
    if requires_key && !api_key.is_empty() {
        AuthMethod::ApiKey {
            key: api_key.to_string(),
        }
    } else if !requires_key {
        AuthMethod::None
    } else {
        // api_key 为空但 preset 要求 key——把空串原样带上，后续保存/探测时会校验
        AuthMethod::ApiKey {
            key: api_key.to_string(),
        }
    }
}

fn decode_provider_row(
    id: i64,
    name: String,
    api_key: String,
    base_url_raw: String,
    created_at: i64,
    protocol_raw: String,
    vendor_preset_id_raw: String,
) -> Result<ProviderRecord> {
    let protocol = Protocol::from_db_value(&protocol_raw)
        .ok_or_else(|| anyhow::anyhow!("unsupported protocol {protocol_raw}"))?;
    let vendor_preset_id = if vendor_preset_id_raw.is_empty() {
        None
    } else {
        Some(vendor_preset_id_raw)
    };
    let base_url_override = normalize_optional_string(base_url_raw);
    let auth = auth_from_legacy(vendor_preset_id.as_deref(), &api_key);

    Ok(ProviderRecord {
        id,
        name,
        protocol,
        vendor_preset_id,
        auth,
        base_url_override,
        created_at: system_time_from_unix(created_at)?,
    })
}

const PROVIDER_SELECT_COLS: &str =
    "id, name, api_key, base_url, created_at, protocol, vendor_preset_id";

impl SettingsStorage {
    pub fn list_providers(&self) -> Result<Vec<ProviderRecord>> {
        let sql = format!(
            "SELECT {PROVIDER_SELECT_COLS} FROM providers ORDER BY created_at ASC, id ASC"
        );
        let mut statement = self
            .connection
            .prepare(&sql)
            .context("failed to prepare provider list query")?;

        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .context("failed to query providers")?;

        let mut providers = Vec::new();
        for row in rows {
            let row = row.context("failed to decode provider row")?;
            providers.push(decode_provider_row(
                row.0, row.1, row.2, row.3, row.4, row.5, row.6,
            )?);
        }
        Ok(providers)
    }

    pub fn upsert_provider(
        &self,
        provider_id: Option<i64>,
        protocol: Protocol,
        vendor_preset_id: Option<&str>,
        name: impl AsRef<str>,
        api_key: impl AsRef<str>,
        base_url: impl AsRef<str>,
    ) -> Result<ProviderRecord> {
        let name = name.as_ref().trim();
        let api_key = api_key.as_ref().trim().to_string();
        let default_base = default_base_url_for(protocol, vendor_preset_id);
        let base_url = normalize_provider_base_url(default_base, base_url.as_ref());

        if name.is_empty() {
            bail!("provider name cannot be empty");
        }
        // 只有纯自定义（无 preset）的 OpenAI-compat 要求必须填 base_url
        if vendor_preset_id.is_none() && matches!(protocol, Protocol::OpenAi) && base_url.is_none()
        {
            bail!("provider base url cannot be empty");
        }

        let requires_api_key = match vendor_preset_id.and_then(lookup_preset) {
            Some(preset) => !matches!(preset.auth_method, AuthMethodKind::None),
            None => true, // 自定义 OpenAI-compat 要求 key
        };

        // legacy `provider_type` 列的 db 值：有 preset 用 slug，纯自定义（无 preset + OpenAi 协议）写 "openai_compat"
        let legacy_provider_type_db = match vendor_preset_id {
            Some(slug) => slug,
            None => "openai_compat",
        };
        let protocol_db = protocol.as_db_value();
        let vendor_db = vendor_preset_id.unwrap_or("");

        let now = SystemTime::now();
        let created_at = unix_timestamp(now)?;

        match provider_id {
            Some(id) => {
                let existing = self.load_provider(id)?;
                let api_key = if api_key.is_empty() {
                    existing.auth.api_key_str().to_string()
                } else {
                    api_key
                };
                if requires_api_key && api_key.trim().is_empty() {
                    bail!("provider api key cannot be empty");
                }
                let affected = self
                    .connection
                    .execute(
                        "UPDATE providers
                         SET name = ?2, provider_type = ?3, api_key = ?4, base_url = ?5,
                             protocol = ?6, vendor_preset_id = ?7
                         WHERE id = ?1",
                        params![
                            id,
                            name,
                            legacy_provider_type_db,
                            api_key,
                            base_url.as_deref().unwrap_or_default(),
                            protocol_db,
                            vendor_db,
                        ],
                    )
                    .context("failed to update provider")?;

                if affected == 0 {
                    bail!("provider {} not found", id);
                }

                self.load_provider(id)
            }
            None => {
                if requires_api_key && api_key.is_empty() {
                    bail!("provider api key cannot be empty");
                }
                self.connection
                    .execute(
                        "INSERT INTO providers (name, provider_type, api_key, base_url, created_at, protocol, vendor_preset_id)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            name,
                            legacy_provider_type_db,
                            api_key,
                            base_url.as_deref().unwrap_or_default(),
                            created_at,
                            protocol_db,
                            vendor_db,
                        ],
                    )
                    .context("failed to insert provider")?;
                let id = self.connection.last_insert_rowid();
                self.load_provider(id)
            }
        }
    }

    pub fn delete_provider(&self, provider_id: i64) -> Result<()> {
        let affected = self
            .connection
            .execute("DELETE FROM providers WHERE id = ?1", params![provider_id])
            .context("failed to delete provider")?;

        if affected == 0 {
            bail!("provider {} not found", provider_id);
        }

        let default_model_config_id = self.get_setting_i64("default_model_config_id")?;
        if let Some(default_model_config_id) = default_model_config_id {
            let default_model_config = self.load_model_config(default_model_config_id)?;
            if default_model_config.provider_id == provider_id {
                delete_setting(&self.connection, "default_model_config_id")?;
            }
        }

        Ok(())
    }

    pub fn load_provider(&self, provider_id: i64) -> Result<ProviderRecord> {
        let sql = format!("SELECT {PROVIDER_SELECT_COLS} FROM providers WHERE id = ?1");
        let row = self
            .connection
            .query_row(&sql, params![provider_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .optional()
            .context("failed to load provider")?
            .ok_or_else(|| anyhow::anyhow!("provider {} not found", provider_id))?;

        decode_provider_row(row.0, row.1, row.2, row.3, row.4, row.5, row.6)
    }
}
