import type { PiFetchedModel, PiModelDetails } from "@/lib/piProviders";

export type OpenCodeProviderAuthMode = "profile" | "opencodeAuth" | "none" | "custom";

export type OpenCodeModelDetails = PiModelDetails;
export type OpenCodeFetchedModel = PiFetchedModel;

export interface OpenCodeConfiguredProvider {
  name: string | null;
  npm: string | null;
  baseUrl: string | null;
  models: string[];
  modelDetails?: Record<string, OpenCodeModelDetails>;
  hasApiKey: boolean;
  apiKeyEnv: string | null;
  auth: OpenCodeProviderAuthMode;
}

export interface OpenCodeDiscoveredProvider {
  models: string[];
  authStored: boolean;
  authType: string | null;
}

export interface OpenCodeProviderConfig {
  configPath: string;
  providers: Record<string, OpenCodeConfiguredProvider>;
  discoveredProviders?: Record<string, OpenCodeDiscoveredProvider>;
}

export function openCodeProvider(model?: string) {
  if (!model) return "";
  const slash = model.indexOf("/");
  return slash > 0 ? model.slice(0, slash) : "";
}

export function openCodeDefaultEnvKey(id: string) {
  return `VANTA_OPENCODE_KEY_${id.toUpperCase().replace(/[^A-Z0-9]/g, "_")}`;
}

export function openCodeSdkLabel(npm: string | null) {
  if (npm === "@ai-sdk/openai-compatible") return "OpenAI-compat";
  if (npm === "@ai-sdk/openai") return "OpenAI";
  if (npm === "@ai-sdk/anthropic") return "Anthropic";
  if (npm === "@ai-sdk/google") return "Google";
  return npm || "";
}
