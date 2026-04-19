import type { TaskModelSelectorView } from '@/data/mock';

export type FlatModelItem = {
  modelConfigId: number;
  providerId: number;
  providerName: string;
  protocol: string;
  vendorPresetId: string | null;
  displayName: string;
  modelId: string;
};

export type CachedTaskModelSelector = {
  currentModelConfigId?: number | null;
  currentModel: string;
  currentTemperature?: number | null;
  currentTopP?: number | null;
  currentPresencePenalty?: number | null;
  currentFrequencyPenalty?: number | null;
  currentMaxOutputTokens?: number | null;
  currentModelDefaultMaxOutputTokens?: number | null;
  models: FlatModelItem[];
};

export const taskModelSelectorCache = new Map<number, CachedTaskModelSelector>();

export function buildCachedTaskModelSelector(response: TaskModelSelectorView): CachedTaskModelSelector {
  return {
    currentModelConfigId: response.currentModelConfigId ?? null,
    currentModel: response.currentModel,
    currentTemperature: response.currentTemperature ?? null,
    currentTopP: response.currentTopP ?? null,
    currentPresencePenalty: response.currentPresencePenalty ?? null,
    currentFrequencyPenalty: response.currentFrequencyPenalty ?? null,
    currentMaxOutputTokens: response.currentMaxOutputTokens ?? null,
    currentModelDefaultMaxOutputTokens: response.currentModelCapabilities.maxOutputTokens ?? null,
    models: response.models.map((model) => ({
      modelConfigId: model.modelConfigId,
      providerId: model.providerId,
      providerName: model.providerName,
      protocol: model.protocol,
      vendorPresetId: model.vendorPresetId ?? null,
      displayName: model.displayName,
      modelId: model.modelId,
    })),
  };
}

/** 从 (protocol, vendorPresetId) 推出用于展示的厂牌标签。
 *  vendorPresetId 不为空时优先用 preset 名；否则退化为 protocol 名（如 openai 兼容）。 */
export function vendorDisplayLabel(protocol: string, vendorPresetId: string | null | undefined) {
  const presetLabels: Record<string, string> = {
    anthropic: 'Anthropic',
    openai: 'OpenAI',
    gemini: 'Gemini',
    ollama: 'Ollama',
    deepseek: 'DeepSeek',
    fireworks: 'Fireworks',
    together: 'Together',
    groq: 'Groq',
    mimo: 'Mimo',
    nebius: 'Nebius',
    xai: 'xAI',
    zai: 'ZAI',
    bigmodel: 'BigModel',
    cohere: 'Cohere',
  };
  if (vendorPresetId && presetLabels[vendorPresetId]) return presetLabels[vendorPresetId];
  if (vendorPresetId) return vendorPresetId;
  if (protocol === 'anthropic') return 'Anthropic';
  if (protocol === 'gemini') return 'Gemini';
  return 'OpenAI 兼容';
}

export function normalizePath(path?: string) {
  if (!path) {
    return '';
  }

  const normalized = path.replaceAll('\\', '/');
  if (normalized.startsWith('//?/UNC/')) {
    return `//${normalized.slice('//?/UNC/'.length)}`;
  }
  if (normalized.startsWith('//?/')) {
    return normalized.slice('//?/'.length);
  }
  return normalized;
}

export function parseOptionalNumber(value: string | number | null | undefined) {
  if (value == null) {
    return null;
  }
  const normalized = typeof value === 'string' ? value.trim() : String(value);
  if (!normalized) {
    return null;
  }
  const parsed = Number(normalized);
  return Number.isFinite(parsed) ? parsed : null;
}

export function parseOptionalInteger(value: string | number | null | undefined) {
  if (value == null) {
    return null;
  }
  const normalized = typeof value === 'string' ? value.trim() : String(value);
  if (!normalized) {
    return null;
  }
  const parsed = Number(normalized);
  return Number.isInteger(parsed) ? parsed : null;
}
