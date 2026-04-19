export const vendorPresetOptions = [
  { value: 'openai_compat', label: 'OpenAI-compatible' },
  { value: 'openai', label: 'OpenAI' },
  { value: 'anthropic', label: 'Anthropic' },
  { value: 'gemini', label: 'Gemini' },
  { value: 'fireworks', label: 'Fireworks' },
  { value: 'together', label: 'Together' },
  { value: 'groq', label: 'Groq' },
  { value: 'mimo', label: 'Mimo' },
  { value: 'nebius', label: 'Nebius' },
  { value: 'xai', label: 'xAI' },
  { value: 'deepseek', label: 'DeepSeek' },
  { value: 'zai', label: 'ZAI' },
  { value: 'bigmodel', label: 'BigModel' },
  { value: 'cohere', label: 'Cohere' },
  { value: 'ollama', label: 'Ollama' },
] as const;

export const serverToolDefinitions = [
  {
    capability: 'web_search',
    label: 'Web Search',
    formats: ['anthropic', 'openai_responses', 'openai_chat_completions', 'gemini'],
  },
  {
    capability: 'code_execution',
    label: 'Code Execution',
    formats: ['anthropic', 'openai_responses', 'openai_chat_completions', 'gemini'],
  },
  { capability: 'file_search', label: 'File Search', formats: ['openai_responses'] },
] as const;

export const serverToolFormatLabels: Record<string, string> = {
  anthropic: 'Anthropic',
  openai_responses: 'OpenAI / Responses',
  openai_chat_completions: 'OpenAI-compatible / Chat Completions',
  gemini: 'Gemini',
};

/** UI token <-> (protocol, vendorPresetId) 互转。token 形式沿用旧 providerType 值域，
 *  'openai_compat' 代表纯自定义（vendorPresetId=null），其他值等于 vendorPresetId 本身。 */
const tokenToProtocol: Record<string, string> = {
  openai_compat: 'openai',
  openai: 'openai',
  anthropic: 'anthropic',
  gemini: 'gemini',
  fireworks: 'openai',
  together: 'openai',
  groq: 'openai',
  mimo: 'openai',
  nebius: 'openai',
  xai: 'openai',
  deepseek: 'openai',
  zai: 'openai',
  bigmodel: 'openai',
  cohere: 'openai',
  ollama: 'openai',
};

export function vendorPresetLabel(token: string) {
  return vendorPresetOptions.find((option) => option.value === token)?.label ?? token;
}

export function vendorTokenFromView(
  protocol: string | null | undefined,
  vendorPresetId: string | null | undefined,
): string {
  if (vendorPresetId) return vendorPresetId;
  if (protocol === 'anthropic') return 'anthropic';
  if (protocol === 'gemini') return 'gemini';
  return 'openai_compat';
}

export function protocolForToken(token: string): string {
  return tokenToProtocol[token] ?? 'openai';
}

export function vendorPresetIdForToken(token: string): string | null {
  return token === 'openai_compat' ? null : token;
}
