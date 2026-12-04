export type Source = "addp" | "scan";

export type Device = {
  ip: string;
  mac: string | null;
  isDigi: boolean;
  model?: string;
  firmware?: string;
  netmask?: string;
  gateway?: string;
  dhcp?: boolean;
  hostname?: string;
  dns?: string;
  openPorts?: number[];
  latencyMs?: number;
  via?: string;
  source: Source;
};

export type NetInterface = {
  name: string;
  ip: string;
  netmask: string;
  prefix: string;
  prefixLen: number;
  linkLocal: boolean;
};

export type ScanProgress = { done: number; total: number };

export type ScanDone = {
  source: Source;
  count: number;
  elapsedMs: number;
  errors: string[];
};

export type Theme = "system" | "light" | "dark";

export type Settings = {
  interfaceIp: string; // "" = toutes
  addpTimeoutMs: number;
  scanTimeoutMs: number;
  theme: Theme;
};

export const DEFAULT_SETTINGS: Settings = {
  interfaceIp: "",
  addpTimeoutMs: 2000,
  scanTimeoutMs: 1000,
  theme: "system",
};

export function deviceKey(d: Device): string {
  return d.source === "addp" ? d.mac ?? `ip:${d.ip}` : `ip:${d.ip}`;
}

export function ipToNumber(ip: string): number {
  return ip.split(".").reduce((acc, o) => acc * 256 + (Number(o) || 0), 0);
}

/** Interface du PC dont le sous-réseau contient cette IP, ou undefined si l'appareil est hors plage. */
export function homeInterface(ip: string, interfaces: NetInterface[]): NetInterface | undefined {
  const n = ipToNumber(ip);
  return interfaces.find((i) => {
    const m = ipToNumber(i.netmask);
    return ((n & m) >>> 0) === ((ipToNumber(i.ip) & m) >>> 0);
  });
}
