export type Source = "addp" | "moxa" | "scan" | "arp";
export type Vendor = "digi" | "moxa" | "other";
/** Onglet qui range les appareils d'une source : Digi et Moxa partagent « Découverte ». */
export type Store = "addp" | "scan" | "arp";
export const storeOf = (s: Source): Store => (s === "moxa" ? "addp" : s);

export type Device = {
  ip: string;
  mac: string | null;
  isDigi: boolean;
  vendor?: Vendor;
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
  /** Balayage ARP : vrai si l'IP n'est sur aucune plage de la carte qui l'a vue. */
  offSubnet?: boolean;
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
  /** Hors plage : MAC recherchée qui a répondu, le balayage s'est arrêté là. */
  found?: string;
};

export type Theme = "system" | "light" | "dark";

export type Settings = {
  interfaceIp: string; // "" = toutes
  addpTimeoutMs: number;
  scanTimeoutMs: number;
  /** Plages du balayage hors plage, séparées par des virgules. */
  deepRanges: string;
  /** Paquets ARP par seconde. */
  deepPps: number;
  theme: Theme;
  /** Vérifier les mises à jour sur GitHub au lancement. */
  autoUpdate: boolean;
};

/** Tout l'espace privé et le lien local : 17 956 864 adresses. */
export const DEFAULT_RANGES = "192.168.0.0/16, 169.254.0.0/16, 172.16.0.0/12, 10.0.0.0/8";
/** Défaut des versions 0.2 : un /16 de chaque plage. Encore proposé, en plus rapide. */
export const COMMON_RANGES = "192.168.0.0/16, 169.254.0.0/16, 10.0.0.0/16, 172.16.0.0/16";
/** Même plafond que Sonar côté Rust : deux /8. */
export const MAX_DEEP_ADDRESSES = 2 ** 25;

export const DEFAULT_SETTINGS: Settings = {
  interfaceIp: "",
  addpTimeoutMs: 2000,
  scanTimeoutMs: 1000,
  deepRanges: DEFAULT_RANGES,
  deepPps: 3000,
  theme: "system",
  autoUpdate: true,
};

/** MAC saisie à la main, au format de Sonar (00:40:9D:12:34:56), ou null si invalide. */
export function normalizeMac(s: string): string | null {
  const hex = s.replace(/[\s:.-]/g, "").toUpperCase();
  return /^[0-9A-F]{12}$/.test(hex) ? hex.match(/../g)!.join(":") : null;
}

export function deviceKey(d: Device): string {
  return d.source !== "scan" && d.mac ? d.mac : `ip:${d.ip}`;
}

export function vendorOf(d: Device): Vendor {
  if (d.vendor) return d.vendor;
  return d.isDigi ? "digi" : "other";
}

export const VENDOR_LABEL: Record<Vendor, string> = { digi: "Digi", moxa: "Moxa", other: "" };

/** Nombre d'adresses couvertes par une liste de plages (CIDR, IP seule ou a-b). null si invalide. */
export function countRanges(input: string): number | null {
  const parts = input.split(/[,;\s]+/).filter(Boolean);
  if (!parts.length) return null;
  const ipRe = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;
  const ip = (s: string) => {
    const m = ipRe.exec(s);
    if (!m || m.slice(1).some((o) => Number(o) > 255)) return null;
    return ipToNumber(s);
  };
  const spans: Array<[number, number]> = [];
  for (const p of parts) {
    if (p.includes("/")) {
      const [a, len] = p.split("/");
      const n = Number(len);
      const base = ip(a);
      if (base == null || !Number.isInteger(n) || n < 8 || n > 32) return null;
      const size = 2 ** (32 - n);
      const first = Math.floor(base / size) * size;
      spans.push([first, first + size - 1]);
    } else if (p.includes("-")) {
      const [a, b] = p.split("-").map(ip);
      if (a == null || b == null || b < a) return null;
      spans.push([a, b]);
    } else {
      const one = ip(p);
      if (one == null) return null;
      spans.push([one, one]);
    }
  }
  // Plages qui se chevauchent : chaque adresse n'est interrogée qu'une fois.
  spans.sort((x, y) => x[0] - y[0]);
  let total = 0;
  let [lo, hi] = spans[0];
  for (const [a, b] of spans.slice(1)) {
    if (a <= hi + 1) hi = Math.max(hi, b);
    else {
      total += hi - lo + 1;
      [lo, hi] = [a, b];
    }
  }
  return total + hi - lo + 1;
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
