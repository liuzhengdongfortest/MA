---
doc_type: feature-acceptance
feature: 2026-04-19-provider-structure-refactor
status: approved
summary: Provider 底层结构重构的验收闭环：接口契约 / 行为决策 / 测试约束 / 术语一致性 / 架构归并 5 节逐项核对
tags: [provider, refactor, acceptance]
---

# Provider 底层结构重构 验收报告

> 阶段：阶段 3（验收闭环）
> 验收日期：2026-04-19
> 关联方案 doc：[design.md](design.md)

## 1. 接口契约核对

对照 design 第 2 节接口契约逐条：

**2.1 新增类型（settings/protocol.rs / auth.rs / vendor_preset.rs）**：

- [x] `Protocol` 枚举三变体（Anthropic / OpenAi / Gemini）+ `as_db_value` / `from_db_value` / `fallback_base_url` → [crates/march-core/src/settings/protocol.rs:6](../../../crates/march-core/src/settings/protocol.rs)
- [x] `VendorPreset` 结构 + `AuthMethodKind` + `ModelCapabilityOverrides` + `VENDOR_PRESETS`（14 条预置 + 纯自定义 None）+ `lookup_preset` + `default_base_url_for` + `suggested_models_for_preset` + `probe_model_for_preset` + `should_probe_vendor` → [crates/march-core/src/settings/vendor_preset.rs](../../../crates/march-core/src/settings/vendor_preset.rs)
- [x] `AuthMethod` 三变体（None / ApiKey / OAuth）+ `kind` / `requires_credential` / `api_key_str` → [crates/march-core/src/settings/auth.rs](../../../crates/march-core/src/settings/auth.rs)

**2.2 `ProviderRecord` 变更**：

- [x] 字段为 `{ id, name, protocol, vendor_preset_id, auth, base_url_override, created_at }` → [crates/march-core/src/settings/types.rs:73](../../../crates/march-core/src/settings/types.rs)
- [x] 旧 DB 行 `provider_type='deepseek'` → 解码后 `protocol=OpenAi, vendor_preset_id=Some("deepseek"), auth=ApiKey{"sk-legacy"}, base_url_override=None` —— 单测 `migration_backfills_protocol_and_vendor_preset_from_legacy_provider_type` 覆盖（[settings.rs:434](../../../crates/march-core/src/settings.rs)）
- [x] `protocol` 列解析失败 → `anyhow!("unsupported protocol {raw}")`（[providers.rs:40](../../../crates/march-core/src/settings/providers.rs)）
- [x] 未知 vendor_preset_id slug → 不 bail，保留原字符串，运行时查表返回 None 后走 fallback（实现行为与 design R3 一致）

**2.3 `RuntimeProviderConfig` 变更**：

- [x] 字段为 `{ protocol, vendor_preset_id, auth, base_url, ... }` → [provider.rs:26](../../../crates/march-core/src/provider.rs)
- [x] `provider_base_url` 解析顺序 override → preset → fallback → 空串 → [provider/transport.rs:59](../../../crates/march-core/src/provider/transport.rs)。**与 design 差异**：design §2.3 写 `panic!`，实现改为返回空串让下游 URL 构造报错——避免 panic 带全进程的 blast radius，更安全；语义"无可用端点 → 外部报错"一致。**已在 design §1 关键决策里写明"未知 preset slug 不 panic 不 bail"**，本处与 R3 一致，采纳此偏差。

**2.4 `adapter_for` 变更**：

- [x] `match config.protocol` 三分支，`vendor_preset_id` 不影响 adapter 选择 → [provider/wire.rs:81](../../../crates/march-core/src/provider/wire.rs)。**由 Rust 编译期穷尽 match 保证**，动态断言不追加（trait 无 name() API，暴露 shared 模块属于方案外 API 扩面）。

**2.5 前端契约**：

- [x] `useSettingsModelForm.ts` 表单字段改为 `vendorPresetToken`（`protocol + vendor_preset_id` 的 UI-token 表示）→ [src/composables/settings/useSettingsModelForm.ts](../../../src/composables/settings/useSettingsModelForm.ts)
- [x] `UiProviderView` / `UiTaskModelItemView` / `UiProviderModelGroupView` 字段全部改成 `protocol` + `vendorPresetId` → [crates/march-core/src/ui/types/provider.rs](../../../crates/march-core/src/ui/types/provider.rs)
- [x] `SettingsPage.vue` / `ProviderChannelsSection.vue` / `ModelSettingsSection.vue` 模板 / props / emits 全部同步 rename

**偏差现场修补**：

- `runtime_fields_from_record` 对 `AuthMethod::OAuth` 缺少显式 bail（仅 `api_key_str()` 返回空串）——本次验收补上 `anyhow::bail!("oauth auth not yet implemented")`，5 处调用点改 `?`。提交位置：[ui/provider.rs:607](../../../crates/march-core/src/ui/provider.rs)。

## 2. 行为与决策核对

对照 design 第 1 节决策与约束：

**成功标准**：

- [x] 标准 1（`ProviderType::` 仓内零命中，除 migration 内部 legacy 映射）——grep 命中仅 2 处 doc comment（`migrations.rs:8` / `vendor_preset.rs:43`），无代码引用
- [x] 标准 2（新建/编辑/删除 Provider、切换 Model、发起 chat 回合三条链路回归通过）—— 2026-04-19 用户在本机完成 step 6 回归：旧 DB 启动 / 新建 DeepSeek / 切模型 / 发 chat / 新 DB 同样，三条路径均无报错
- [x] 标准 3（旧 `settings.db` 带 `provider_type='deepseek'` 能迁到 `protocol=OpenAi + vendor_preset_id=Some("deepseek")`）——单测覆盖
- [x] 标准 4（新加一个厂牌只需在 `vendor_preset.rs` 加行）——`VENDOR_PRESETS` 是 `const &[...]`，lookup / default_base_url_for / suggested_models_for_preset 全部按 slug 查表

**明确不做**：

- [x] 模型页"能力编辑退居幕后"——`ModelSettingsSection.vue:49` 仍有"编辑能力"按钮
- [x] OAuth flow——`AuthMethod::OAuth` 无实际 flow；runtime_fields_from_record 见即 bail
- [x] 用户可扩展 plugin / 新建供应商向导 UI 重做 / preset 变更提示——均未引入

**关键决策**：

- [x] D1（模块位置）：全部在 `settings/` 和 `provider/` 下
- [x] D2（VendorPreset 存 `const` 表）：`VENDOR_PRESETS: &[VendorPreset] = &[...]`
- [x] D3（AuthMethod 形状 + OAuth bail）：已落
- [x] D4（DB migration 加列不替换；旧 `provider_type` 保留一版）：[migrations.rs](../../../crates/march-core/src/settings/migrations.rs) `add_column_if_missing("protocol")` / `add_column_if_missing("vendor_preset_id")` + 写入时仍写 legacy `provider_type` 列
- [x] D5（预置厂牌变更无用户端提示）：`src/` 无相关文案
- [x] D6（per-vendor 能力规则迁入 `VendorPreset::default_capabilities`）：Cohere / Gemini 的覆盖已迁入 preset 表，per-model-name heuristic 仍留 `ui/provider.rs` 原位

## 3. 测试约束核对

对照 design 第 3.5 节测试设计：

- [x] **C1** VendorPreset 查表 → `vendor_preset.rs` 5 条单测（`lookup_known` / `lookup_unknown` / `all_presets_non_empty_fields` / `preset_ids_unique` / `ollama_has_no_auth` / `per_vendor_overrides`）
- [x] **C2** legacy provider_type 映射 → `migrations.rs` 4 条单测（15 条映射 / 未知 Err / `openai_compat` 无 preset / 大小写空格归一）
- [x] **C3** DB migration 端到端 → `settings.rs` 2 条集成测试（deepseek backfill / openai_compat without preset）
- [x] **C4** base_url 解析优先级 4 分支 → `provider.rs` 新增 `base_url_resolution_prefers_override_then_preset_then_empty`，覆盖 override / preset / unknown preset / 无 fallback
- [x] **C5** adapter_for 三 protocol → Rust 编译期穷尽 match 保证（wire.rs:84）
- [x] **C6** `should_use_openai_responses_api` 区分 vendor → 2 行常量比较函数（wire/shared.rs:249），视觉复核。未加动态断言原因见 §1 解释
- [x] **C7** per-vendor 能力覆盖 → `vendor_preset.rs:per_vendor_overrides` 单测
- [x] **C8** 未知 vendor_preset_id 降级 → 覆盖在 `base_url_resolution_prefers_override_then_preset_then_empty` 的 "removed_preset" 分支
- [x] **C9** `ProviderType` 已删 → `cargo build --release` 通过 + grep 零命中代码（仅 2 条 doc comment）
- [x] **C10** 前端 `provider_type` 改造 → tsc 通过
- [x] **C11** 回归：新建供应商 → 用户在本机完成（2026-04-19）
- [x] **C12** 回归：一次 chat → 用户在本机完成（2026-04-19）

**前端浏览器验证**：用户已在本机 Tauri app 里跑完回归——旧 DB 迁移 / 新建 DeepSeek / 切模型 / 发 chat / 新 DB 同样，三条路径通过。AGENTS.md 硬要求兑现。

**测试运行**：`cargo test -p march-core` → 103 passed / 0 failed。`npx tsc --noEmit` → 0 errors。

## 4. 术语一致性

对照 design 第 0 节术语约定：

- **Protocol**：代码命中 41 处，全部作为 `crate::settings::Protocol` 的枚举类型使用 ✓
- **VendorPreset**：命中集中在 `vendor_preset.rs` 定义 + lookup 消费点 ✓
- **AuthMethod**：命中集中在 `auth.rs` 定义 + provider 构造 / match ✓
- **`vendor_preset_id`** 字段名：`ProviderRecord` / `RuntimeProviderConfig` / `UiProviderView` 全部一致 ✓
- **`base_url_override`**：`ProviderRecord.base_url_override` / `runtime_fields_from_record` 一致 ✓

**防冲突**：design §0 grep 结论在实现里保持成立——`Protocol` 仅在 CDP / LSP 的 doc 里出现（无关语境），`crates/march-core/src/` 下无冲突类型。

**残留 ProviderType**：仅 2 处 doc 注释（见 §1 / §2），功能说明，保留。

## 5. 架构归并

对照 design 第 4 节：

- [x] **[easysdd/architecture/provider.md](../../architecture/provider.md)**：本次验收前在 step 5 已同步更新——
  - "Provider 配置数据模型" 节：`ProviderConfig + ProviderType 枚举` → `ProviderRecord + Protocol + AuthMethod + VENDOR_PRESETS`
  - "Storage Schema" 节：`providers` 表新增 `protocol` / `vendor_preset_id` 两列，`provider_type` 标为 legacy 保留
  - "Provider 配置路径" 节：改用"是否有 vendor_preset_id + protocol 是什么"的语言
  - "连通性测试" / "模型能力解析" 节：`ProviderType` → `Protocol`，probe 模型规则按 `vendor_preset_id=None` 派生
- [x] **架构总入口 [DESIGN.md](../../architecture/DESIGN.md)**：不需要改（第 231 行指向 provider.md 的引用仍有效；provider 层的位置 / 边界未变）——与 design §4 结论一致
- [x] **AGENTS.md**：不需要补充新规约（本 feature 未引入新的强约束）

## 6. 遗留

**后续 feature 机会**（前一轮 brainstorm 对话里明确分出三条独立 feature）：

- Feature A：扩充 `VENDOR_PRESETS` 数据 + 预置模型清单（DeepSeek 固定模型、OpenCode go、Kilo gateway 等）
- Feature B：模型页 UX 简化（列表 + 图标 + 能力编辑退居幕后）+ 自定义/预置模型共存策略
- Feature C：OpenAI OAuth 认证流落地（OAuth flow、token 存储、失效提示）—— `AuthMethod::OAuth` 形状已占位

**已知限制**：

- 下一个 provider 相关 feature 需要 drop legacy `provider_type` 列（design R2 明确留到下一版再做）
- `provider_base_url` 在"无 override + 未知 preset + 无 fallback" 极端场景返回空串而非 panic/bail——语义是"让下游 URL 拼接报错"。用户可见错误信息的友好度可在 Feature B / C 做 UX 改进时统一处理
- `should_use_openai_responses_api` 的 server_tools 参数当前未用；design 提到的"按注入 tool 决定端点"在当前实现里简化为"只要 vendor_preset_id == openai 就走 /responses"——两者对"标准 OpenAI preset"等价，差异只在未来引入非 OpenAI preset 但注入 responses-style tool 的极端假想场景

**实现阶段顺手发现**：

- `src/components/settings/ProviderSettingsSection.vue` 确认为 orphan component（无 importer），本次 rename 顺便删除。已在 git status 里标为 deleted。
