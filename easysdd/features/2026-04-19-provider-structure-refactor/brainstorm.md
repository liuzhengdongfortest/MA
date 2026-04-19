---
doc_type: feature-brainstorm
feature: 2026-04-19-provider-structure-refactor
status: confirmed
summary: 把 ProviderType 单一枚举拆成 Protocol × VendorPreset × AuthMethod 三个正交概念，让未来加厂牌/加协议/加认证方式从"动一处要改四处"变成"往数据表里加一行"
tags: [provider, refactor, architecture]
---

# Provider 底层结构重构 Brainstorm

> Stage 0 | 2026-04-19 | 下一步：design

## 想做什么、为什么

出发点是"以后要预置更多厂牌（DeepSeek / OpenCode Go / Kilo Gateway 等）、要接 OpenAI OAuth、要让用户填个 Key 就能用"，但用户明确把**本次主线定为代码结构重构**——目标是"未来加厂牌 / 加协议 / 加认证方式变便宜"，UX 改善留给后续 feature。

聊的过程中关键发现来自读代码：现在的 `ProviderType` 扁平枚举在代码里实际只被消费成两类事——

1. **协议路由判断**（封闭、少、变化慢）：`uses_anthropic_api()` / `uses_gemini_api()` / `uses_openai_responses_api()`，只是为了选 `WireAdapter`。
2. **预置数据查表**（开放、多、持续新增）：`default_base_url()` / `requires_api_key()` / `base_url_required()` / 默认能力值（`supports_vision`/`supports_tool_use`）/ DB 字符串编码。

一个枚举同时扛这两件不同性质的事，就是"加一个厂牌要同时动代码路由 + 数据 + DB migration"这种别扭感的根源。结论：把变化轴拆开，路由用闭枚举、厂牌目录用数据表、认证单独抽。

## 考虑过的方向

### 方向 A：两维分离（Protocol × VendorPreset × AuthMethod）
- `Protocol` 闭枚举（Anthropic / OpenAi / Gemini），一一对应 `WireAdapter`
- `VendorPreset` 静态数据表（不是枚举），条目 `{ id, display_name, protocol, default_base_url, auth_method, preset_models, icon }`
- `AuthMethod` 枚举：`ApiKey / OAuth { ... } / None`
- `ProviderConfig` 持久化 `{ protocol, vendor_preset_id: Option<String>, auth, base_url_override }`
- 价值：加新厂牌 = 数据表加一行零代码改动；加 OAuth = 扩 `AuthMethod` 一次全厂牌通用
- 代价：DB migration 一次（大改）
- **结论：选定**（完整版，含 D2——`vendor_preset_id` 作为一级字段长期持久化，而非一次性 UX 糖）

### 方向 B：轻分离（只拆 Protocol）
- 只拆 `Protocol` 出来，其他继续留在扁平枚举里（改名 `VendorKind`），认证暂不动
- 价值：改动小、风险低
- 结论：否决——"未来加东西要轻松"的目标只能兑现一半，加厂牌仍是代码改动，OAuth 到来时还要再做一次迁移

### 方向 C：Trait 注册表（plugin 式）
- 每个 provider 实现 `trait ProviderPlugin`，启动时往 registry 注册
- 结论：否决——典型过度抽象。当前变化轴只有 vendor/auth 两维，data table 已经够用；trait 带来类型擦除、动态分发、注册顺序依赖等额外复杂度。未来如果真要支持"用户自定义 plugin"再考虑

### 反直觉候选 D：后端只认协议，厂牌纯前端
- 后端 `ProviderConfig` 只存 `{ protocol, auth, base_url }`；厂牌只是前端新建向导的 JSON 模板
- 价值：后端极简，厂牌列表更新不需发后端版本
- 结论：否决——信息被丢掉后，未来想给预置厂牌做定制化（比如 DeepSeek 的 reasoning 特殊处理）没地方挂

### 子决策：D1 vs D2（厂牌对已建 provider 是模板还是身份）
- D1：厂牌仅在新建时作模板填充，建完 `ProviderConfig` 里不留厂牌信息
- D2：`vendor_preset_id` 一起存进 `ProviderConfig`，长期绑定
- 结论：选 D2——让"预置厂牌"成为系统里的一级概念，支撑 UI 图标展示、未来厂牌特定逻辑、预置 base_url 变更时的同步提示

## 选定方向与遗留问题

**方向 A 完整版 + D2**：后端把 `ProviderType` 拆成 `Protocol` 闭枚举 + `VendorPreset` 静态数据表 + `AuthMethod` 枚举三个正交概念。`ProviderConfig` 持久化 `{ protocol, vendor_preset_id: Option<String>, auth, base_url_override }`。运行时路由只看 `protocol` 选 `WireAdapter`；代码中其余按 `provider_type` 分支的位置改成查 `VendorPreset` 表或 `AuthMethod`。

### 明显不做（scope 边界）
- **模型页"能力编辑退居幕后" / 预置厂牌一键释放全部模型**——这是独立的 UX 动作，混进结构重构会把 scope 炸开，单独开 feature
- **OAuth 的具体实现流程**（回调、刷新、token 存储）——只定义 `AuthMethod::OAuth { ... }` 骨架留接口，不接第一个实际 OAuth 厂牌
- **用户可扩展 plugin**（方向 C 的事）
- **新建供应商向导 UI 重做**——只保证现有 UI 继续工作，样式改版另开

### 遗留给 design 的问题
1. **DB migration 策略**：现有 `providers.provider_type` 列存着 `"deepseek"` / `"fireworks"` 等字符串，要按映射表拆成新的 `protocol` + `vendor_preset_id` 两列。旧值怎么映射、migration 失败怎么回滚、`OpenAiCompat` 这种无厂牌归属的值怎么处理
2. **`VendorPreset` 数据存放形式**：Rust 里 `const &[VendorPreset]` vs 独立 `vendors.toml` 打包进 binary——前者改起来直接，后者未来支持热更新 / 用户自定义更顺
3. **`AuthMethod` 的初版形状**：只定义 `ApiKey / None` 两变体给 `OAuth` 留占位，还是一次性把 `OAuth { ... }` 的字段（token / refresh_token / expires_at / client_id 等）都想清楚
4. **默认能力值归属**：`ui/provider.rs:491-546` 现在有按 `provider_type` 给 `supports_vision` / `supports_tool_use` 等默认值的逻辑，要不要统一挪进 `VendorPreset` 表的 `preset_models` 字段里
5. **预置厂牌变更的同步语义**：后续 March 更新时 `VendorPreset` 表里某个厂牌的 `default_base_url` 变了，用户那条 `ProviderConfig` 要不要跟着变 / 怎么提示用户

### 扫描发现（供 design 参考）
- `ProviderType` 定义在 [crates/march-core/src/settings/types.rs:27-102](crates/march-core/src/settings/types.rs:27)，映射 `as_db_value` / `default_base_url` / `base_url_required` / `requires_api_key` / `uses_*_api` 等方法
- 协议路由分支集中在 [crates/march-core/src/provider/wire.rs:84](crates/march-core/src/provider/wire.rs:84) 和 [crates/march-core/src/provider/transport.rs:17-73](crates/march-core/src/provider/transport.rs:17)
- 按 provider_type 给默认能力值的逻辑在 [crates/march-core/src/ui/provider.rs:491-546](crates/march-core/src/ui/provider.rs:491)
- DB 读写入口在 [crates/march-core/src/settings/providers.rs](crates/march-core/src/settings/providers.rs)，migration 起点要在这里加
- 架构文档 [easysdd/architecture/provider.md](easysdd/architecture/provider.md) 当前描述是"单一 `ProviderType` 扛两层语义"，design 阶段需要同步更新这份文档
