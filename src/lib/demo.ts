// Données fictives pour le mode navigateur (aucun appel réseau).
import type { Device, NetInterface, Source } from "./types";
import type { Handlers } from "./api";

const interfaces: NetInterface[] = [
  { name: "Ethernet", ip: "192.168.1.20", netmask: "255.255.255.0", prefix: "192.168.1", prefixLen: 24, linkLocal: false },
  { name: "Wi-Fi", ip: "10.0.12.34", netmask: "255.255.255.0", prefix: "10.0.12", prefixLen: 24, linkLocal: false },
];

const digis: Device[] = [
  { ip: "192.168.1.50", mac: "00:40:9D:5A:10:01", isDigi: true, vendor: "digi", model: "Digi Connect ME", firmware: "82000856_F6 08/21/2015", netmask: "255.255.255.0", gateway: "192.168.1.1", dns: "192.168.1.1", dhcp: false, hostname: "ligne-3-automate", via: "Ethernet", source: "addp" },
  { ip: "192.168.1.51", mac: "00:40:9D:5A:10:02", isDigi: true, vendor: "digi", model: "Digi PortServer TS 4", firmware: "82000747_W 05/2019", netmask: "255.255.255.0", gateway: "192.168.1.1", dns: "192.168.1.1", dhcp: true, hostname: "quai-b-badgeuse", via: "Ethernet", source: "addp" },
  { ip: "169.254.12.7", mac: "00:40:9D:5A:10:03", isDigi: true, vendor: "digi", model: "Digi Connect IT 4", firmware: "24.3.28.88", netmask: "255.255.0.0", gateway: "0.0.0.0", dhcp: true, via: "Ethernet", source: "addp" },
  { ip: "192.168.1.64", mac: "00:40:9D:7C:22:9E", isDigi: true, vendor: "digi", model: "Digi One SP", firmware: "82000747_K", netmask: "255.255.255.0", gateway: "192.168.1.1", dhcp: false, hostname: "four-2-rs232", via: "Ethernet", source: "addp" },
  { ip: "192.168.127.254", mac: "00:90:E8:4A:21:7C", isDigi: false, vendor: "moxa", via: "Ethernet", source: "moxa" },
  { ip: "192.168.1.80", mac: "00:90:E8:61:03:B2", isDigi: false, vendor: "moxa", via: "Ethernet", source: "moxa" },
];

// Balayage ARP hors plage : [IP, MAC, minuterie en ms]
const swept: Array<[string, string, number]> = [
  ["192.168.1.1", "B0:4E:26:91:0C:11", 90],
  ["192.168.1.50", "00:40:9D:5A:10:01", 160],
  ["192.168.1.80", "00:90:E8:61:03:B2", 240],
  ["192.168.1.31", "F4:39:09:A1:5D:3C", 420],
  ["192.168.127.254", "00:90:E8:4A:21:7C", 1300],
  ["192.168.0.100", "00:40:9D:71:9E:4F", 1900],
  ["10.0.0.20", "00:40:9D:22:31:0A", 2600],
  ["169.254.12.7", "00:40:9D:5A:10:03", 3300],
];

const hosts: Array<[number, string | null, number[], number | undefined, string?]> = [
  [1, "B0:4E:26:91:0C:11", [80, 443], 1],
  [10, "3C:52:82:4F:7A:02", [22], 2],
  [20, "D8:BB:C1:22:6E:90", [], 0, "Ce PC"],
  [31, "F4:39:09:A1:5D:3C", [80, 443], 3],
  [50, "00:40:9D:5A:10:01", [80, 23], 2],
  [51, "00:40:9D:5A:10:02", [80, 443, 23], 2],
  [64, "00:40:9D:7C:22:9E", [80, 23], 4],
  [77, "00:1B:1B:3E:55:08", [80, 443], 3],
  [80, "00:90:E8:61:03:B2", [80, 23], 2],
  [102, "AC:DE:48:00:11:22", [22, 80], 6],
  [118, null, [443], undefined],
  [150, "2C:F0:5D:0E:7B:14", [], 9],
  [201, "70:B3:D5:6C:01:4A", [80], 5],
];

let timers: number[] = [];
let handlers: Handlers | null = null;
let current: Source = "scan";

function later(ms: number, fn: () => void) {
  timers.push(window.setTimeout(fn, ms));
}

export const demo = {
  interfaces,
  /** ?update dans l'URL simule une version plus récente (captures, travail sur l'interface). */
  async update() {
    const q = new URLSearchParams(location.search);
    return q.has("update") ? { version: "0.3.1", current: __APP_VERSION__, notes: null, portable: q.get("update") === "portable" } : null;
  },
  async install(onProgress: (pct: number | null) => void) {
    for (let pct = 0; pct <= 100; pct += 10) {
      onProgress(pct);
      await new Promise((r) => setTimeout(r, 150));
    }
  },
  subscribe(h: Handlers) {
    handlers = h;
    return () => {
      if (handlers === h) handlers = null;
    };
  },
  async discover(timeoutMs: number) {
    const started = performance.now();
    [180, 260, 420, 610, 300, 520].forEach((t, i) => later(t, () => handlers?.onDevice(digis[i])));
    later(Math.min(timeoutMs, 2000), () =>
      handlers?.onDone({ source: "addp", count: digis.length, elapsedMs: Math.round(performance.now() - started), errors: [] }),
    );
  },
  async scan(prefix: string) {
    current = "scan";
    const started = performance.now();
    const total = 254;
    for (let i = 1; i <= total; i++) {
      later(i * 11, () => handlers?.onProgress({ done: i, total }));
    }
    hosts.forEach(([last, mac, ports, lat, name]) =>
      later(last * 11 + 40, () =>
        handlers?.onDevice({
          ip: `${prefix}.${last}`,
          mac,
          isDigi: !!mac?.startsWith("00:40:9D"),
          vendor: mac?.startsWith("00:40:9D") ? "digi" : mac?.startsWith("00:90:E8") ? "moxa" : "other",
          openPorts: ports,
          latencyMs: lat,
          hostname: name,
          source: "scan",
        }),
      ),
    );
    later(total * 11 + 120, () =>
      handlers?.onDone({ source: "scan", count: hosts.length, elapsedMs: Math.round(performance.now() - started), errors: [] }),
    );
  },
  async deep(targetMac: string | null = null) {
    current = "arp";
    const started = performance.now();
    const total = 4 * 65536;
    const steps = 80;
    // Avec une MAC recherchée, tout s'arrête à sa réponse.
    const hit = targetMac ? swept.find(([, mac]) => mac === targetMac) : undefined;
    const end = hit ? hit[2] : steps * 50 + 200;
    const replies = swept.filter(([, , t]) => t <= end);
    for (let i = 1; i <= steps && i * 50 < end; i++) later(i * 50, () => handlers?.onProgress({ done: Math.round((total * i) / steps), total }));
    replies.forEach(([ip, mac, t]) => {
      const vendor = mac.startsWith("00:40:9D") ? "digi" : mac.startsWith("00:90:E8") ? "moxa" : "other";
      later(t, () =>
        handlers?.onDevice({ ip, mac, isDigi: vendor === "digi", vendor, via: "Ethernet", offSubnet: !ip.startsWith("192.168.1."), source: "arp" }),
      );
    });
    later(end + 20, () =>
      handlers?.onDone({ source: "arp", count: replies.length, elapsedMs: Math.round(performance.now() - started), errors: [], found: hit?.[1] }),
    );
  },
  async cancel() {
    timers.forEach(clearTimeout);
    timers = [];
    handlers?.onDone({ source: current, count: 0, elapsedMs: 0, errors: ["Scan annulé."] });
  },
  csv(devices: Device[]) {
    const head = "ip;mac;digi;fabricant;modele;firmware;masque;passerelle;dhcp;nom_hote;ports_ouverts;source";
    const esc = (v: unknown) => {
      const s = v == null ? "" : String(v);
      return /[;"\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
    };
    const rows = devices.map((d) =>
      [d.ip, d.mac, d.isDigi ? "oui" : "non", d.vendor === "moxa" ? "Moxa" : d.isDigi ? "Digi" : "", d.model, d.firmware, d.netmask, d.gateway, d.dhcp == null ? "" : d.dhcp ? "oui" : "non", d.hostname, (d.openPorts ?? []).join(" "), d.source]
        .map(esc)
        .join(";"),
    );
    return [head, ...rows].join("\r\n") + "\r\n";
  },
};
