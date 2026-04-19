---
doc_type: feature-design
feature: 2026-04-19-provider-structure-refactor
status: approved
summary: 把 settings 层的 ProviderType 单一枚举拆成 Protocol（闭枚举）× VendorPreset（静态数据表）× AuthMethod（扩展点枚举）三个正交概念，让未来加厂牌 / 加协议 / 加认证方式从"动一处要改四处"变成"往数据表里加一行"
tags: [provider, refactor, architecture, settings, migration]
---

# Provider 底层结构重构 Design

> Stage 1 | 2026-04-19 | 上游：[brainstorm.md](brainstorm.md)

## 0. 术语约定

| 术语 | 定义 | 防冲突结论 |
|---|---|---|
| **Protocol** | 协议族的闭枚举，三个变体 `Anthropic` / `OpenAi` / `Gemini`，一一对应一个 `WireAdapter`。**只在真出新协议时才加变体**（如未来 Cohere v2 自成协议族）。 | grep 命中只在 `browser.md`（CDP）、`lsp.md`（LSP）的无关语境，`crates/march-core/src/` 下无同名类型。安全。 |
| **VendorPreset** | March 预置的供应商目录条目，结构 `{ id, display_name, protocol, default_base_url, auth_method, icon_hint, hidden }`。**数据表**，不是枚举。id 用稳定字符串 slug（`"deepseek"` / `"fireworks"` / `"ollama"` 等）。 | grep 全仓唯一。 |
| **AuthMethod** | 认证方式枚举，初版变体 `ApiKey { key: String }` / `None` / `OAuth { ...reserved }`。`OAuth` 本阶段只留形状占位，不做实际 flow。 | grep 全仓唯一。注意与未来可能的 `AuthProvider`（如果 OAuth 阶段引入）区分——本 feature 不引入 `AuthProvider`。 |
| **`vendor_preset_id`** | 字符串 slug，长期绑定在 `ProviderConfig` 上，允许 `None`（表示纯自定义，无预置身份）。**字符串 ID 不是外键**——预置表变更不破坏旧配置，查不到 preset 时仍按原 `protocol + base_url_override` 正常运行。 | 新增字段，无冲突。 |
| **`base_url_override`** | 用户对某个 provider 手填的 base_url；`None` 表示用 VendorPreset 的 `default_base_url`，或 Protocol 的兜底（纯自定义无 preset 时必填）。**语义替换掉旧 `base_url: Option<String>`**，语义更明确。 | 重命名现有字段。 |

## 1. 决策与约束

### 需求摘要

**做什么**：把 `crates/march-core/src/settings/types.rs` 里的 `ProviderType` 扁平枚举（15 个变体混着协议 + 厂牌）拆成三个正交概念（Protocol / VendorPreset / AuthMethod），并把 DB schema、`ProviderRecord`、`RuntimeProviderConfig` 以及所有消费点同步迁移。

**为谁**：项目维护者自己——当前没有用户可感知的新功能，这次重构为的是**让后续 feature 能便宜**：预置厂牌目录、OpenAI OAuth、模型页 UX 简化，落地时只改配置表或扩 enum 变体，不动架构骨架。

**成功标准**（均可独立验证）：
1. 仓内 `ProviderType::` 搜索零命中（除 migration 内部的 legacy 字符串映射表外）。
2. 新建/编辑/删除 Provider、切换 Model、发起一次 chat 回合三条链路回归通过。
3. 一份旧版 `settings.db`（带 `provider_type = 'deepseek'` 等旧值）能被 migration 正确升级到新 schema，`providers` 表的每一行都能回到正确的 `protocol + vendor_preset_id`。
4. 新增一个厂牌（示例："moonshot"，protocol=OpenAi，base_url=`https://api.moonshot.cn/v1`）仅需在 `vendor_preset.rs` 的 const 表里加一条记录，零代码路由改动。

**明显不做**：
- 模型页"能力编辑退居幕后" / 预置厂牌一键释放全部模型——UX 动作另开 feature。
- OAuth 实际 flow（回调、token 刷新、刷新失败重试）——本 feature 只定义 `AuthMethod::OAuth` 形状占位，运行时 match 到这个变体时 `bail!("oauth not yet wired")`。
- 用户可扩展 plugin（brainstorm 方向 C）。
- 新建供应商向导 UI 重做——保证现有 UI 按新契约能工作即可，样式改版另开。
- 预置厂牌变更时的用户端同步提示——见下文"关键决策 5"。

### 关键决策

**决策 1：放哪个模块**

本 feature 完全在 `crates/march-core/src/settings/` 和 `crates/march-core/src/provider/` 两层里展开，不新增模块。新加三个源文件放在 `settings/` 下：`protocol.rs` / `auth.rs` / `vendor_preset.rs`。原因：`settings` 模块的职责本来就是"持久化形态的 provider 配置模型"，这次拆分是把该模块内部的单一枚举拆成三个更小的类型，仍然属于该模块。

**决策 2：VendorPreset 的存放形式**

选 Rust `const` 表（`vendor_preset.rs` 里的 `pub const VENDOR_PRESETS: &[VendorPreset] = &[...]`），**否决 `vendors.toml` 外部文件**方案。理由：
- 当前的变化频率（季度级）远低于热更新价值曲线的拐点。
- const 表可以直接享受 Rust 类型检查（protocol 字段是枚举、不允许拼错）；toml 要额外做解析和校验。
- "未来真要热更新" = 那时再从 const 表迁到 toml，代价不大，且那时才会有清晰的"热更新"需求形状。

**假设**：用户接受"加新厂牌要发新版 March"这个约束。如果希望即使不发版也能让用户配置自定义 preset，请在 review 时反对这条决策。

**决策 3：AuthMethod 初版形状**

```rust
pub enum AuthMethod {
    None,                    // Ollama 这类不需要凭据的 provider
    ApiKey { key: String },  // 绝大多数
    OAuth {                  // 占位，本 feature 不接 flow
        access_token: String,
        refresh_token: Option<String>,
        expires_at: Option<i64>,   // Unix 秒
    },
}
```

OAuth 变体的字段取"最小够用集合"，不含 `client_id` / `scope` 等 flow 期专用信息——那些属于配置而非凭据本身，OAuth flow 接入时再引入专门的 `OAuthConfig`。本 feature 的运行时代码遇到 `AuthMethod::OAuth` 时直接 `bail!("oauth auth not yet implemented")`，不混入半成品 flow。

**假设**：OAuth 的 `access_token` 和现有 `api_key` 的存储安全等级相同（都是明文写 `settings.db`，文件权限 600）。不单独引入 OS keychain。

**决策 4：DB migration 策略**

加列而非替换列。新增两列 `protocol` / `vendor_preset_id`（`auth_method` 暂不入库——见下面原因）；旧 `provider_type` 列**保留一个版本**作为安全垫，下一个 feature 再做 drop。

`auth_method` 怎么存：**本 feature 先不加独立列**。现有 `api_key` 列继续作为 `AuthMethod::ApiKey` 的载体；`Ollama` 这种 `AuthMethod::None` 通过 `vendor_preset_id='ollama'` 在代码里派生（查 preset 表得到 `auth_method=None`）。`AuthMethod::OAuth` 的存储留给 OAuth feature 接入时再加列——那时会知道具体需要哪些字段。这样本 feature 的 DB 改动只是加两列 + 一次数据迁移，风险可控。

legacy `provider_type` 字符串 → `(protocol, vendor_preset_id)` 映射表（完整 15 项）：

| legacy value | protocol | vendor_preset_id |
|---|---|---|
| `anthropic` | `anthropic` | `anthropic` |
| `openai` | `openai` | `openai` |
| `gemini` | `gemini` | `gemini` |
| `openai_compat` | `openai` | `NULL`（无 preset 身份，纯自定义） |
| `deepseek` | `openai` | `deepseek` |
| `fireworks` | `openai` | `fireworks` |
| `together` | `openai` | `together` |
| `groq` | `openai` | `groq` |
| `mimo` | `openai` | `mimo` |
| `nebius` | `openai` | `nebius` |
| `xai` | `openai` | `xai` |
| `zai` | `openai` | `zai` |
| `bigmodel` | `openai` | `bigmodel` |
| `cohere` | `openai` | `cohere` |
| `ollama` | `openai` | `ollama` |

migration 失败回滚：加列失败直接 `bail!`——旧 `provider_type` 列仍是权威，下次启动仍能正常读旧字段。populate 新列失败同理：旧列还在，重启能重跑 migration。

**决策 5：预置厂牌变更的同步语义**

不做用户端提示。`ProviderConfig` 运行时 base_url 解析顺序：

```
base_url_override.unwrap_or_else(|| vendor_preset_id.and_then(lookup).map(|p| p.default_base_url)).unwrap_or_else(|| protocol.fallback_base_url())
```

- 用户没手动改过（`base_url_override = None`）：自动跟随新 preset 的 `default_base_url`。
- 用户手动改过：override 一直生效，preset 怎么变都不影响。

**被拒方案**：弹"该厂牌默认端点已变更，是否更新"提示——用户绝大多数情况下都会点确认，提示成了噪音；需要的人自己改 override 即可。

**决策 6：默认能力里的 vendor-specific 规则归属**

`ui/provider.rs:491-509` 的 `resolve_model_capabilities` 里混了两类规则：
- **per-vendor**：`matches!(provider_type, ProviderType::Gemini)` 给 `supports_vision = true`；`matches!(provider_type, ProviderType::Cohere)` 给 `supports_tool_use = false`。这些**挪进 `VendorPreset::default_capabilities`**（一个 `Option<ModelCapabilityOverrides>` 字段）。
- **per-model-name heuristic**：`gpt-4o` / `claude-3` / `vision` / `vl` 这些字符串匹配**保留在原位**——它们是跨 vendor 的、按模型名字反射的启发式，不属于 vendor 的 preset。

这条重构顺带完成，不单独列一步。

**被拒方案（brainstorm 方向 B）**：只拆 Protocol，其他留在扁平枚举里——半拉子方案，加厂牌仍是代码改动、OAuth 到来时还要再迁移一次。

**被拒方案（brainstorm 方向 C）**：trait ProviderPlugin 注册表——当前变化轴是数据维度，trait 抽象过早。

**被拒方案（brainstorm 方向 D）**：后端只认协议，厂牌纯前端 JSON——丢信息，未来 preset-specific 定制化没挂接点。

### 主流程概述

**正常路径**（运行时一次 chat 请求的 provider 解析）：

```
TaskRecord.selected_model_config_id
    → load_model_config() → provider_id
        → load_provider() → ProviderRecord { protocol, vendor_preset_id, auth, base_url_override }
            → RuntimeProviderConfig { protocol, base_url (resolved), auth, ... }
                → adapter_for(protocol) → WireAdapter
                    → WireAdapter.build_request(config, messages, ...)
```

**关键异常**：
- `vendor_preset_id` 存的 slug 在当前版本的 const 表里查不到（用户配置是旧版本 March 建的，新版删了这个 preset）：降级为"仅用 protocol + base_url_override / fallback"，能跑就跑，并在 debug log 里打一条 `vendor preset "{id}" not found, treating as custom`。
- `base_url_override = None` 且 `vendor_preset_id = None` 且该 protocol 没有 fallback base_url：`bail!`，让用户去设置页填 base_url。
- Migration 读到未知 legacy `provider_type` 字符串（映射表里没有）：`bail!` 并提示用户手动修复——静默丢掉 provider 条目比报错更糟。

## 2. 接口契约

### 2.1 新增类型（`crates/march-core/src/settings/`）

```rust
// 来源：crates/march-core/src/settings/protocol.rs（新建）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Anthropic,  // AnthropicWire, /messages
    OpenAi,     // OpenAiWire, /chat/completions 或 /responses
    Gemini,     // GeminiWire, generateContent
}

impl Protocol {
    pub fn as_db_value(self) -> &'static str { /* "anthropic" | "openai" | "gemini" */ }
    pub fn from_db_value(raw: &str) -> Option<Self>;
    pub fn fallback_base_url(self) -> Option<&'static str>;
    // 旧的 uses_openai_responses_api 语义上属于 "要不要走 /responses 端点"，
    // 这属于 OpenAi 协议内部子策略，保留在 wire/shared.rs 里，不提升到 Protocol 层。
}
```

```rust
// 来源：crates/march-core/src/settings/vendor_preset.rs（新建）
#[derive(Debug, Clone, Copy)]
pub struct VendorPreset {
    pub id: &'static str,              // slug，DB 持久化字符串
    pub display_name: &'static str,
    pub protocol: Protocol,
    pub default_base_url: &'static str,
    pub auth_method: AuthMethodKind,   // Preset 里只存 kind，具体凭据来自 ProviderRecord.auth
    pub default_capabilities: Option<ModelCapabilityOverrides>,
    pub suggested_models: &'static [&'static str],
}

#[derive(Debug, Clone, Copy)]
pub enum AuthMethodKind { None, ApiKey, OAuth }

#[derive(Debug, Clone, Copy, Default)]
pub struct ModelCapabilityOverrides {
    pub supports_vision: Option<bool>,
    pub supports_tool_use: Option<bool>,
}

pub const VENDOR_PRESETS: &[VendorPreset] = &[
    VendorPreset {
        id: "anthropic",
        display_name: "Anthropic",
        protocol: Protocol::Anthropic,
        default_base_url: "https://api.anthropic.com/v1",
        auth_method: AuthMethodKind::ApiKey,
        default_capabilities: None,
        suggested_models: &["claude-sonnet-4-5", "claude-3-7-sonnet-latest", "claude-3-5-haiku-latest"],
    },
    // ... openai / gemini / deepseek / fireworks / ... ollama / cohere / xai / zai / bigmodel / mimo / nebius / together / groq
    VendorPreset {
        id: "cohere",
        protocol: Protocol::OpenAi,
        default_capabilities: Some(ModelCapabilityOverrides {
            supports_tool_use: Some(false),
            ..Default::default()
        }),
        // ...
    },
];

pub fn lookup_preset(id: &str) -> Option<&'static VendorPreset>;
```

```rust
// 来源：crates/march-core/src/settings/auth.rs（新建）
#[derive(Debug, Clone)]
pub enum AuthMethod {
    None,
    ApiKey { key: String },
    OAuth { access_token: String, refresh_token: Option<String>, expires_at: Option<i64> },
}

impl AuthMethod {
    pub fn kind(&self) -> AuthMethodKind;
    pub fn requires_credential(&self) -> bool;  // !matches!(self, Self::None)
}
```

### 2.2 变更 `ProviderRecord`（`settings/types.rs`）

**输入示例**：从 DB 读一行 `providers`（旧 schema）：

```
id=5, name="My DeepSeek", provider_type="deepseek", api_key="sk-...",
base_url="", created_at=1712000000
```

**输出**（新 `ProviderRecord`）：

```rust
ProviderRecord {
    id: 5,
    name: "My DeepSeek",
    protocol: Protocol::OpenAi,
    vendor_preset_id: Some("deepseek"),
    auth: AuthMethod::ApiKey { key: "sk-..." },
    base_url_override: None,
    created_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1712000000),
}
```

**错误路径**：
- 若 `protocol` 列解析失败（字符串非 `anthropic`/`openai`/`gemini`）→ `anyhow!("unsupported protocol {raw}")`。
- 若 `vendor_preset_id` 存的 slug 查不到 → **不报错**，记 debug log 后视作 `None`（preset 被移除后旧配置仍能运行）。

### 2.3 `RuntimeProviderConfig` 变更

```rust
// 来源：crates/march-core/src/provider.rs
pub struct RuntimeProviderConfig {
    pub protocol: Protocol,           // 原 provider_type 降级为只承担协议路由
    pub vendor_preset_id: Option<String>,  // 新增，用于查 preset 的 per-vendor 行为（如 default capabilities）
    pub auth: AuthMethod,             // 原 api_key: String 升级
    pub base_url: Option<String>,     // override；None 表示用 preset/fallback
    // 其余字段（model / server_tools / temperature / ...）不变
}
```

**资源解析函数**（新增）：

```rust
// 来源：crates/march-core/src/provider/transport.rs
pub(super) fn provider_base_url(config: &RuntimeProviderConfig) -> String {
    config.base_url.as_deref()
        .map(str::to_string)
        .or_else(|| config.vendor_preset_id.as_deref()
            .and_then(lookup_preset)
            .map(|p| p.default_base_url.to_string()))
        .or_else(|| config.protocol.fallback_base_url().map(str::to_string))
        .unwrap_or_else(|| panic!("no base_url resolvable for protocol {:?}", config.protocol))
}
```

### 2.4 `adapter_for` 变更

**变更前**（`provider/wire.rs:81`）：

```rust
pub(super) fn adapter_for(config: &RuntimeProviderConfig) -> Box<dyn WireAdapter + Send + Sync + 'static> {
    if config.provider_type.uses_anthropic_api() { Box::new(AnthropicWire) }
    else if config.provider_type.uses_gemini_api() { Box::new(GeminiWire) }
    else { Box::new(OpenAiWire) }
}
```

**变更后**：

```rust
pub(super) fn adapter_for(config: &RuntimeProviderConfig) -> Box<dyn WireAdapter + Send + Sync + 'static> {
    match config.protocol {
        Protocol::Anthropic => Box::new(AnthropicWire),
        Protocol::Gemini => Box::new(GeminiWire),
        Protocol::OpenAi => Box::new(OpenAiWire),
    }
}
```

### 2.5 前端契约（无破坏性变更）

**假设**：前端 `useSettingsModelForm.ts:356` 以及相关组件依赖的是序列化后的字符串（`provider_type: string`）。本 feature **保持 UI 视图模型字段名 `provider_type` 不变**，值从"旧 flat enum 字符串"变成"`protocol + '/' + vendor_preset_id` 或单 `protocol`"——但这会牵扯前端改造，不在 scope 里。

**落地方案**：UI 视图模型字段改名为 `protocol: string` 和 `vendor_preset_id: string | null`，前端 `useSettingsModelForm.ts` 和相关 Vue 组件同步改。这是本 feature 必须带上的前端改动，否则编译通不过（TS 类型不匹配）。

**前端改动清单**（具体位置由 implement 阶段搜 `provider_type` 字符串命中确定）：
- `src/composables/settings/useSettingsModelForm.ts`：表单字段从 `provider_type` 拆成 `protocol + vendor_preset_id`
- 新建供应商向导：先选 preset（或选"自定义"），选完自动推导 protocol；"自定义"路径要求用户显式选 protocol + 填 base_url
- 供应商列表显示：根据 `vendor_preset_id` 查 preset display_name 和图标；`None` 时显示 `protocol + " (自定义)"`

**假设**：前端新建供应商向导的"先选 preset 或自定义"这个 UX 是可接受的（现有 UX 是"先选 provider type 下拉"，本质一致，只是下拉项从 15 个合并成"3 协议 + N preset"）。

## 3. 实现提示

### 3.1 目标文件状况评估

`ui/provider.rs` 613 行略长，但问题集中在 `resolve_model_capabilities`（455-509 行，混了 per-vendor 和 per-model 规则）和 `suggested_models_for_provider_type`（545-）。本次重构的自然副作用就是把这些 per-vendor 规则挪进 `VendorPreset` 表，挪完 `ui/provider.rs` 会**变短而不是变长**。**不需要单独的"先搬不改行为"步骤**。

其他文件健康。

### 3.2 改动计划

| 文件 | 改动类型 | 内容 |
|---|---|---|
| `crates/march-core/src/settings/protocol.rs` | 新建 | `Protocol` 枚举 + 编解码 + `fallback_base_url` |
| `crates/march-core/src/settings/auth.rs` | 新建 | `AuthMethod` 枚举 + `AuthMethodKind` |
| `crates/march-core/src/settings/vendor_preset.rs` | 新建 | `VendorPreset` 结构 + `VENDOR_PRESETS` const 表（15 条）+ `lookup_preset` + `default_capabilities_for` helper |
| `crates/march-core/src/settings/types.rs` | 改 | `ProviderType` 删除；`ProviderRecord` 字段替换（`protocol` / `vendor_preset_id` / `auth` / `base_url_override`）；`ServerToolCapability` / `ServerToolFormat` 不动 |
| `crates/march-core/src/settings/mod.rs` | 改 | 导出新模块、移除 `ProviderType` 导出 |
| `crates/march-core/src/settings/providers.rs` | 改 | `list_providers` / `load_provider` / `upsert_provider` 读写新列；`upsert` 接受 `protocol + vendor_preset_id + auth` 参数 |
| `crates/march-core/src/settings/migrations.rs` | 改 | 新增 `migrate_provider_type_split`：加 `protocol` / `vendor_preset_id` 列 → 按映射表回填 → 旧 `provider_type` 列保留 |
| `crates/march-core/src/settings/normalize.rs` | 改 | `normalize_provider_base_url(provider_type)` → `normalize_provider_base_url(protocol, vendor_preset_id)` |
| `crates/march-core/src/provider.rs` | 改 | `RuntimeProviderConfig` 字段替换；`ProviderClient` 构造参数相应更新 |
| `crates/march-core/src/provider/wire.rs` | 改 | `adapter_for` 看 `config.protocol` |
| `crates/march-core/src/provider/wire/shared.rs` | 改 | `should_use_openai_responses_api` 看 `config.protocol == OpenAi && 条件` |
| `crates/march-core/src/provider/transport.rs` | 改 | `provider_base_url` / `list_model_descriptors` 改用 `protocol + vendor_preset_id`；Anthropic / Gemini 分支改看 protocol |
| `crates/march-core/src/provider/probe.rs` | 改 | 连通性探测的 provider_type 分支改看 protocol |
| `crates/march-core/src/provider/delivery.rs` | 改 | debug log 里 `provider_type.as_db_value()` → `protocol.as_db_value() + "::" + vendor_preset_id.unwrap_or("custom")` |
| `crates/march-core/src/ui/provider.rs` | 改 | 最多命中点：`resolve_model_capabilities` 里 per-vendor 分支迁到 `vendor_preset.rs`；`suggested_models_for_provider_type` 改查 preset；`should_probe_provider` 改看 `vendor_preset_id.is_some()` 的反面（有 preset 的是官方，无 preset 的是自定义）；`provider_cache_key` 改拼 protocol+base_url |
| `crates/march-core/src/ui/backend/settings.rs` | 改 | UI 请求/响应 DTO 字段 rename |
| `crates/march-core/src/ui/types/provider.rs` | 改 | 视图模型字段 rename |
| `crates/march-core/src/ui/types/requests.rs` | 改 | UI 请求 DTO 字段 rename |
| `crates/march-core/src/ui/view.rs` | 改 | UI view 组装点 rename |
| `crates/march-core/src/ui/util.rs` | 改 | 相关 helper rename |
| `src/composables/settings/useSettingsModelForm.ts` | 改 | 表单字段 / 校验规则 |
| `src/` 其他 Vue 组件 | 改 | grep `provider_type` 按需改 |
| `easysdd/architecture/provider.md` | 改 | 同步新数据模型、Storage schema 示意 |

### 3.3 实现风险与约束

- **R1：DB 向前兼容**——新版本 March 启动时必须能读旧 DB。migration 加列失败要能重启重跑（`CREATE ... IF NOT EXISTS` 思路的 `ALTER TABLE ... ADD COLUMN IF NOT EXISTS` SQLite 不支持，用"先 PRAGMA table_info 查是否已有列"的现有模式，见 `migrations.rs:62-78`）。
- **R2：legacy `provider_type` 列保留一个版本**——本 feature 不 drop 这列。下一个 provider 相关 feature 才 drop。implement 阶段要把这个约束注释在 migration 函数顶部。
- **R3：未知 preset slug 降级**——`lookup_preset` 返回 `None` 时不 bail，静默视作无 preset 身份（只保留 protocol + override）。确保用户在本机从更新版 March 回退到旧版本时不会丢 provider 条目。
- **R4：UI 视图模型改字段名是破坏性的**——前端必须同一 commit 改完，否则编译失败。implement 阶段推进步骤 4 收尾后，`cargo check` + `tsc` 都应 pass。
- **R5：`normalize_provider_base_url` 签名变化**——调用点（`settings/providers.rs`、`provider/transport.rs`、`ui/provider.rs`）要全部同步改，不能有残留。
- **R6：`should_use_openai_responses_api` 的判据**——旧逻辑是 `provider_type == OpenAi`。新逻辑是 `protocol == OpenAi && vendor_preset_id == Some("openai")`，不能只看 protocol——否则 DeepSeek 这些 OpenAi 协议的厂牌会误走 `/responses` 端点。

### 3.4 推进顺序

按"最小闭环先跑通"推进，每一步后跑 `cargo check` 和已有测试。

1. **新增类型定义**：加 `protocol.rs` / `auth.rs` / `vendor_preset.rs` 三个文件；填好 `VENDOR_PRESETS` 15 条记录；`mod.rs` 导出。此时 `ProviderType` 仍存在，新类型未被消费。**退出信号**：`cargo check` pass；新建一个单元测试 `lookup_preset("deepseek")` 返回 protocol=OpenAi、default_base_url 正确。
2. **DB schema + ProviderRecord 切换**：migration 加列（`protocol` / `vendor_preset_id`）并按映射表回填；`ProviderRecord` 字段改为新集合；`providers.rs` 的 CRUD 改读写新列；旧 `provider_type` 列保留。**退出信号**：新建一个测试 DB（或用 tempfile + in-memory rusqlite）预置一行 `provider_type='deepseek'`，跑 migration 后 `list_providers` 返回 `protocol=OpenAi, vendor_preset_id=Some("deepseek")`。
3. **`RuntimeProviderConfig` + Wire/Transport 切换**：`RuntimeProviderConfig` 字段换；`adapter_for` / `provider_base_url` / `list_model_descriptors` / `should_use_openai_responses_api` / probe 改用 `protocol + vendor_preset_id`。此时 UI 层还用旧 `ProviderType`，但 ProviderRecord → RuntimeProviderConfig 的转换处要做一次内部映射。**退出信号**：`cargo check` pass；`ProviderType` 的用处从 15 处减到仅剩 UI 层 + 映射代码。
4. **UI 层切换**：`ui/provider.rs`、`ui/backend/settings.rs`、`ui/types/*.rs`、`ui/view.rs`、`ui/util.rs` 的 `provider_type` 全部改成 `protocol + vendor_preset_id`；`resolve_model_capabilities` 的 per-vendor 分支迁到 `vendor_preset.rs`；前端 `useSettingsModelForm.ts` 和相关 Vue 组件同步 rename。**退出信号**：`cargo check` pass、`tsc` pass；`grep -r "ProviderType" crates/march-core/src/` 仅命中 `migrations.rs` 里的 legacy 映射。
5. **清理 ProviderType 枚举**：删除 `ProviderType` 定义；migration 里保留 legacy 字符串映射（不依赖枚举）；架构 doc `provider.md` 更新。**退出信号**：`grep -r "ProviderType" crates/march-core/src/` 零命中；`cargo build --release` pass。
6. **回归验证**：手动跑完整链路——从旧 DB 启动 → 看 provider 列表 → 新建一个 DeepSeek provider → 切模型 → 发一轮 chat；另用新 DB 重复一遍。**退出信号**：三条路径（迁移/新建/运行）均无报错，debug log 里的 provider 标识符符合"protocol::vendor_preset_id"新格式。

### 3.5 测试设计

| 功能点 | 测试约束 / 验证方式 | 关键用例骨架 |
|---|---|---|
| VendorPreset 查表 | 单元测试（`vendor_preset.rs` 内 `#[cfg(test)]`） | `lookup_preset("deepseek")` 返回 Some；`lookup_preset("unknown")` 返回 None；所有 15 条记录遍历 `protocol.as_db_value()` 和 `default_base_url` 非空 |
| legacy provider_type 映射 | 单元测试（`migrations.rs` 抽出的 `legacy_provider_type_to_split` 函数） | 15 条 legacy 值每条都有对应映射；未知字符串返回 `Err`；`openai_compat → (OpenAi, None)` 特殊处理 |
| DB migration 端到端 | 集成测试（用 `rusqlite::Connection::open_in_memory()`） | 预置旧 schema + 若干行 → 跑 `initialize_schema` → 检查 `providers` 表含 `protocol` / `vendor_preset_id` 新列且每行值正确 |
| base_url 解析优先级 | 单元测试 | override=Some → 用 override；override=None + preset=Some → 用 preset.default；override=None + preset=None + protocol=OpenAi → 用 protocol fallback；override=None + preset=None + protocol=Anthropic（无 fallback）→ panic or bail |
| adapter_for 选对 WireAdapter | 单元测试 | 三个 protocol 各一条；同时验证 vendor_preset_id 不影响 adapter 选择 |
| `should_use_openai_responses_api` 的 vendor 区分 | 单元测试 | protocol=OpenAi + vendor="openai" + 注入需要 /responses 的 tool → true；protocol=OpenAi + vendor="deepseek" + 注入同 tool → false |
| per-vendor 能力覆盖 | 单元测试 | Cohere preset 的 `default_capabilities.supports_tool_use = Some(false)` 生效；Gemini preset 的 `supports_vision = Some(true)` 生效 |
| 未知 vendor_preset_id 降级 | 单元测试 | `ProviderRecord { vendor_preset_id: Some("removed_preset"), ... }` → 运行时 `provider_base_url` 走 protocol fallback，不 panic |
| 范围守护：`ProviderType` 已删 | CI grep 步骤（或新增一个测试） | `cargo build` 成功即证明；另可写一个测试 `include_str!` 几个关键源文件、断言不含 `ProviderType` |
| 范围守护：前端 `provider_type` 字段已改 | tsc build pass | TypeScript 编译通过即可；不再有 `provider_type: string` 的残留字段 |
| 回归：新建供应商 | 手动端到端（按 scope 不做自动化 UI 测试） | 打开设置 → 新建 DeepSeek → 填 key → 保存 → 出现在列表 |
| 回归：一次 chat | 手动端到端 | 用迁移后的 provider 发一轮对话，确认 WireAdapter 选对、base_url 正确、能收到回复 |

**范围守护（明确不做的反向核对）**：
- UX"能力编辑退居幕后"未落地——搜 `ui/provider.rs` 应仍有 `[编辑能力]` 的 UI 入口逻辑，本 feature 不删。
- OAuth flow 未落地——搜 `AuthMethod::OAuth` 的 match arm 应全部是 `bail!("not yet implemented")`。
- 用户端 preset 变更提示未引入——搜 `src/` 的 settings 组件应无 "provider preset updated" 类提示文案。

## 4. 与项目级架构文档的关系

- **关联 doc**：[easysdd/architecture/provider.md](../../architecture/provider.md)
- **必须更新的节**：
  - "Provider 配置数据模型"章（第 71-157 行）：`ProviderType` 枚举替换为 `Protocol` + `VendorPreset` + `AuthMethod` 三节；`ProviderRecord` 字段同步改。
  - "Storage Schema"章（第 167-232 行）：`providers` 表加两列 `protocol` / `vendor_preset_id`；注明 legacy `provider_type` 列保留一版后 drop。
  - "Provider 配置路径"章（第 236-254 行）：内置 / 预置第三方 / 自定义 三类路径改用"是否有 vendor_preset_id + protocol 是什么"的语言描述。
- **架构总入口 `DESIGN.md`**：不需要改——provider 层的位置和边界没变，只是内部结构细化。
- **更新时机**：推进步骤 5（清理 ProviderType）同一 commit 顺带改 provider.md，不单独开 commit。
