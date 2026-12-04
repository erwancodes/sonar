import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { RunButton } from "./components/RunButton";
import { DeviceTable, type Column } from "./components/DeviceTable";
import { DetailPanel } from "./components/DetailPanel";
import { AboutDialog, SettingsDialog } from "./components/Dialogs";
import * as api from "./lib/api";
import { DEFAULT_SETTINGS, deviceKey, homeInterface, type Device, type NetInterface, type ScanDone, type ScanProgress, type Settings, type Source } from "./lib/types";

const VERSION = "0.1.0";
type Tab = "digi" | "scan";

function loadSettings(): Settings {
  try {
    return { ...DEFAULT_SETTINGS, ...JSON.parse(localStorage.getItem("sonar.settings") ?? "{}") };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

const secs = (ms: number) => `${(ms / 1000).toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`;
const plural = (n: number, one: string, many: string) => `${n} ${n > 1 ? many : one}`;
const stamp = () => new Date().toISOString().slice(0, 16).replace("T", "_").replace(":", "h");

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
      { id: "model", label: "Modèle", value: (d) => d.model },
    ];
  }
  return [
    { id: "ip", label: "Adresse IP", value: (d) => d.ip, numeric: true, width: "132px" },
    range,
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
    value: (d) => (d.isDigi ? "Digi" : d.hostname ?? ""),
    render: (d) => (d.isDigi ? <span className="digi-word">Digi</span> : d.hostname ?? <span className="na">—</span>),
    width: "14%",
  },
  { id: "ports", label: "Ports ouverts", value: (d) => (d.openPorts ?? []).join(", "), numeric: true },
  { id: "latency", label: "Latence", value: (d) => d.latencyMs, render: (d) => (d.latencyMs != null ? `${d.latencyMs} ms` : <span className="na">—</span>), numeric: true, width: "11%" },
];

export default function App() {
  const [tab, setTab] = useState<Tab>("digi");
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [interfaces, setInterfaces] = useState<NetInterface[]>([]);
  const [devices, setDevices] = useState<Record<Source, Map<string, Device>>>({ addp: new Map(), scan: new Map() });
  const [running, setRunning] = useState<Source | null>(null);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [done, setDone] = useState<Partial<Record<Source, ScanDone>>>({});
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [prefix, setPrefix] = useState("");
  const [dialog, setDialog] = useState<"settings" | "about" | null>(null);
  const [exported, setExported] = useState<string | null>(null);
  const filterRef = useRef<HTMLInputElement>(null);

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
            const next = new Map(prev[d.source]);
            const key = deviceKey(d);
            next.set(key, { ...next.get(key), ...d });
            return { ...prev, [d.source]: next };
          }),
        onProgress: (p) => setProgress(p),
        onDone: (r) => {
          setDone((prev) => ({ ...prev, [r.source]: r }));
          setRunning(null);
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

  const source: Source = tab === "digi" ? "addp" : "scan";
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

  // Captures du README, en mode démo seulement : ?shot=digi | scan | panel, &theme=light | dark
  const shot = useRef(api.isTauri ? null : new URLSearchParams(location.search).get("shot"));
  if (shot.current) document.documentElement.classList.add("still");
  useEffect(() => {
    const s = shot.current;
    if (!s || !prefix) return;
    if (s === "scan") {
      shot.current = null;
      setTab("scan");
      void scan();
    } else if (s === "digi" || s === "panel") {
      shot.current = s === "panel" ? "select" : null;
      void discover();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [prefix]);
  useEffect(() => {
    if (shot.current === "select" && done.addp) {
      shot.current = null;
      const first = [...devices.addp.keys()][0];
      if (first) setSelected(first);
    }
  }, [done.addp, devices.addp]);

  const openDevice = (d: Device) => api.openUrl(`http://${d.ip}`);

  const doExport = async () => {
    const shown = filter.trim() ? list.filter((d) => JSON.stringify(d).toLowerCase().includes(filter.trim().toLowerCase())) : list;
    try {
      const path = await api.exportCsv(shown, `sonar-${tab === "digi" ? "digi" : prefix}-${stamp()}.csv`);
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


  const digiCount = list.filter((d) => d.isDigi).length;
  const isOutside = (d: Device) => !homeInterface(d.ip, interfaces);
  const outside = list.filter(isOutside).length;
  const isRunning = running === source;
  const hasRun = isRunning || !!lastDone;
  const dash = "–";

  const title = tab === "digi" ? "Appareils Digi" : "Scan réseau";
  const status =
    tab === "digi"
      ? isRunning
        ? `Écoute ADDP en cours sur ${plural(activeIfaces.length, "interface", "interfaces")}…`
        : lastDone
          ? `${plural(list.length, "appareil trouvé", "appareils trouvés")} en ${secs(lastDone.elapsedMs)}, par multicast sur ${plural(activeIfaces.length, "interface", "interfaces")}.`
          : "Aucune découverte lancée. La requête part sur toutes les interfaces actives."
      : isRunning
        ? `${progress?.done ?? 0} adresses sur 254 sondées sur ${prefix}.0/24…`
        : lastDone
          ? `${plural(list.length, "hôte actif", "hôtes actifs")} sur ${prefix}.0/24, scan terminé en ${secs(lastDone.elapsedMs)}.`
          : `Ping, ports TCP et table ARP sur les 254 adresses de ${prefix || "…"}.0/24.`;

  const kpis: Array<{ label: string; value: string | number; note: string }> =
    tab === "digi"
      ? [
          { label: "Appareils Digi", value: hasRun ? list.length : dash, note: hasRun ? "dédoublonnés par MAC" : "pas encore d'écoute" },
          { label: "Hors de votre sous-réseau", value: hasRun ? outside : dash, note: "joignables seulement par ADDP" },
          { label: "Interfaces écoutées", value: activeIfaces.length || dash, note: activeIfaces.map((i) => i.name).join(", ") || "aucune interface active" },
          { label: "Durée d'écoute", value: lastDone ? secs(lastDone.elapsedMs) : dash, note: `délai réglé à ${secs(settings.addpTimeoutMs)}` },
        ]
      : [
          { label: "Hôtes actifs", value: hasRun ? list.length : dash, note: "sur 254 adresses" },
          { label: "Digi repérés", value: hasRun ? digiCount : dash, note: "par leur MAC 00:40:9D" },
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
              ["digi", "Appareils Digi", devices.addp.size],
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
                  Requête ADDP en multicast vers 224.0.5.128, port UDP 2362. Les Digi répondent même avec une IP hors de votre plage.
                </p>
                <RunButton
                  label={lastDone ? "Relancer la découverte" : "Découvrir les Digi"}
                  runningLabel="Écoute en cours…"
                  running={running === "addp"}
                  onClick={discover}
                  durationMs={settings.addpTimeoutMs}
                />
              </>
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

          {tab === "scan" && running === "scan" && progress && (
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
              columns={tab === "digi" ? makeDigiColumns(isOutside, !!selectedDevice) : scanColumns}
              filter={filter}
              selectedKey={selected}
              onSelect={(d) => setSelected(deviceKey(d))}
              onOpen={openDevice}
              caption={tab === "digi" ? "Appareils Digi découverts par ADDP" : `Hôtes actifs sur ${prefix}.0/24`}
            />
          ) : (
            <EmptyState
              tab={tab}
              running={isRunning}
              lastDone={lastDone}
              prefix={prefix}
              onRetry={tab === "digi" ? discover : scan}
              onScanTab={() => switchTab("scan")}
            />
          )}
        </section>
      </main>

      {selectedDevice && <DetailPanel device={selectedDevice} interfaces={interfaces} onClose={() => setSelected(null)} onOpen={openDevice} />}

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
      {dialog === "about" && <AboutDialog version={VERSION} onClose={() => setDialog(null)} />}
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
        <h2 className="empty__title">{tab === "digi" ? "Écoute des réponses…" : "Sondage des 254 adresses…"}</h2>
        <p className="empty__text">Les appareils s'ajoutent au tableau dès qu'ils répondent.</p>
      </div>
    );
  }

  if (lastDone && lastDone.count === 0) {
    return (
      <div className="empty">
        <h2 className="empty__title">{tab === "digi" ? "Aucun Digi n'a répondu" : "Aucun hôte actif"}</h2>
        <p className="empty__text">
          {tab === "digi"
            ? `Rien en ${secs(lastDone.elapsedMs)}. Branchez de préférence le PC en câble sur le même switch que le Digi : en Wi-Fi, beaucoup de box ne relaient pas la requête ADDP (UDP 2362) vers leurs ports Ethernet. Vérifiez aussi que Sonar est autorisé dans le pare-feu Windows, réseaux publics compris. Le scan réseau, lui, repère les Digi de votre plage par leur MAC.`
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
              Passer au scan réseau
            </button>
          )}
        </div>
      </div>
    );
  }

  const steps =
    tab === "digi"
      ? [
          ["Une requête par carte réseau", "Sonar envoie la requête ADDP en multicast sur chaque interface active, puis la renvoie 250 ms plus tard."],
          ["Les Digi répondent", "Chacun donne son IP, sa MAC, son modèle, son firmware et sa configuration réseau, même hors de votre sous-réseau."],
          ["Vous agissez", "Cliquez sur une ligne pour le détail, ouvrez l'interface web ou copiez l'adresse. Exportez la liste en CSV pour Excel."],
        ]
      : [
          ["254 adresses à la fois", `Ping ICMP de ${prefix || "…"}.1 à ${prefix || "…"}.254, toutes les adresses en parallèle.`],
          ["Ports et MAC", "Test des ports TCP 80, 443, 22 et 23, puis lecture de la table ARP de Windows pour les adresses MAC."],
          ["Les Digi ressortent", "Les MAC du préfixe 00:40:9D sont marquées d'un point vert dans la liste."],
        ];

  return (
    <div className="empty">
      <h2 className="empty__title">{tab === "digi" ? "Le tableau se remplit au fil des réponses" : "Un /24 entier en moins de cinq secondes"}</h2>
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
