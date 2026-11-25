export type Kind = "fortigate" | "ssh_exit" | "tailscale";

interface Base {
  id: string;
  name: string;
  auto_reconnect: boolean;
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

export interface SshProfile extends Base {
  kind: "ssh_exit";
  host: string;
  user: string;
  port: number;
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

export type Profile = FortiProfile | SshProfile | TailscaleProfile;

export type Phase = "disconnected" | "connecting" | "connected" | "reconnecting" | "disconnecting" | "error";

export interface Snapshot {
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

export const KINDS: Record<Kind, { label: string; desc: string; secret: string }> = {
  fortigate: {
    label: "FortiGate",
    desc: "VPN SSL FortiGate kantor (openfortivpn).",
    secret: "Password",
  },
  ssh_exit: {
    label: "Exit lewat SSH",
    desc: "Semua trafik internet keluar lewat server SSH Anda dan memakai IP server itu.",
    secret: "Password SSH",
  },
  tailscale: {
    label: "Tailscale",
    desc: "Jaringan mesh Tailscale atau Headscale: akses perangkat dan subnet di tailnet.",
    secret: "Auth key",
  },
};

export const PHASE_TEXT: Record<Phase, string> = {
  disconnected: "Terputus",
  connecting: "Menghubungkan",
  connected: "Terhubung",
  reconnecting: "Menghubungkan ulang",
  disconnecting: "Memutuskan",
  error: "Gagal",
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
  const base = { id: "", name: "", auto_reconnect: true };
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
      return { ...base, kind, host: "", user: "", port: 22 };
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
  return (p.kind === "fortigate" && p.exit_node) || p.kind === "ssh_exit" || (p.kind === "tailscale" && !!p.exit_node);
}

export function subtitle(p: Profile): string {
  switch (p.kind) {
    case "fortigate":
      return `Login ${p.username}${p.exit_node ? " · semua trafik" : ""}`;
    case "ssh_exit":
      return `User ${p.user} · semua trafik`;
    case "tailscale":
      return p.exit_node ? `Exit node ${p.exit_node}` : "Akses tailnet";
  }
}

export function endpoint(p: Profile): string {
  switch (p.kind) {
    case "fortigate":
    case "ssh_exit":
      return `${p.host}:${p.port}`;
    case "tailscale":
      return p.login_server.replace(/^https?:\/\//, "") || "controlplane.tailscale.com";
  }
}
