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

export type PiProviderAuthMode = "profile" | "piLogin" | "none" | "custom";

export interface PiModelDetails {
  name?: string;
  contextWindow?: number;
  maxTokens?: number;
  reasoning?: boolean;
  input?: string[];
}

export interface PiFetchedModel extends PiModelDetails {
  id: string;
}

export interface PiConfiguredProvider {
  api: string | null;
  baseUrl: string | null;
  models: string[];
  modelDetails?: Record<string, PiModelDetails>;
  hasApiKey: boolean;
  apiKeyEnv: string | null;
  auth: PiProviderAuthMode;
}

export interface PiProviderConfig {
  agentDir: string;
  providers: Record<string, PiConfiguredProvider>;
}

export function formatPiContextWindow(tokens?: number): string {
  if (!tokens || tokens <= 0) return "";
  if (tokens >= 1_000_000) {
    const millions = tokens / 1_000_000;
    const rounded = Math.round(millions * 10) / 10;
    return `${rounded % 1 === 0 ? Math.trunc(rounded) : rounded}M`;
  }
  if (tokens >= 1_000) {
    return `${Math.round(tokens / 1_000)}K`;
  }
  return String(tokens);
}
