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

export interface PiConfiguredProvider {
  api: string | null;
  baseUrl: string | null;
  models: string[];
  hasApiKey: boolean;
  apiKeyEnv: string | null;
  auth: PiProviderAuthMode;
}

export interface PiProviderConfig {
  agentDir: string;
  providers: Record<string, PiConfiguredProvider>;
}
