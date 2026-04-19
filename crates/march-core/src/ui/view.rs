use std::path::PathBuf;

use indexmap::IndexMap;

use crate::agent::{AgentSession, AgentToolStatus, DebugRound, DebugToolCall};
use crate::agents::{AgentProfile, AgentProfileSource, MARCH_AGENT_NAME};
use crate::context::{
    ContentBlock, ContextPressure, FileSnapshot, Hint, ModifiedBy, SystemStatus, ToolSummary,
    join_text_blocks,
};
use crate::memory::{MemoryIndexEntry, MemoryRecord, MemoryScope};
use crate::paths::clean_path;
use crate::provider::format_provider_response_for_debug;
use crate::settings::{
    ProviderModelRecord, ProviderRecord, ProviderSettingsSnapshot, ServerToolConfig,
};
use crate::storage::{
    PersistedAssistantMessage, PersistedAssistantMessageState, PersistedAssistantTimelineEntry,
    PersistedOpenFile, PersistedTask, PersistedTaskTimelineEntry, PersistedToolCallState,
    PersistedTurn, PersistedTurnState, PersistedUserMessage, TaskRecord,
};

use super::util::{mask_api_key, pretty_json_or_original, system_time_to_unix};
use super::{
    UiAgentProfileView, UiAgentToolStatus, UiAssistantMessageView, UiAssistantTimelineEntryView,
    UiContextPressureView, UiContextUsageSectionView, UiContextUsageView, UiDebugRoundView,
    UiDebugToolCallView, UiDebugTraceView, UiFileSnapshotView, UiHintView, UiImageAttachmentView,
    UiMemoryDetailView, UiMemoryEntryView, UiModelCapabilitiesView, UiModifiedByView, UiNoteView,
    UiOpenFileView, UiProviderModelView, UiProviderSettingsView, UiProviderView, UiRuntimeSnapshot,
    UiServerToolView, UiShellView, UiSkillView, UiSystemStatusView, UiTaskSnapshot, UiTaskSummary,
    UiTaskTimelineEntry, UiTimelineTurnView, UiToolSummaryView, UiUserMessageView,
};

impl UiTaskSnapshot {
    pub fn from_persisted(task: PersistedTask) -> Self {
        let PersistedTask {
            task,
            active_agent,
            timeline,
            notes,
            open_files,
            hints,
            ..
        } = task;
        let last_seq = task.last_event_seq;

        Self {
            task: UiTaskSummary::from(task),
            active_agent,
            last_seq,
            timeline: timeline
                .into_iter()
                .map(UiTaskTimelineEntry::from)
                .collect(),
            notes: notes
                .into_iter()
                .map(|note| UiNoteView {
                    scope: note.scope,
                    id: note.id,
                    content: note.entry.content,
                })
                .collect(),
            open_files: open_files.into_iter().map(UiOpenFileView::from).collect(),
            hints: hints.into_iter().map(UiHintView::from).collect(),
            system_status: UiSystemStatusView {
                locked_files: Vec::new(),
                context_pressure: None,
            },
            runtime: None,
            debug_trace: None,
        }
    }

    pub fn with_agent_display_names(mut self, session: &AgentSession) -> Self {
        for entry in &mut self.timeline {
            if let UiTaskTimelineEntry::Turn(turn) = entry {
                turn.agent_display_name = session.display_name_for_agent(&turn.agent_id);
            }
        }
        self
    }

    pub fn with_runtime(mut self, runtime: &UiRuntimeSnapshot) -> Self {
        let runtime_snapshot_map = runtime
            .open_files
            .iter()
            .map(|snapshot| (snapshot.path().to_path_buf(), snapshot.clone()))
            .collect::<IndexMap<_, _>>();

        for open_file in &mut self.open_files {
            if let Some(snapshot) = runtime_snapshot_map.get(&open_file.path) {
                open_file.snapshot = Some(snapshot.clone());
            }
        }

        self.system_status = runtime.system_status.clone();
        self.runtime = Some(runtime.clone());
        self
    }

    pub fn with_debug_trace(mut self, debug_trace: UiDebugTraceView) -> Self {
        self.debug_trace = Some(debug_trace);
        self
    }
}

impl UiProviderSettingsView {
    pub fn from_snapshot(database_path: PathBuf, snapshot: ProviderSettingsSnapshot) -> Self {
        let default_model = snapshot
            .default_model_config_id
            .and_then(|id| snapshot.model_configs.iter().find(|model| model.id == id))
            .map(|model| model.model_id.clone());
        let model_configs = snapshot.model_configs;
        Self {
            database_path: clean_path(database_path),
            providers: snapshot
                .providers
                .into_iter()
                .map(|provider| UiProviderView::from_record(provider, &model_configs))
                .collect(),
            agents: snapshot
                .agent_profiles
                .into_iter()
                .map(UiAgentProfileView::from)
                .collect(),
            default_model_config_id: snapshot.default_model_config_id,
            default_model,
        }
    }
}

impl From<crate::settings::AgentProfileRecord> for UiAgentProfileView {
    fn from(profile: crate::settings::AgentProfileRecord) -> Self {
        Self {
            id: Some(profile.id),
            name: profile.name,
            display_name: profile.display_name,
            description: profile.description,
            system_prompt: profile.system_prompt,
            avatar_color: profile.avatar_color,
            provider_id: profile.provider_id,
            model_id: profile.model_id,
            is_built_in: false,
            source: "user".to_string(),
        }
    }
}

impl From<&AgentProfile> for UiAgentProfileView {
    fn from(profile: &AgentProfile) -> Self {
        Self {
            id: None,
            name: profile.name.clone(),
            display_name: profile.display_name.clone(),
            description: profile.description.clone(),
            system_prompt: profile.system_prompt.clone(),
            avatar_color: profile.avatar_color.clone(),
            provider_id: profile.provider_id,
            model_id: profile.model_id.clone(),
            is_built_in: profile.name == MARCH_AGENT_NAME,
            source: match profile.source {
                AgentProfileSource::BuiltIn => "built_in",
                AgentProfileSource::User => "user",
                AgentProfileSource::Project => "project",
            }
            .to_string(),
        }
    }
}

impl UiRuntimeSnapshot {
    pub fn new(
        working_directory: PathBuf,
        available_shells: Vec<UiShellView>,
        open_files: Vec<UiFileSnapshotView>,
        skills: Vec<UiSkillView>,
        memories: Vec<UiMemoryEntryView>,
        memory_warnings: Vec<String>,
        system_status: UiSystemStatusView,
        context_usage: UiContextUsageView,
    ) -> Self {
        Self {
            working_directory,
            available_shells,
            open_files,
            skills,
            memories,
            memory_warnings,
            system_status,
            context_usage,
        }
    }

    pub fn from_session(session: &AgentSession, context_budget_tokens: usize) -> Self {
        session.ui_runtime_snapshot(context_budget_tokens)
    }
}

impl UiDebugTraceView {
    pub fn from_rounds(rounds: &[DebugRound]) -> Self {
        Self {
            rounds: rounds.iter().cloned().map(UiDebugRoundView::from).collect(),
        }
    }
}

impl UiTaskSummary {
    pub fn from_task(task: TaskRecord) -> Self {
        task.into()
    }
}

impl UiProviderView {
    fn from_record(provider: ProviderRecord, provider_models: &[ProviderModelRecord]) -> Self {
        Self {
            id: provider.id,
            name: provider.name,
            protocol: provider.protocol.as_db_value().to_string(),
            vendor_preset_id: provider.vendor_preset_id.clone(),
            base_url: provider.base_url_override.clone(),
            api_key: provider.auth.api_key_str().to_string(),
            api_key_hint: mask_api_key(provider.auth.api_key_str()),
            created_at: system_time_to_unix(provider.created_at),
            models: provider_models
                .iter()
                .filter(|model| model.provider_id == provider.id)
                .cloned()
                .map(UiProviderModelView::from)
                .collect(),
        }
    }
}

impl From<ProviderModelRecord> for UiProviderModelView {
    fn from(model: ProviderModelRecord) -> Self {
        Self {
            id: model.id,
            provider_id: model.provider_id,
            model_id: model.model_id,
            display_name: model.display_name,
            probed_at: model.probed_at,
            capabilities: UiModelCapabilitiesView {
                context_window: model.context_window,
                max_output_tokens: model.max_output_tokens,
                supports_tool_use: model.supports_tool_use,
                supports_vision: model.supports_vision,
                supports_audio: model.supports_audio,
                supports_pdf: model.supports_pdf,
                server_tools: model
                    .server_tools
                    .into_iter()
                    .map(UiServerToolView::from)
                    .collect(),
            },
        }
    }
}

impl From<ServerToolConfig> for UiServerToolView {
    fn from(tool: ServerToolConfig) -> Self {
        Self {
            capability: tool.capability.as_db_value().to_string(),
            format: tool.format.as_db_value().to_string(),
        }
    }
}

impl From<TaskRecord> for UiTaskSummary {
    fn from(task: TaskRecord) -> Self {
        Self {
            id: task.id,
            name: task.name,
            title_source: task.title_source.as_db_value().to_string(),
            title_locked: task.title_locked,
            working_directory: clean_path(task.working_directory),
            selected_model: task.selected_model,
            model_temperature: task.model_temperature,
            model_top_p: task.model_top_p,
            model_presence_penalty: task.model_presence_penalty,
            model_frequency_penalty: task.model_frequency_penalty,
            model_max_output_tokens: task.model_max_output_tokens,
            created_at: system_time_to_unix(task.created_at),
            last_active: system_time_to_unix(task.last_active),
        }
    }
}

impl From<PersistedTaskTimelineEntry> for UiTaskTimelineEntry {
    fn from(entry: PersistedTaskTimelineEntry) -> Self {
        match entry {
            PersistedTaskTimelineEntry::UserMessage(message) => {
                UiTaskTimelineEntry::UserMessage(UiUserMessageView::from(message))
            }
            PersistedTaskTimelineEntry::Turn(turn) => {
                UiTaskTimelineEntry::Turn(UiTimelineTurnView::from(turn))
            }
        }
    }
}

impl From<PersistedUserMessage> for UiUserMessageView {
    fn from(message: PersistedUserMessage) -> Self {
        Self {
            user_message_id: message.user_message_id,
            content: join_text_blocks(&message.content),
            images: message
                .content
                .iter()
                .enumerate()
                .filter_map(|(index, block)| image_attachment_from_content_block(block, index))
                .collect(),
            mentions: message.mentions,
            replies: message
                .replies
                .into_iter()
                .map(|reply| match reply {
                    crate::storage::PersistedReplyRef::Turn { id } => {
                        super::UiReplyRef::Turn { id }
                    }
                    crate::storage::PersistedReplyRef::UserMessage { id } => {
                        super::UiReplyRef::UserMessage { id }
                    }
                })
                .collect(),
            timestamp: system_time_to_unix(message.timestamp),
        }
    }
}

impl From<PersistedTurn> for UiTimelineTurnView {
    fn from(turn: PersistedTurn) -> Self {
        Self {
            turn_id: turn.turn_id,
            agent_id: turn.agent_id,
            agent_display_name: String::new(),
            trigger: match turn.trigger {
                crate::storage::PersistedTurnTrigger::User { id } => {
                    super::UiTurnTrigger::User { id }
                }
                crate::storage::PersistedTurnTrigger::Turn { id } => {
                    super::UiTurnTrigger::Turn { id }
                }
            },
            state: match turn.state {
                PersistedTurnState::Streaming => "streaming",
                PersistedTurnState::Done => "done",
                PersistedTurnState::Failed => "failed",
                PersistedTurnState::Cancelled => "cancelled",
            }
            .to_string(),
            error_message: turn.error_message,
            timestamp: system_time_to_unix(turn.timestamp),
            messages: turn
                .messages
                .into_iter()
                .map(UiAssistantMessageView::from)
                .collect(),
        }
    }
}

impl From<PersistedAssistantMessage> for UiAssistantMessageView {
    fn from(message: PersistedAssistantMessage) -> Self {
        Self {
            message_id: message.message_id,
            turn_id: message.turn_id,
            state: match message.state {
                PersistedAssistantMessageState::Streaming => "streaming",
                PersistedAssistantMessageState::Done => "done",
            }
            .to_string(),
            reasoning: message.reasoning,
            timeline: message
                .timeline
                .into_iter()
                .map(UiAssistantTimelineEntryView::from)
                .collect(),
        }
    }
}

impl From<PersistedAssistantTimelineEntry> for UiAssistantTimelineEntryView {
    fn from(entry: PersistedAssistantTimelineEntry) -> Self {
        match entry {
            PersistedAssistantTimelineEntry::Text { text } => Self::Text { text },
            PersistedAssistantTimelineEntry::Tool {
                tool_call_id,
                tool_name,
                arguments,
                status,
                preview,
                duration_ms,
            } => Self::Tool {
                tool_call_id,
                tool_name,
                arguments,
                status: match status {
                    PersistedToolCallState::Running => "running",
                    PersistedToolCallState::Ok => "ok",
                    PersistedToolCallState::Error => "error",
                }
                .to_string(),
                preview,
                duration_ms,
            },
        }
    }
}

fn image_attachment_from_content_block(
    block: &ContentBlock,
    index: usize,
) -> Option<UiImageAttachmentView> {
    let ContentBlock::Image {
        media_type,
        data_base64,
        source_path,
        name,
    } = block
    else {
        return None;
    };

    let display_name = name.clone().or_else(|| {
        source_path.as_ref().and_then(|path| {
            path.file_name()
                .map(|value| value.to_string_lossy().into_owned())
        })
    });
    let normalized_source_path = source_path.clone().map(clean_path);
    Some(UiImageAttachmentView {
        id: normalized_source_path
            .as_ref()
            .map(|path| format!("{}:{index}", path.display()))
            .unwrap_or_else(|| format!("inline-image-{index}")),
        name: display_name.unwrap_or_else(|| format!("image-{index}")),
        media_type: media_type.clone(),
        data_url: format!("data:{};base64,{}", media_type, data_base64),
        source_path: normalized_source_path,
    })
}

impl From<ToolSummary> for UiToolSummaryView {
    fn from(summary: ToolSummary) -> Self {
        Self {
            name: summary.name,
            summary: summary.summary,
        }
    }
}

impl From<Hint> for UiHintView {
    fn from(hint: Hint) -> Self {
        Self {
            content: hint.content,
            expires_at: hint.expires_at.map(system_time_to_unix),
            turns_remaining: hint.turns_remaining,
        }
    }
}

impl From<DebugRound> for UiDebugRoundView {
    fn from(round: DebugRound) -> Self {
        Self {
            iteration: round.iteration,
            context_preview: round.context_preview,
            provider_request_json: pretty_json_or_original(&round.provider_request_json),
            provider_response_json: format_provider_response_for_debug(
                &round.provider_raw_response,
            ),
            provider_response_raw: pretty_json_or_original(&round.provider_raw_response),
            tool_calls: round
                .tool_calls
                .into_iter()
                .map(UiDebugToolCallView::from)
                .collect(),
            tool_results: round.tool_results,
        }
    }
}

impl From<DebugToolCall> for UiDebugToolCallView {
    fn from(tool_call: DebugToolCall) -> Self {
        Self {
            id: tool_call.id,
            name: tool_call.name,
            arguments_json: tool_call.arguments_json,
        }
    }
}

impl From<PersistedOpenFile> for UiOpenFileView {
    fn from(open_file: PersistedOpenFile) -> Self {
        Self {
            scope: open_file.scope,
            path: clean_path(open_file.path),
            locked: open_file.locked,
            snapshot: None,
        }
    }
}

impl From<FileSnapshot> for UiFileSnapshotView {
    fn from(snapshot: FileSnapshot) -> Self {
        match snapshot {
            FileSnapshot::Available {
                path,
                content,
                last_modified,
                last_modified_by,
            } => Self::Available {
                path: clean_path(path),
                content,
                last_modified_at: system_time_to_unix(last_modified),
                modified_by: last_modified_by.into(),
            },
            FileSnapshot::Deleted {
                path,
                last_seen_at,
                last_modified_by,
            } => Self::Deleted {
                path: clean_path(path),
                last_seen_at: system_time_to_unix(last_seen_at),
                modified_by: last_modified_by.into(),
            },
            FileSnapshot::Moved {
                path,
                new_path,
                last_seen_at,
                last_modified_by,
            } => Self::Moved {
                path: clean_path(path),
                new_path: clean_path(new_path),
                last_seen_at: system_time_to_unix(last_seen_at),
                modified_by: last_modified_by.into(),
            },
        }
    }
}

impl From<ModifiedBy> for UiModifiedByView {
    fn from(value: ModifiedBy) -> Self {
        match value {
            ModifiedBy::Agent => Self::Agent,
            ModifiedBy::User => Self::User,
            ModifiedBy::External => Self::External,
            ModifiedBy::Unknown => Self::Unknown,
        }
    }
}

impl From<ContextPressure> for UiContextPressureView {
    fn from(value: ContextPressure) -> Self {
        Self {
            used_percent: value.used_percent,
            message: value.message,
        }
    }
}

impl UiSystemStatusView {
    pub fn from_system_status(status: SystemStatus) -> Self {
        Self {
            locked_files: status.locked_files.into_iter().map(clean_path).collect(),
            context_pressure: status.context_pressure.map(Into::into),
        }
    }
}

impl UiContextUsageView {
    pub fn new(
        used_tokens: usize,
        budget_tokens: usize,
        sections: Vec<UiContextUsageSectionView>,
    ) -> Self {
        let used_percent = if budget_tokens == 0 {
            0
        } else {
            (((used_tokens as f64 / budget_tokens as f64) * 100.0).round()).clamp(0.0, 100.0) as u8
        };

        Self {
            used_tokens,
            budget_tokens,
            used_percent,
            sections,
        }
    }
}

impl UiContextUsageSectionView {
    pub fn new(name: impl Into<String>, tokens: usize) -> Self {
        Self {
            name: name.into(),
            tokens,
        }
    }
}

impl From<MemoryIndexEntry> for UiMemoryEntryView {
    fn from(value: MemoryIndexEntry) -> Self {
        Self {
            id: value.id,
            memory_type: value.memory_type,
            topic: value.topic,
            title: value.title,
            level: match value.level {
                crate::memory::MemoryLevel::Project => "project",
                crate::memory::MemoryLevel::Global => "global",
            }
            .to_string(),
        }
    }
}

impl From<MemoryRecord> for UiMemoryDetailView {
    fn from(value: MemoryRecord) -> Self {
        Self {
            id: value.prefixed_id(),
            memory_type: value.memory_type,
            topic: value.topic,
            title: value.title,
            content: value.content,
            tags: value.tags,
            scope: match value.scope {
                MemoryScope::Shared => "shared".to_string(),
                MemoryScope::Agent(name) => name,
            },
            level: match value.level {
                crate::memory::MemoryLevel::Project => "project",
                crate::memory::MemoryLevel::Global => "global",
            }
            .to_string(),
            access_count: value.access_count,
            skip_count: value.skip_count,
            updated_at: system_time_to_unix(value.updated_at),
        }
    }
}

impl From<AgentToolStatus> for UiAgentToolStatus {
    fn from(value: AgentToolStatus) -> Self {
        match value {
            AgentToolStatus::Success => Self::Success,
            AgentToolStatus::Error => Self::Error,
        }
    }
}
