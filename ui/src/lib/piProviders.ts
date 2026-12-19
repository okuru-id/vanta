export type PiProviders = Record<string, { model?: string; thinking?: string }>;

export function isPi(command: string) {
  return /(?:^|[\s/\\'"])pi-acp(?:@[\w.-]+)?(?:\.cmd|\.exe)?(?=[\s'"]|$)/i.test(command);
}

export function piProvider(model?: string) {
  if (!model) return "";
  const slash = model.indexOf("/");
  return slash > 0 ? model.slice(0, slash) : "";
}

export function rememberPiModel(providers: PiProviders = {}, model: string): PiProviders {
  const id = piProvider(model);
  if (!id || model.endsWith("/")) return providers;
  return { ...providers, [id]: { ...providers[id], model: model.slice(id.length + 1) } };
}

export function piThinking(providers: PiProviders | undefined, model?: string) {
  return providers?.[piProvider(model)]?.thinking;
}

export const piApiKeys = new Map([
  ["anthropic", "ANTHROPIC_API_KEY"],
  ["openai", "OPENAI_API_KEY"],
  ["google", "GEMINI_API_KEY"],
  ["openrouter", "OPENROUTER_API_KEY"],
  ["mistral", "MISTRAL_API_KEY"],
  ["groq", "GROQ_API_KEY"],
  ["xai", "XAI_API_KEY"],
  ["deepseek", "DEEPSEEK_API_KEY"],
]);
