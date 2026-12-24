// Naskah lewat agent ACP yang sudah diatur di Vanta: satu sesi sementara, ditutup setelah naskah jadi.
import { invoke } from "@tauri-apps/api/core";
import { subscribeRun } from "@/lib/acpEvents";
import { isJcode, isOpenCode } from "@/lib/agentProviders";
import { launchSpec, nextRun, readAgentEnv, rememberAgentModels, type AgentProfile } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";
import type { AcpInfo, AcpPermissionOption } from "@/types";
import type { Activity } from "./progress";
import type { Ask } from "./script";

const TEXT_ONLY = "Jawab langsung sebagai teks. Jangan memakai tool, membaca atau membuat file, atau bertanya balik.";

/** `model` kosong = model default profil, lalu bawaan agent. */
export function scriptAgent(profile: AgentProfile, cwd: string, model: string, activity: Activity = () => {}) {
  const run = nextRun(), wanted = model || profile.defaultModel?.trim() || "";
  let text = "", thought = "", started: Promise<void> | undefined;
  const events = subscribeRun(run, e => {
    if (e.kind === "permission") {
      // Menulis naskah tidak butuh tool: selalu tolak, juga bila profilnya memakai bypass.
      const options: AcpPermissionOption[] = e.params.options ?? [];
      void invoke("acp_permission", { run, requestId: e.requestId, optionId: options.find(o => o.kind === "reject_once")?.optionId ?? null }).catch(() => {});
    } else if (e.kind === "update") {
      const update = e.params?.update;
      if (update?.sessionUpdate === "agent_message_chunk" && update.content.type === "text") activity("write", text += update.content.text ?? "");
      if (update?.sessionUpdate === "agent_thought_chunk" && update.content.type === "text") activity("think", thought += update.content.text ?? "");
    }
  });
  async function start() {
    await events.ready;
    const launch = await launchSpec({ ...profile, bypass: false });
    const info = await invoke<AcpInfo>("acp_start", {
      run, cwd, command: launch.command, env: { ...(await readAgentEnv(profile.id)), ...launch.env },
      openCodeProviders: isOpenCode(launch.command) ? profile.openCodeProviders : undefined,
      jcode: isJcode(launch.command) && profile.jcodeProviders?.length
        ? { providers: profile.jcodeProviders, defaultProvider: profile.jcodeDefaultProvider ?? "", defaultModel: wanted } : undefined,
    });
    // Agent baru memakai configOptions; Gemini CLI memakai `models` (id opsi kosong).
    const option = info.configOptions?.find(o => o.category === "model" || o.id === "model");
    const models = option ? (option.options ?? []).flatMap(o => "options" in o ? o.options : [o]).map(o => ({ id: o.value, label: o.name }))
      : (info.models?.availableModels ?? []).map(m => ({ id: m.modelId, label: m.name }));
    const current = option?.currentValue ?? info.models?.currentModelId;
    rememberAgentModels(profile.id, models, current);
    if (wanted && wanted !== current && models.some(m => m.id === wanted)) await invoke("acp_set_option", { run, id: option?.id ?? "", value: wanted });
  }
  const ask: Ask = async (system, messages) => {
    const first = !started;
    await (started ??= start());
    if (first) activity("ready", "");
    text = thought = "";
    // Sesi ACP mengingat percakapan, jadi perbaikan cukup mengirim pesan terakhir.
    const prompt = first ? `${system}\n${TEXT_ONLY}\n\n${messages[0].content}` : `${messages.at(-1)!.content}\n${TEXT_ONLY}`;
    await invoke("acp_prompt", { run, text: prompt, files: [], images: [] });
    // Potongan teks dan jawaban prompt lewat jalur IPC berbeda; tunggu potongan terakhir.
    await new Promise(done => setTimeout(done, 200));
    if (!text.trim()) throw new Error(t(`${profile.name} tidak memberi jawaban. Coba agent atau model lain.`, `${profile.name} did not answer. Try another agent or model.`));
    return text;
  };
  return { ask, close: () => { events.unsubscribe(); return invoke("acp_stop", { run }).catch(() => {}); } };
}
