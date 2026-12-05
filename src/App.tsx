import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { RunButton } from "./components/RunButton";
import { DeviceTable, type Column } from "./components/DeviceTable";
import { DetailPanel } from "./components/DetailPanel";
import { AboutDialog, SettingsDialog } from "./components/Dialogs";
import { UpdateCard, useUpdater } from "./components/Update";
import * as api from "./lib/api";
import {
  countRanges,
  DEFAULT_RANGES,
  COMMON_RANGES,
  MAX_DEEP_ADDRESSES,
  DEFAULT_SETTINGS,
  deviceKey,
  homeInterface,
  normalizeMac,
  storeOf,
  vendorOf,
  VENDOR_LABEL,
  type Device,
  type NetInterface,
  type ScanDone,
  type ScanProgress,
  type Settings,
  type Store,
} from "./lib/types";

const VERSION = __APP_VERSION__;
const NPCAP_URL = "https://npcap.com/#download";
type Tab = "digi" | "scan" | "deep";
const STORE: Record<Tab, Store> = { digi: "addp", scan: "scan", deep: "arp" };

function loadSettings(): Settings {
  try {
    const saved: Partial<Settings> = JSON.parse(localStorage.getItem("sonar.settings") ?? "{}");
    // v0.3 : l'ancien défaut (un /16 par plage) passe à tout l'espace privé.
    if (saved.deepRanges === COMMON_RANGES) saved.deepRanges = DEFAULT_RANGES;
    return { ...DEFAULT_SETTINGS, ...saved };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

const secs = (ms: number) => `${(ms / 1000).toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`;
const plural = (n: number, one: string, many: string) => `${n} ${n > 1 ? many : one}`;
const stamp = () => new Date().toISOString().slice(0, 16).replace("T", "_").replace(":", "h");

const vendorColumn = (width: string): Column => ({
  id: "vendor",
  label: "Marque",
  value: (d) => VENDOR_LABEL[vendorOf(d)],
  render: (d) => {
    const v = vendorOf(d);
    return v === "other" ? <span className="na">—</span> : <span className={`vendor vendor--${v}`}>{VENDOR_LABEL[v]}</span>;
  },
  width,
});

const duration = (n: number, pps: number) => {
  const s = Math.ceil(n / pps);
  if (s < 90) return `${s} s`;
  const min = Math.round(s / 60);
  return min < 90 ? `${min} min` : `${Math.floor(min / 60)} h ${String(min % 60).padStart(2, "0")}`;
};

// Le tableau Digi met en avant la question qui compte : l'appareil est-il joignable depuis ce PC ?
function makeDigiColumns(isOutside: (d: Device) => boolean, compact: boolean): Column[] {
  const range: Column = {
    id: "range",
    label: "Plage",
    value: (d) => (isOutside(d) ? "Hors plage" : "Votre réseau"),
    render: (d) => (isOutside(d) ? <span className="tag tag--out">Hors plage</span> : <span className="tag">Votre réseau</span>),
    width: compact ? "30%" : "128px",
  };
  if (compact) {
    // Panneau ouvert : le détail montre déjà le reste, le tableau garde l'essentiel.
    return [
      { id: "ip", label: "Adresse IP", value: (d) => d.ip, numeric: true, width: "30%" },
      range,
      { id: "model", label: "Modèle", value: (d) => d.model ?? VENDOR_LABEL[vendorOf(d)] },
    ];
  }
  return [
    { id: "ip", label: "Adresse IP", value: (d) => d.ip, numeric: true, width: "166px" },
    range,
    vendorColumn("84px"),
    { id: "model", label: "Modèle", value: (d) => d.model },
    { id: "mac", label: "MAC", value: (d) => d.mac, numeric: true, width: "164px" },
    { id: "dhcp", label: "DHCP", value: (d) => (d.dhcp == null ? null : d.dhcp ? "Oui" : "Non"), width: "72px" },
    { id: "firmware", label: "Firmware", value: (d) => d.firmware },
    { id: "hostname", label: "Nom", value: (d) => d.hostname },
  ];
}

const scanColumns: Column[] = [
  { id: "ip", label: "Adresse IP", value: (d) => d.ip, numeric: true, width: "15%" },
  { id: "mac", label: "MAC", value: (d) => d.mac, numeric: true, width: "19%" },
  {
    id: "kind",
    label: "Type",
    value: (d) => VENDOR_LABEL[vendorOf(d)] || d.hostname || "",
    render: (d) => {
      const v = vendorOf(d);
      return v !== "other" ? <span className={`vendor vendor--${v}`}>{VENDOR_LABEL[v]}</span> : d.hostname ?? <span className="na">—</span>;
    },
    width: "14%",
  },
  { id: "ports", label: "Ports ouverts", value: (d) => (d.openPorts ?? []).join(", "), numeric: true },
  { id: "latency", label: "Latence", value: (d) => d.latencyMs, render: (d) => (d.latencyMs != null ? `${d.latencyMs} ms` : <span className="na">—</span>), numeric: true, width: "11%" },
];

function makeDeepColumns(isOutside: (d: Device) => boolean, compact: boolean): Column[] {
  const range: Column = {
    id: "range",
    label: "Plage",
    value: (d) => (isOutside(d) ? "Hors plage" : "Votre réseau"),
    render: (d) => (isOutside(d) ? <span className="tag tag--out">Hors plage</span> : <span className="tag">Votre réseau</span>),
    width: compact ? "30%" : "128px",
  };
  const ip: Column = { id: "ip", label: "Adresse IP", value: (d) => d.ip, numeric: true, width: compact ? "34%" : "15%" };
  if (compact) return [ip, range, vendorColumn("auto")];
  return [ip, range, vendorColumn("12%"), { id: "mac", label: "MAC", value: (d) => d.mac, numeric: true, width: "21%" }, { id: "via", label: "Vu par", value: (d) => d.via }];
}

export default function App() {
  const [tab, setTab] = useState<Tab>("digi");
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [interfaces, setInterfaces] = useState<NetInterface[]>([]);
  const [devices, setDevices] = useState<Record<Store, Map<string, Device>>>({ addp: new Map(), scan: new Map(), arp: new Map() });
  const [running, setRunning] = useState<Store | null>(null);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [done, setDone] = useState<Partial<Record<Store, ScanDone>>>({});
  const [npcap, setNpcap] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [prefix, setPrefix] = useState("");
  // Hors plage : MAC à trouver (saisie) et celle du balayage en cours.
  const [targetMac, setTargetMac] = useState("");
  const [hunting, setHunting] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"settings" | "about" | null>(null);
  const [exported, setExported] = useState<string | null>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  const updater = useUpdater(settings.autoUpdate);

  // Thème
  useEffect(() => {
    localStorage.setItem("sonar.settings", JSON.stringify(settings));
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const forced = api.isTauri ? null : new URLSearchParams(location.search).get("theme");
      document.documentElement.dataset.theme =
        forced === "light" || forced === "dark" ? forced : settings.theme === "system" ? (mq.matches ? "dark" : "light") : settings.theme;
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [settings]);

  // Interfaces et préfixe par défaut
  useEffect(() => {
    api.npcapStatus().then(setNpcap);
    api.listInterfaces().then((list) => {
      setInterfaces(list);
      setPrefix((p) => p || (list.find((i) => i.ip === settings.interfaceIp) ?? list.find((i) => !i.linkLocal) ?? list[0])?.prefix || "192.168.1");
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Événements du backend
  useEffect(() => {
    let off: (() => void) | undefined;
    let alive = true;
    api
      .subscribe({
        onDevice: (d) =>
          setDevices((prev) => {
            const store = storeOf(d.source);
            const next = new Map(prev[store]);
            const key = deviceKey(d);
            next.set(key, { ...next.get(key), ...d });
            return { ...prev, [store]: next };
          }),
        onProgress: (p) => setProgress(p),
        onDone: (r) => {
          setDone((prev) => ({ ...prev, [storeOf(r.source)]: r }));
          setRunning(null);
          // MAC recherchée trouvée : on ouvre directement sa fiche.
          if (r.found) setSelected(r.found);
        },
      })
      .then((u) => (alive ? (off = u) : u()));
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  // Raccourcis : Ctrl+F filtre, Ctrl+E export
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        filterRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const source = STORE[tab];
  const list = useMemo(() => [...devices[source].values()], [devices, source]);
  const selectedDevice = selected ? devices[source].get(selected) ?? null : null;
  const lastDone = done[source];
  const activeIfaces = settings.interfaceIp ? interfaces.filter((i) => i.ip === settings.interfaceIp) : interfaces;

  const discover = useCallback(async () => {
    if (running) return;
    setError(null);
    setSelected(null);
    setDevices((p) => ({ ...p, addp: new Map() }));
    setDone((p) => ({ ...p, addp: undefined }));
    setRunning("addp");
    try {
      await api.discoverDigi(settings.addpTimeoutMs, settings.interfaceIp);
    } catch (e) {
      setError(String(e));
      setRunning(null);
    }
  }, [running, settings]);

  const scan = useCallback(async () => {
    if (running === "scan") {
      await api.cancelScan();
      return;
    }
    if (running) return;
    setError(null);
    setSelected(null);
    setDevices((p) => ({ ...p, scan: new Map() }));
    setDone((p) => ({ ...p, scan: undefined }));
    setProgress({ done: 0, total: 254 });
    setRunning("scan");
    try {
      await api.scanSubnet(prefix, settings.scanTimeoutMs);
    } catch (e) {
      setError(String(e));
      setRunning(null);
      setProgress(null);
    }
  }, [running, prefix, settings]);

  const deep = useCallback(async () => {
    if (running === "arp") {
      await api.cancelScan();
      return;
    }
    if (running) return;
    setError(null);
    setSelected(null);
    setDevices((p) => ({ ...p, arp: new Map() }));
    setDone((p) => ({ ...p, arp: undefined }));
    setProgress({ done: 0, total: countRanges(settings.deepRanges) ?? 0 });
    setRunning("arp");
    const mac = normalizeMac(targetMac);
    setHunting(mac);
    try {
      await api.deepScan(settings.deepRanges, settings.deepPps, settings.interfaceIp, mac);
    } catch (e) {
      setError(String(e));
      setRunning(null);
      setProgress(null);
    }
  }, [running, settings, targetMac]);

  // Captures du README, en mode démo seulement : ?shot=digi | scan | deep | panel[&ip=...], &theme=light | dark
  const shot = useRef(api.isTauri ? null : new URLSearchParams(location.search).get("shot"));
  if (shot.current) document.documentElement.classList.add("still");
  useEffect(() => {
    const s = shot.current;
    if (!s || !prefix) return;
    if (s === "scan") {
      shot.current = null;
      setTab("scan");
      void scan();
    } else if (s === "deep") {
      shot.current = null;
      setTab("deep");
      void deep();
    } else if (s === "digi" || s === "panel") {
      shot.current = s === "panel" ? "select" : null;
      void discover();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [prefix]);
  useEffect(() => {
    if (shot.current === "select" && done.addp) {
      shot.current = null;
      const ip = new URLSearchParams(location.search).get("ip");
      const keys = [...devices.addp.entries()];
      const pick = keys.find(([, d]) => d.ip === ip)?.[0] ?? keys[0]?.[0];
      if (pick) setSelected(pick);
    }
  }, [done.addp, devices.addp]);

  const openDevice = (d: Device) => api.openUrl(`http://${d.ip}`);

  const doExport = async () => {
    const shown = filter.trim() ? list.filter((d) => JSON.stringify(d).toLowerCase().includes(filter.trim().toLowerCase())) : list;
    try {
      const path = await api.exportCsv(shown, `sonar-${tab === "digi" ? "decouverte" : tab === "deep" ? "hors-plage" : prefix}-${stamp()}.csv`);
      if (path) {
        setExported(path);
        window.setTimeout(() => setExported(null), 3000);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const switchTab = (t: Tab) => {
    setTab(t);
    setSelected(null);
    setFilter("");
  };


  const digiCount = list.filter((d) => vendorOf(d) === "digi").length;
  const moxaCount = list.filter((d) => vendorOf(d) === "moxa").length;
  const isOutside = (d: Device) => (d.offSubnet != null ? d.offSubnet : !homeInterface(d.ip, interfaces));
  const deepTotal = countRanges(settings.deepRanges);
  const outside = list.filter(isOutside).length;
  const isRunning = running === source;
  const hasRun = isRunning || !!lastDone;
  const dash = "–";

  const title = tab === "digi" ? "Digi et Moxa" : tab === "deep" ? "Hors plage" : "Scan réseau";
  const status =
    tab === "digi"
      ? isRunning
        ? `Écoute ADDP et Moxa en cours sur ${plural(activeIfaces.length, "interface", "interfaces")}…`
        : lastDone
          ? `${plural(list.length, "appareil trouvé", "appareils trouvés")} en ${secs(lastDone.elapsedMs)}, par broadcast sur ${plural(activeIfaces.length, "interface", "interfaces")}.`
          : "Aucune découverte lancée. Les requêtes Digi et Moxa partent sur toutes les interfaces actives."
      : tab === "deep"
        ? isRunning
          ? `${(progress?.done ?? 0).toLocaleString("fr-FR")} adresses sur ${(progress?.total ?? 0).toLocaleString("fr-FR")} interrogées en ARP…${hunting ? ` Arrêt dès que ${hunting} répond.` : ""}`
          : lastDone?.found
            ? `${lastDone.found} a répondu depuis ${list.find((d) => d.mac === lastDone.found)?.ip ?? "?"} : balayage arrêté après ${secs(lastDone.elapsedMs)}.`
          : lastDone
            ? `${plural(list.length, "appareil a répondu", "appareils ont répondu")}, dont ${outside} hors plage, en ${secs(lastDone.elapsedMs)}.`
            : "Une requête ARP vers chaque adresse des plages choisies, quelle que soit l'IP de ce PC."
      : isRunning
        ? `${progress?.done ?? 0} adresses sur 254 sondées sur ${prefix}.0/24…`
        : lastDone
          ? `${plural(list.length, "hôte actif", "hôtes actifs")} sur ${prefix}.0/24, scan terminé en ${secs(lastDone.elapsedMs)}.`
          : `Ping, ports TCP et table ARP sur les 254 adresses de ${prefix || "…"}.0/24.`;

  const kpis: Array<{ label: string; value: string | number; note: string }> =
    tab === "digi"
      ? [
          { label: "Digi", value: hasRun ? digiCount : dash, note: hasRun ? "par ADDP, dédoublonnés par MAC" : "pas encore d'écoute" },
          { label: "Moxa", value: hasRun ? moxaCount : dash, note: "par la recherche UDP 4800" },
          { label: "Hors de votre sous-réseau", value: hasRun ? outside : dash, note: "à mettre dans votre plage pour les ouvrir" },
          { label: "Durée d'écoute", value: lastDone ? secs(lastDone.elapsedMs) : dash, note: `${plural(activeIfaces.length, "interface", "interfaces")}, délai ${secs(settings.addpTimeoutMs)}` },
        ]
      : tab === "deep"
        ? [
            { label: "Hors plage", value: hasRun ? outside : dash, note: "IP sur aucune plage de ce PC" },
            { label: "Digi et Moxa", value: hasRun ? digiCount + moxaCount : dash, note: hasRun ? `${digiCount} Digi, ${moxaCount} Moxa, par leur MAC` : "reconnus par leur MAC" },
            {
              label: "Adresses interrogées",
              value: isRunning && progress ? progress.done.toLocaleString("fr-FR") : lastDone && deepTotal ? deepTotal.toLocaleString("fr-FR") : dash,
              note: deepTotal ? `${deepTotal.toLocaleString("fr-FR")} au total, ${settings.deepPps} par seconde` : "plages invalides",
            },
            { label: "Durée", value: lastDone ? secs(lastDone.elapsedMs) : dash, note: deepTotal ? `environ ${duration(deepTotal, settings.deepPps)} par carte` : "—" },
          ]
      : [
          { label: "Hôtes actifs", value: hasRun ? list.length : dash, note: "sur 254 adresses" },
          { label: "Digi et Moxa repérés", value: hasRun ? digiCount + moxaCount : dash, note: "par leur MAC" },
          {
            label: "Adresses sondées",
            value: isRunning && progress ? progress.done : lastDone ? 254 : dash,
            note: `de ${prefix || "…"}.1 à ${prefix || "…"}.254`,
          },
          { label: "Durée du scan", value: lastDone ? secs(lastDone.elapsedMs) : dash, note: `${settings.scanTimeoutMs} ms par hôte au plus` },
        ];

  return (
    <div className={`app${selectedDevice ? " app--panel" : ""}`}>
      <aside className="rail tile">
        <div className="brand">
          <svg className="brand__mark" viewBox="0 0 32 32" aria-hidden="true">
            <rect width="32" height="32" rx="8" />
            <circle className="brand__ring" cx="16" cy="16" r="11" />
            <circle className="brand__ring" cx="16" cy="16" r="6.5" />
            <circle className="brand__core" cx="16" cy="16" r="2.6" />
          </svg>
          <span className="brand__name">Sonar</span>
        </div>

        <nav className="nav" role="tablist" aria-label="Mode" aria-orientation="vertical">
          {(
            [
              ["digi", "Digi et Moxa", devices.addp.size],
              ["deep", "Hors plage", devices.arp.size],
              ["scan", "Scan réseau", devices.scan.size],
            ] as const
          ).map(([id, label, n]) => (
            <button key={id} role="tab" type="button" aria-selected={tab === id} className="nav__item" onClick={() => switchTab(id)}>
              <span>{label}</span>
              <span className="nav__count num">{n}</span>
            </button>
          ))}
        </nav>

        <section className="rail__section" aria-label="Interfaces réseau">
          <h2 className="rail__title">Interfaces de ce PC</h2>
          <ul className="ifaces">
            {interfaces.map((i) => {
              const used = !settings.interfaceIp || settings.interfaceIp === i.ip;
              return (
                <li key={i.ip} className="iface" data-used={used || undefined}>
                  <span className="iface__name">{i.name}</span>
                  <span className="iface__ip num">
                    {i.ip}/{i.prefixLen}
                  </span>
                </li>
              );
            })}
            {interfaces.length === 0 && <li className="iface iface--none">Aucune interface active</li>}
          </ul>
        </section>

        <div className="rail__foot">
          <UpdateCard updater={updater} />
          {!api.isTauri && !new URLSearchParams(location.search).has("shot") && (
            <p className="rail__note">Mode démo : appareils fictifs, aucun accès réseau.</p>
          )}
          <button type="button" className="rail__link" onClick={() => setDialog("settings")}>
            Paramètres
          </button>
          <button type="button" className="rail__link" onClick={() => setDialog("about")}>
            À propos
          </button>
        </div>
      </aside>

      <main className="board" key={tab}>
        <header className="board__head">
          <div className="tile tile--title">
            <h1 className="title">{title}</h1>
            <p className="status" aria-live="polite">
              {status}
            </p>
          </div>

          <div className="tile tile--action">
            {tab === "digi" ? (
              <>
                <p className="action__text">
                  ADDP vers 224.0.5.128 (UDP 2362) pour les Digi, recherche UDP 4800 pour les Moxa. Ils répondent même avec une IP hors de votre plage.
                </p>
                <RunButton
                  label={lastDone ? "Relancer la découverte" : "Découvrir Digi et Moxa"}
                  runningLabel="Écoute en cours…"
                  running={running === "addp"}
                  onClick={discover}
                  durationMs={settings.addpTimeoutMs}
                />
              </>
            ) : tab === "deep" ? (
              <DeepForm
                ranges={settings.deepRanges}
                setRanges={(r) => setSettings((s) => ({ ...s, deepRanges: r }))}
                total={deepTotal}
                pps={settings.deepPps}
                mac={targetMac}
                setMac={setTargetMac}
                npcap={npcap}
                running={running === "arp"}
                progress={progress}
                onRun={deep}
              />
            ) : (
              <ScanForm prefix={prefix} setPrefix={setPrefix} interfaces={interfaces} running={running === "scan"} progress={progress} onScan={scan} />
            )}
          </div>
        </header>

        <div className="kpis">
          {kpis.map((k) => (
            <div key={k.label} className="tile kpi">
              <p className="kpi__label">{k.label}</p>
              <p className="kpi__value num">{k.value}</p>
              <p className="kpi__note">{k.note}</p>
            </div>
          ))}
        </div>

        <section className="tile tile--table" aria-label="Inventaire">
          <div className="toolbar">
            <h2 className="toolbar__title">
              Inventaire <span className="toolbar__count num">{list.length}</span>
            </h2>
            <label className="search">
              <span className="sr-only">Filtrer</span>
              <input ref={filterRef} type="search" placeholder="Filtrer par IP, MAC, modèle…  Ctrl+F" value={filter} onChange={(e) => setFilter(e.target.value)} />
            </label>
            <button type="button" className="btn btn--line" onClick={doExport} disabled={!list.length}>
              {exported ? "Exporté" : "Exporter en CSV"}
            </button>
          </div>

          {tab !== "digi" && running === source && progress && progress.total > 0 && (
            <div className="progress" role="progressbar" aria-label="Avancement du scan" aria-valuemin={0} aria-valuemax={progress.total} aria-valuenow={progress.done}>
              <span style={{ transform: `scaleX(${progress.done / progress.total})` }} />
            </div>
          )}
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}

          {list.length > 0 ? (
            <DeviceTable
              devices={list}
              columns={tab === "digi" ? makeDigiColumns(isOutside, !!selectedDevice) : tab === "deep" ? makeDeepColumns(isOutside, !!selectedDevice) : scanColumns}
              filter={filter}
              selectedKey={selected}
              onSelect={(d) => setSelected(deviceKey(d))}
              onOpen={openDevice}
              caption={tab === "digi" ? "Appareils Digi et Moxa découverts" : tab === "deep" ? "Appareils qui ont répondu en ARP" : `Hôtes actifs sur ${prefix}.0/24`}
            />
          ) : (
            <EmptyState
              tab={tab}
              running={isRunning}
              lastDone={lastDone}
              prefix={prefix}
              onRetry={tab === "digi" ? discover : tab === "deep" ? deep : scan}
              onScanTab={() => switchTab("deep")}
            />
          )}
        </section>
      </main>

      {selectedDevice && (
        <DetailPanel device={selectedDevice} interfaces={interfaces} outside={isOutside(selectedDevice)} onClose={() => setSelected(null)} onOpen={openDevice} />
      )}

      {dialog === "settings" && (
        <SettingsDialog
          settings={settings}
          interfaces={interfaces}
          onChange={(s) => {
            setSettings(s);
            const iface = interfaces.find((i) => i.ip === s.interfaceIp);
            if (iface && s.interfaceIp !== settings.interfaceIp) setPrefix(iface.prefix);
          }}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog === "about" && <AboutDialog version={VERSION} updater={updater} onClose={() => setDialog(null)} />}
    </div>
  );
}

type EmptyProps = {
  tab: Tab;
  running: boolean;
  lastDone: ScanDone | undefined;
  prefix: string;
  onRetry: () => void;
  onScanTab: () => void;
};

function EmptyState({ tab, running, lastDone, prefix, onRetry, onScanTab }: EmptyProps) {
  if (running) {
    return (
      <div className="empty">
        <h2 className="empty__title">{tab === "digi" ? "Écoute des réponses…" : tab === "deep" ? "Interrogation des plages…" : "Sondage des 254 adresses…"}</h2>
        <p className="empty__text">Les appareils s'ajoutent au tableau dès qu'ils répondent.</p>
      </div>
    );
  }

  if (lastDone && lastDone.count === 0) {
    return (
      <div className="empty">
        <h2 className="empty__title">{tab === "digi" ? "Aucun Digi ni Moxa n'a répondu" : tab === "deep" ? "Aucune réponse ARP" : "Aucun hôte actif"}</h2>
        <p className="empty__text">
          {tab === "digi"
            ? `Rien en ${secs(lastDone.elapsedMs)}. Certains Digi ne répondent pas à ADDP, ou la box ne relaie pas ces requêtes en Wi-Fi. La recherche hors plage interroge chaque adresse en ARP : un appareil y répond même s'il est dans une autre plage.`
            : tab === "deep"
              ? "Personne n'a répondu sur ces plages. Branchez le PC en câble sur le même switch que l'appareil, ou ajoutez la plage de son IP d'usine (192.168.127.0/24 chez Moxa)."
              : `Personne n'a répondu sur ${prefix}.1 à .254. Vérifiez le préfixe, ou que ce PC est bien branché sur ce réseau.`}
        </p>
        {lastDone.errors.length > 0 && (
          <ul className="errors">
            {lastDone.errors.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        )}
        <div className="empty__actions">
          <button type="button" className="btn btn--accent" onClick={onRetry}>
            Relancer
          </button>
          {tab === "digi" && (
            <button type="button" className="btn btn--line" onClick={onScanTab}>
              Chercher hors plage
            </button>
          )}
        </div>
      </div>
    );
  }

  const steps =
    tab === "digi"
      ? [
          ["Deux requêtes par carte réseau", "ADDP pour les Digi (UDP 2362) et la recherche Moxa (UDP 4800), en broadcast sur chaque interface active."],
          ["Les appareils répondent", "Les Digi donnent IP, MAC, modèle, firmware et configuration. Les Moxa donnent leur IP et leur MAC, même hors de votre plage."],
          ["Vous agissez", "Cliquez sur une ligne pour le détail, ouvrez l'interface web ou copiez l'adresse. Exportez la liste en CSV pour Excel."],
        ]
      : tab === "deep"
        ? [
            ["Une question par adresse", "Sonar demande en ARP « qui a cette IP ? » pour chaque adresse des plages, directement sur la carte réseau, sans route ni passerelle."],
            ["Tout appareil branché répond", "L'ARP passe sous l'IP : un Digi en 10.0.0.20 répond à un PC en 192.168.1.13, s'ils partagent le même câble ou switch."],
            ["Vous le rendez joignable", "Ouvrez la ligne : Sonar donne la commande pour ajouter une IP de sa plage à votre carte, le temps de le configurer."],
          ]
      : [
          ["254 adresses à la fois", `Ping ICMP de ${prefix || "…"}.1 à ${prefix || "…"}.254, toutes les adresses en parallèle.`],
          ["Ports et MAC", "Test des ports TCP 80, 443, 22 et 23, puis lecture de la table ARP de Windows pour les adresses MAC."],
          ["Digi et Moxa ressortent", "Les MAC Digi (00:40:9D) et Moxa (00:90:E8) sont marquées d'un point dans la liste."],
        ];

  return (
    <div className="empty">
      <h2 className="empty__title">
        {tab === "digi" ? "Le tableau se remplit au fil des réponses" : tab === "deep" ? "Trouver un appareil dont on ne connaît pas l'IP" : "Un /24 entier en moins de cinq secondes"}
      </h2>
      <ol className="steps">
        {steps.map(([head, text], i) => (
          <li key={head} className="step">
            <span className="step__n num">{i + 1}</span>
            <span className="step__head">{head}</span>
            <span className="step__text">{text}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

type ScanFormProps = {
  prefix: string;
  setPrefix: (p: string) => void;
  interfaces: NetInterface[];
  running: boolean;
  progress: ScanProgress | null;
  onScan: () => void;
};

function ScanForm({ prefix, setPrefix, interfaces, running, progress, onScan }: ScanFormProps) {
  const valid = /^\s*\d{1,3}\.\d{1,3}\.\d{1,3}\.?\s*$/.test(prefix) && prefix.split(".").slice(0, 3).every((o) => Number(o) <= 255);
  const subnets = interfaces.filter((i, idx, a) => a.findIndex((j) => j.prefix === i.prefix) === idx).slice(0, 4);
  return (
    <form
      className="scan-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (valid || running) onScan();
      }}
    >
      <div className="scan-form__row">
        <label className="prefix">
          <span className="sr-only">Préfixe du sous-réseau</span>
          <input
            value={prefix}
            onChange={(e) => setPrefix(e.target.value.replace(/[^\d.]/g, ""))}
            inputMode="decimal"
            spellCheck={false}
            aria-invalid={!valid}
            disabled={running}
          />
          <span className="prefix__suffix num" aria-hidden="true">
            .1 – .254
          </span>
        </label>
        <RunButton type="submit" label="Scanner" runningLabel="Arrêter" running={running} disabled={!valid && !running} progress={running && progress ? progress.done / progress.total : null} />
      </div>
      {!valid ? (
        <p className="scan-form__hint">Trois nombres séparés par des points, par exemple 192.168.1</p>
      ) : (
        subnets.length > 0 && (
          <div className="chips" aria-label="Sous-réseaux de ce PC">
            {subnets.map((i) => (
              <button key={i.ip} type="button" className="chip" aria-pressed={prefix === i.prefix} disabled={running} onClick={() => setPrefix(i.prefix)}>
                {i.name} <span className="num">{i.prefix}</span>
              </button>
            ))}
          </div>
        )
      )}
    </form>
  );
}

type DeepFormProps = {
  ranges: string;
  setRanges: (r: string) => void;
  total: number | null;
  pps: number;
  mac: string;
  setMac: (m: string) => void;
  npcap: string | null;
  running: boolean;
  progress: ScanProgress | null;
  onRun: () => void;
};

const PRESETS: Array<[string, string]> = [
  ["Tout le privé", DEFAULT_RANGES],
  ["Courantes", COMMON_RANGES],
  ["Usine Moxa", "192.168.127.0/24"],
  ["Lien local", "169.254.0.0/16"],
];

function DeepForm({ ranges, setRanges, total, pps, mac, setMac, npcap, running, progress, onRun }: DeepFormProps) {
  if (npcap) {
    return (
      <div className="scan-form">
        <p className="action__text">
          La recherche hors plage parle ARP directement à la carte réseau. Il lui faut Npcap, le pilote de capture gratuit utilisé par Wireshark. Cochez « WinPcap API-compatible
          Mode » à l'installation, puis relancez Sonar.
        </p>
        <RunButton label="Télécharger Npcap" running={false} onClick={() => api.openUrl(NPCAP_URL)} />
      </div>
    );
  }
  const rangesValid = total != null && total <= MAX_DEEP_ADDRESSES;
  const macValid = !mac.trim() || normalizeMac(mac) != null;
  const valid = rangesValid && macValid;
  return (
    <form
      className="scan-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (valid || running) onRun();
      }}
    >
      <div className="scan-form__row">
        <label className="prefix prefix--wide">
          <span className="sr-only">Plages à interroger</span>
          <input value={ranges} onChange={(e) => setRanges(e.target.value)} spellCheck={false} aria-invalid={!rangesValid} disabled={running} />
        </label>
        <RunButton
          type="submit"
          label="Chercher"
          runningLabel="Arrêter"
          running={running}
          disabled={!valid && !running}
          progress={running && progress && progress.total ? progress.done / progress.total : null}
        />
      </div>
      <label className="prefix prefix--wide prefix--mac">
        <span className="sr-only">MAC recherchée, facultatif : le balayage s'arrête dès qu'elle répond</span>
        <input
          value={mac}
          onChange={(e) => setMac(e.target.value)}
          placeholder="MAC recherchée (facultatif) : arrêt dès qu'elle répond"
          spellCheck={false}
          autoComplete="off"
          aria-invalid={!macValid}
          disabled={running}
        />
      </label>
      {!macValid ? (
        <p className="scan-form__hint">Une MAC sur 12 caractères hexadécimaux, par exemple 00:40:9D:12:34:56 ou 00-40-9d-12-34-56.</p>
      ) : !rangesValid ? (
        <p className="scan-form__hint">Des plages séparées par des virgules : 10.0.0.0/16, 192.168.127.0/24 ou 10.1.1.1-10.1.1.50. 33 millions d'adresses au plus (deux /8).</p>
      ) : (
        <div className="chips" aria-label="Plages prêtes à l'emploi">
          {PRESETS.map(([label, value]) => (
            <button key={label} type="button" className="chip" aria-pressed={ranges === value} disabled={running} onClick={() => setRanges(value)}>
              {label}
            </button>
          ))}
          <span className="chips__note num">
            {total!.toLocaleString("fr-FR")} adresses, {mac.trim() ? "au plus" : "environ"} {duration(total!, pps)}
          </span>
        </div>
      )}
    </form>
  );
}
