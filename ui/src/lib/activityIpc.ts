import { core } from "@tauri-apps/api";
import type { InvokeArgs, InvokeOptions } from "@tauri-apps/api/core";

export const { Channel } = core;

export type LogLevel = "info" | "warning" | "error" | "anomaly";
export interface ActivityLogRow {
  id: number;
  time: number;
  level: LogLevel;
  source: string;
  action: string;
  detail: string;
  profileId: string;
  count: number;
}

export interface ConnectionLogLine {
  time: number;
  id: string;
  kind: string;
  line: string;
}

type UiEvent = "menu" | "snippet" | "exception" | "unhandled_rejection" | "vue_error" | "asset_error" | "ipc";

const background = new Set([
  "main_ready", "sleep_main", "resource_usage", "statuses", "ts_status", "ts_accounts", "nb_status", "nb_profiles",
  "shell_cwd", "ssh_has_password", "ssh_read", "ssh_write", "ssh_resize", "ssh_wait",
  "list_profiles", "saved_secret", "kv_get", "kv_load_settings", "chat_history_load", "chat_history_page", "chat_history_detail", "chat_history_save",
  "master_status", "global_file_index", "task_list", "task_list_all", "task_footer", "orchestrator_list", "agent_quota", "claude_usage",
  "agent_version", "command_available", "agent_auth_status", "agent_git", "agent_skills", "agent_project_icon",
  "pet_sheet", "pets_list", "mono_fonts", "tunnel_stats", "resolve_host", "check_update",
  "required_apps", "proxy_exit_status", "proxy_browser_available", "proxy_browsers", "autostart_enabled",
  "video_status", "video_results", "video_convert", "video_speak", "video_music", "video_render_frames",
  "browser_tool_result", "agent_browser_available", "agent_browser_set_bounds", "agent_browser_drain_events", "agent_browser_set_pick",
]);
const localActions = new Set([
  "kv_set", "save_profile", "delete_profile", "task_add", "task_update", "task_delete",
  "write_local_text", "chat_history_save", "orchestrator_save", "orchestrator_delete",
]);

const browserWindow = new URLSearchParams(location.search).has("browser-window");

export function reportActivity(event: UiEvent, fields: { action?: string; level?: LogLevel; detail?: string; profileId?: string } = {}) {
  if (!browserWindow) void core.invoke("activity_log_report", { event, ...fields }).catch(() => {});
}

export function failureCode(error: unknown) {
  if (error instanceof ReferenceError) return "reference_error";
  if (error instanceof SyntaxError) return "syntax_error";
  if (error instanceof RangeError) return "range_error";
  const message = (error instanceof Error ? error.message : typeof error === "string" ? error : "").slice(0, 1024);
  if (/timed? out|timeout|waktu habis|tidak menjawab|did not respond/i.test(message)) return "timed_out";
  if (/unlock vanta|vanta terkunci|vanta is locked/i.test(message)) return "locked";
  if (/permission denied|access denied|izin ditolak/i.test(message)) return "permission_denied";
  if (/authentication failed|wrong (master )?password|password salah|login ditolak/i.test(message)) return "authentication_failed";
  if (/not found|no such file|tidak ditemukan/i.test(message)) return "not_found";
  if (/connection refused|koneksi ditolak/i.test(message)) return "connection_refused";
  if (/unavailable|tidak tersedia/i.test(message)) return "unavailable";
  if (/invalid|tidak valid/i.test(message)) return "invalid";
  if (error instanceof TypeError) return "type_error";
  return "failed";
}

function outcomeAction(command: string, args?: InvokeArgs) {
  if (command === "agent_browser_exec" && args && "name" in args && args.name === "idleUrl") return "";
  if (command !== "kv_set") return command;
  const key = args && "key" in args ? args.key : undefined;
  if (key === "vanta-search-history") return "";
  if (key === "vanta-snippets") return "snippets_changed";
  if (key === "vanta-vault-index") return "vault_changed";
  if (typeof key !== "string" || !key.startsWith("vanta-")) return "";
  if (key.startsWith("vanta-agent-history-") || key.includes("sidebar-width") || key.includes("local-tabs")) return "";
  return "settings_changed";
}

export async function invoke<T>(command: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  if (command.startsWith("activity_log_") || command.startsWith("plugin:")) return core.invoke<T>(command, args, options);

  const started = performance.now();
  const action = outcomeAction(command, args);
  const id = args && "id" in args ? args.id : undefined;
  const profileId = typeof id === "string" && /^(connect|disconnect|ssh_open|scp_run|delete_profile)$/.test(command) ? id : undefined;
  try {
    const result = await core.invoke<T>(command, args, options);
    if (localActions.has(command) && performance.now() - started >= 2500) {
      reportActivity("ipc", { action: action || command, level: "anomaly", detail: "slow" });
    } else if (command === "proxy_check" && result && typeof result === "object" && "alive" in result && result.alive === false) {
      reportActivity("ipc", { action, level: "warning", detail: "connection_failed" });
    } else if (action && !background.has(command)) {
      reportActivity("ipc", { action, level: "info", detail: "completed", profileId });
    }
    return result;
  } catch (error) {
    const detail = failureCode(error);
    if (detail !== "locked" || !background.has(command)) {
      reportActivity("ipc", { action: action || command, level: "error", detail, profileId });
    }
    throw error;
  }
}
