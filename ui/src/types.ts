import { t } from "@/lib/i18n";
import { isLinux, isMac } from "@/lib/os";

export type Kind = "fortigate" | "ssh_exit" | "ssh" | "tailscale" | "wireguard" | "openvpn" | "netbird";

interface Base {
  id: string;
  name: string;
  auto_reconnect: boolean;
  /** Grup buatan pengguna; kosong = tanpa grup. */
  group: string;
}

export interface FortiProfile extends Base {
  kind: "fortigate";
  host: string;
  port: number;
  username: string;
  trusted_certs: string[];
  set_routes: boolean;
  set_dns: boolean;
  pppd_use_peerdns: boolean;
  exit_node: boolean;
}

export type SshAuth = "password" | "key";

/** "ssh_exit" = exit lewat SSH (sshuttle, atau sing-box di Windows), "ssh" = sesi terminal. */
export interface SshProfile extends Base {
  kind: "ssh_exit" | "ssh";
  host: string;
  user: string;
  port: number;
  auth: SshAuth;
  /** Path private key untuk mode key; kosong = key bawaan. */
  key_path: string;
  /** ID profil VPN terkait (khusus SSH terminal); kosong = tanpa VPN. */
  vpn_id?: string;
}

/** Transfer file dengan scp. */
export interface Transfer {
  literal?: boolean;
  upload: boolean;
  /** Upload: yang dikirim. Download: satu folder tujuan. */
  local: string[];
  /** Upload: folder tujuan (kosong = home). Download: yang diambil. */
  remote: string;
}

export interface TailscaleProfile extends Base {
  kind: "tailscale";
  account_id: string;
  login_server: string;
  hostname: string;
  exit_node: string;
  exit_node_allow_lan: boolean;
  accept_routes: boolean;
  accept_dns: boolean;
}

export interface WgProfile extends Base {
  kind: "wireguard";
  /** Isi .conf tanpa PrivateKey. */
  config: string;
}

export interface OvpnProfile extends Base {
  kind: "openvpn";
  /** Isi .ovpn dengan sertifikat/key inline. */
  config: string;
  username: string;
}

export interface NbProfile extends Base {
  kind: "netbird";
  management_url: string;
  nb_profile: string;
  hostname: string;
}

export type Profile = FortiProfile | SshProfile | TailscaleProfile | WgProfile | OvpnProfile | NbProfile;

export interface NbStatus {
  installed: boolean;
  state: string;
  profile: string;
  ip: string;
  fqdn: string;
  peers_connected: number;
  peers_total: number;
  error: string;
}

/** Nilai key pertama di config WireGuard, mis. "Endpoint". */
export function wgValue(conf: string, key: string) {
  const re = new RegExp(`^\\s*${key}\\s*=\\s*(.+)$`, "im");
  return conf.match(re)?.[1].trim() ?? "";
}

/** Direktif OpenVPN pertama bernama `name`, dipecah per spasi. */
export function ovpnDirective(conf: string, name: string): string[] {
  const line = conf.split("\n").find((l) => l.trim().split(/\s+/)[0] === name);
  return line ? line.trim().split(/\s+/).slice(1) : [];
}

export type Phase = "disconnected" | "connecting" | "connected" | "reconnecting" | "disconnecting" | "error";

export interface Snapshot {
  connected_at?: number | null;
  id: string;
  phase: Phase;
  message: string;
}

export interface TsStatus {
  installed: boolean;
  state: string;
  ips: string[];
  dns_name: string;
  current_exit: string;
  exit_nodes: { name: string; ip: string; online: boolean }[];
  error: string;
}

export interface TailAccount {
  id: string;
  nickname: string;
  tailnet: string;
  account: string;
  selected: boolean;
}

// Getter supaya teks mengikuti bahasa yang aktif saat dibaca.
export const KINDS: Record<Kind, { label: string; desc: string }> = {
  fortigate: {
    label: "FortiGate",
    get desc() {
      const program = isLinux ? "openfortivpn" : "sing-box";
      return t(`VPN SSL FortiGate kantor (${program}).`, `FortiGate SSL VPN for the office (${program}).`);
    },
  },
  ssh_exit: {
    get label() {
      return t("Exit lewat SSH", "SSH exit");
    },
    get desc() {
      return t(
        "Semua trafik internet keluar lewat server SSH Anda dan memakai IP server itu.",
        "All internet traffic leaves through your SSH server and uses its IP.",
      );
    },
  },
  ssh: {
    label: "SSH",
    get desc() {
      return t("Sesi SSH di terminal.", "SSH session in a terminal.");
    },
  },
  wireguard: {
    label: "WireGuard",
    get desc() {
      return t("Tunnel WireGuard dari file .conf.", "WireGuard tunnel from a .conf file.");
    },
  },
  openvpn: {
    label: "OpenVPN",
    get desc() {
      return t("Tunnel OpenVPN dari file .ovpn.", "OpenVPN tunnel from a .ovpn file.");
    },
  },
  tailscale: {
    label: "Tailscale",
    get desc() {
      return t(
        "Jaringan mesh Tailscale atau Headscale: akses perangkat dan subnet di tailnet.",
        "Tailscale or Headscale mesh network: reach devices and subnets on your tailnet.",
      );
    },
  },
  netbird: {
    label: "NetBird",
    get desc() {
      return t("Jaringan mesh NetBird (cloud atau server sendiri).", "NetBird mesh network (cloud or self-hosted).");
    },
  },
};

/** SSH terminal and mesh VPNs do not use the VPN helper, which is unavailable on macOS. */
export function supportsConnectionKind(kind: Kind): boolean {
  return !isMac || kind === "ssh" || kind === "tailscale" || kind === "netbird";
}

export function connectionUnavailableMessage(): string {
  return t(
    "Vanta belum punya helper macOS dengan izin admin untuk mengelola tipe tunnel ini.",
    "Vanta does not yet have a macOS helper with admin privileges to manage this type of tunnel.",
  );
}

const ALL_VPN_KINDS = (Object.keys(KINDS) as Kind[]).filter((kind) => kind !== "ssh");
/** Tipe di menu Koneksi; SSH terminal punya menunya sendiri. */
export const VPN_KINDS = ALL_VPN_KINDS.filter(supportsConnectionKind);
export const UNAVAILABLE_VPN_KINDS = ALL_VPN_KINDS.filter((kind) => !supportsConnectionKind(kind));

export const PHASE_TEXT: Record<Phase, string> = {
  get disconnected() {
    return t("Terputus", "Disconnected");
  },
  get connecting() {
    return t("Menghubungkan", "Connecting");
  },
  get connected() {
    return t("Terhubung", "Connected");
  },
  get reconnecting() {
    return t("Menghubungkan ulang", "Reconnecting");
  },
  get disconnecting() {
    return t("Memutuskan", "Disconnecting");
  },
  get error() {
    return t("Gagal", "Failed");
  },
};

export const PHASE_DOT: Record<Phase, string> = {
  disconnected: "bg-muted-foreground/50",
  connecting: "bg-warning",
  reconnecting: "bg-warning",
  disconnecting: "bg-warning",
  connected: "bg-success",
  error: "bg-destructive",
};

export function emptyProfile(kind: Kind): Profile {
  const base = { id: "", name: "", auto_reconnect: true, group: "" };
  switch (kind) {
    case "fortigate":
      return {
        ...base,
        kind,
        host: "",
        port: 443,
        username: "",
        trusted_certs: [],
        set_routes: true,
        set_dns: true,
        pppd_use_peerdns: false,
        exit_node: false,
      };
    case "ssh_exit":
    case "ssh":
      return { ...base, kind, host: "", user: "", port: 22, auth: "password", key_path: "", vpn_id: "" };
    case "wireguard":
      return { ...base, kind, config: "" };
    case "openvpn":
      return { ...base, kind, config: "", username: "" };
    case "netbird":
      return { ...base, kind, name: "NetBird", management_url: "https://api.netbird.io:443", nb_profile: "default", hostname: "" };
    case "tailscale":
      return {
        ...base,
        kind,
        name: "Tailscale",
        account_id: "",
        login_server: "https://controlplane.tailscale.com",
        hostname: "",
        exit_node: "",
        exit_node_allow_lan: false,
        accept_routes: true,
        accept_dns: true,
      };
  }
}

/** Koneksi yang berarti "semua trafik internet lewat sini". */
export function isFullTunnel(p: Profile): boolean {
  return (p.kind === "fortigate" && p.exit_node) || p.kind === "ssh_exit" ||
    (p.kind === "tailscale" && !!p.exit_node) ||
    (p.kind === "wireguard" && /(^|[\s,=])(0\.0\.0\.0\/0|::\/0)\b/.test(wgValue(p.config, "AllowedIPs"))) ||
    (p.kind === "openvpn" && /^\s*redirect-gateway\b/m.test(p.config))
}

export function subtitle(p: Profile): string {
  switch (p.kind) {
    case "fortigate":
      return `Login ${p.username}${p.exit_node ? t(" · semua trafik", " · all traffic") : ""}`;
    case "ssh_exit":
      return `User ${p.user}${t(" · semua trafik", " · all traffic")}`;
    case "ssh":
      return `${p.user} · ${p.auth === "key" ? "key" : "password"}`;
    case "tailscale":
      return p.exit_node ? `Exit node ${p.exit_node}` : t("Akses tailnet", "Tailnet access");
    case "netbird":
      return `${t("Profil", "Profile")} ${p.nb_profile}`;
    case "wireguard":
      return wgValue(p.config, "Address") + (isFullTunnel(p) ? t(" · semua trafik", " · all traffic") : "");
    case "openvpn":
      return (p.username ? `Login ${p.username}` : t("Sertifikat", "Certificate")) + (isFullTunnel(p) ? t(" · semua trafik", " · all traffic") : "");
  }
}

/** Konfigurasi lengkap untuk disalin. Rahasia (password, private key WireGuard) disimpan di
 *  tabel rahasia, bukan di profil, jadi tidak ikut tersalin. */
export function profileConfig(p: Profile): string {
  const lines = (...l: (string | false | undefined)[]) => l.filter(Boolean).join("\n");
  switch (p.kind) {
    case "wireguard":
    case "openvpn":
      return p.config.trim();
    case "ssh":
    case "ssh_exit":
      return lines(`Host ${p.name.replace(/\s+/g, "-")}`, `  HostName ${p.host}`, `  User ${p.user}`, `  Port ${p.port}`, p.auth === "key" && p.key_path && `  IdentityFile ${p.key_path}`);
    case "fortigate":
      return lines(
        `host = ${p.host}`,
        `port = ${p.port}`,
        `username = ${p.username}`,
        ...p.trusted_certs.map((c) => `trusted-cert = ${c}`),
        `set-routes = ${+p.set_routes}`,
        `set-dns = ${+p.set_dns}`,
        `pppd-use-peerdns = ${+p.pppd_use_peerdns}`,
      );
    case "tailscale":
      return [
        "tailscale up",
        p.login_server && `--login-server=${p.login_server}`,
        p.hostname && `--hostname=${p.hostname}`,
        p.exit_node && `--exit-node=${p.exit_node}`,
        p.exit_node && p.exit_node_allow_lan && "--exit-node-allow-lan-access",
        `--accept-routes=${p.accept_routes}`,
        `--accept-dns=${p.accept_dns}`,
      ].filter(Boolean).join(" ");
    case "netbird":
      return ["netbird up", p.management_url && `--management-url ${p.management_url}`, p.hostname && `--hostname ${p.hostname}`, p.nb_profile && `--profile ${p.nb_profile}`].filter(Boolean).join(" ");
  }
}

export function endpoint(p: Profile): string {
  switch (p.kind) {
    case "fortigate":
    case "ssh_exit":
    case "ssh":
      return `${p.host}:${p.port}`;
    case "tailscale":
      return p.login_server.replace(/^https?:\/\//, "") || "controlplane.tailscale.com";
    case "wireguard":
      return wgValue(p.config, "Endpoint");
    case "openvpn": {
      const [host, port] = ovpnDirective(p.config, "remote");
      return host ? `${host}:${port ?? ovpnDirective(p.config, "port")[0] ?? 1194}` : "";
    }
    case "netbird":
      return p.management_url.replace(/^https?:\/\//, "");
  }
}

/** ---- Agent harness lewat ACP (Agent Client Protocol) ---- */

export interface AcpContent {
  type: string;
  text?: string;
  data?: string;
  mimeType?: string;
  uri?: string;
}

export type AcpToolContent =
  | { type: "content"; content: AcpContent }
  | { type: "diff"; path: string; oldText?: string | null; newText: string }
  | { type: "terminal"; terminalId: string };

/** Di `tool_call_update` hanya field yang berubah yang dikirim. */
export interface AcpToolCall {
  /** Read-only projections of persisted history. */
  detailIndex?: number;
  hasImage?: boolean;
  pendingCard?: boolean;
  diffPaths?: string[];
  /** Text length of the full result, for context estimates. */
  contextLength?: number;
  toolCallId: string;
  title?: string | null;
  name?: string | null;
  kind?: string | null;
  status?: string | null;
  content?: AcpToolContent[] | null;
  locations?: { path: string }[] | null;
  rawInput?: unknown;
  rawOutput?: unknown;
}

export interface AcpPlanEntry {
  content: string;
  status?: string;
}

export type AgentTaskStatus = "queued" | "running" | "done" | "failed" | "cancelled";

export interface AgentTask {
  id: number;
  parentId: number | null;
  title: string;
  status: AgentTaskStatus;
  note: string;
}

/** Task milik satu scope (folder kerja atau folder#thread), untuk panel Task semua project. */
export interface AgentScopeTasks {
  scope: string;
  tasks: AgentTask[];
}

export interface ClaudeRateLimitWindow {
  utilization: number;
  resetsAt?: number;
}

export interface ClaudeRateLimit {
  unifiedWindows?: Record<string, ClaudeRateLimitWindow>;
  rateLimitType?: string;
  utilization?: number;
  resetsAt?: number;
}

/** Pemakaian token satu permintaan model. Nama field asalnya berbeda antar agent. */
export interface AcpTokenUsage {
  inputTokens?: number | null;
  outputTokens?: number | null;
  cacheReadTokens?: number | null;
  cacheWriteTokens?: number | null;
  totalTokens?: number | null;
}

export interface AcpPromptResult {
  stopReason?: string;
  usage?: AcpTokenUsage | null;
  _meta?: {
    usage?: AcpTokenUsage | null;
    quota?: { token_count?: unknown } | null;
  } | null;
}

/** Satu `session/update`; hanya jenis dan field yang dipakai UI. */
export type AcpUpdate = (
  | { sessionUpdate: "agent_message_chunk" | "agent_thought_chunk"; content: AcpContent; messageId?: string }
  | ({ sessionUpdate: "tool_call" | "tool_call_update" } & AcpToolCall)
  | { sessionUpdate: "plan"; entries: AcpPlanEntry[] }
  | { sessionUpdate: "config_option_update"; configOptions: AcpOption[] }
  | { sessionUpdate: "available_commands_update"; availableCommands: AcpCommand[] }
  | { sessionUpdate: "usage_update"; used?: number; size?: number; cost?: { amount?: number; currency?: string } | null }
) & { _meta?: { "_claude/rateLimit"?: ClaudeRateLimit; usage?: AcpTokenUsage | null } };

/** Perintah `/` milik agent, dikirim sebagai pesan biasa (`/nama isian`). Namanya bisa berisi spasi. */
export interface AcpCommand {
  name: string;
  description: string;
  input?: { hint: string } | null;
}

/** Skill global dari `~/.agents/skills/<nama>/SKILL.md`. */
export interface AgentSkill {
  name: string;
  description: string;
  path: string;
}

export interface AcpOptionValue {
  value: string;
  name: string;
  description?: string | null;
}

/** Pengaturan sesi dari agent, mis. model. Hanya `type: "select"` yang didukung. */
export interface AcpOption {
  id: string;
  name: string;
  description?: string | null;
  category?: string | null;
  type: string;
  currentValue: string;
  options?: (AcpOptionValue | { group: string; name: string; options: AcpOptionValue[] })[];
}

export interface AcpPermissionOption {
  optionId: string;
  name: string;
  kind: string;
}

/** Isi event `acp-event` dari backend; `run` = nomor yang dikirim ke `acp_start`. */
export type AcpEvent = { run: number } & (
  | { kind: "update"; params: { sessionId?: string; update?: AcpUpdate } }
  | { kind: "permission"; requestId: number | string; params: { sessionId?: string; toolCall: AcpToolCall; options?: AcpPermissionOption[] } }
  | { kind: "log"; line: string }
  | { kind: "exit" }
);

/** Hasil `acp_start`. */
export interface AcpInfo {
  protocolVersion?: number;
  sessionId?: string;
  agent?: { name?: string; title?: string | null; version?: string } | null;
  cwd: string;
  /** Scope task manager thread ini (`cwd#threadId`). */
  taskScope?: string;
  configOptions?: AcpOption[] | null;
  modelProviders?: Record<string, string[]>;
  /** Cara lama memilih model, hanya dipakai bila `configOptions` kosong (mis. Gemini CLI). */
  /** Agent menerima blok gambar (promptCapabilities.image). */
  image?: boolean | null;
  models?: { availableModels: { modelId: string; name: string; description?: string | null }[]; currentModelId: string } | null;
}
