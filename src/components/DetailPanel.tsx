import { useEffect, useRef, useState } from "react";
import type { Device } from "../lib/types";
import { copyText } from "../lib/api";

type Props = {
  device: Device;
  onClose: () => void;
  onOpen: (d: Device) => void;
};

function CopyButton({ text, label }: { text: string; label: string }) {
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      className="btn btn--quiet"
      onClick={async () => {
        await copyText(text);
        setDone(true);
        window.setTimeout(() => setDone(false), 1400);
      }}
    >
      {done ? "Copié" : label}
    </button>
  );
}

export function DetailPanel({ device: d, onClose, onOpen }: Props) {
  const closeRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    closeRef.current?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [d.ip, onClose]);

  const rows: Array<[string, React.ReactNode]> = [
    ["Adresse MAC", d.mac],
    ["Masque", d.netmask],
    ["Passerelle", d.gateway],
    ["DNS", d.dns],
    ["DHCP", d.dhcp == null ? null : d.dhcp ? "Activé" : "Désactivé, IP fixe"],
    ["Nom d'hôte", d.hostname],
    ["Firmware", d.firmware],
    ["Ports ouverts", d.openPorts?.length ? d.openPorts.join(", ") : null],
    ["Latence", d.latencyMs != null ? `${d.latencyMs} ms` : null],
    ["Interface", d.via],
    ["Trouvé par", d.source === "addp" ? "Découverte ADDP" : "Scan réseau"],
  ];

  return (
    <aside className="panel tile" aria-label={`Détail de ${d.ip}`}>
      <div className="panel__head">
        <div>
          <p className="panel__ip">{d.ip}</p>
          <p className="panel__model">
            {d.isDigi && <span className="dot" aria-hidden="true" />}
            {d.model ?? (d.isDigi ? "Appareil Digi" : "Appareil réseau")}
          </p>
        </div>
        <button ref={closeRef} type="button" className="link-button" onClick={onClose}>
          Fermer
        </button>
      </div>

      <dl className="panel__list">
        {rows
          .filter(([, v]) => v != null && v !== "")
          .map(([k, v]) => (
            <div key={k} className="panel__item">
              <dt>{k}</dt>
              <dd className="num">{v}</dd>
            </div>
          ))}
      </dl>

      <div className="panel__actions">
        <button type="button" className="btn btn--accent" onClick={() => onOpen(d)}>
          Ouvrir l'interface web
        </button>
        <div className="panel__copy">
          <CopyButton text={d.ip} label="Copier l'IP" />
          {d.mac && <CopyButton text={d.mac} label="Copier la MAC" />}
        </div>
      </div>
    </aside>
  );
}
