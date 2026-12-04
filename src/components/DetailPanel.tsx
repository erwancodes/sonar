import { useEffect, useRef, useState } from "react";
import type { Device, NetInterface } from "../lib/types";
import { homeInterface } from "../lib/types";
import { copyText } from "../lib/api";

type Props = {
  device: Device;
  interfaces: NetInterface[];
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

function prefixLen(mask?: string): number | null {
  if (!mask) return null;
  const bits = mask.split(".").map(Number);
  if (bits.length !== 4 || bits.some((b) => Number.isNaN(b))) return null;
  return bits.reduce((n, b) => n + b.toString(2).split("1").length - 1, 0);
}

export function DetailPanel({ device: d, interfaces, onClose, onOpen }: Props) {
  const home = homeInterface(d.ip, interfaces);
  const via = interfaces.find((i) => i.name === d.via) ?? interfaces[0];
  const len = prefixLen(d.netmask);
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

      {!home && (
        <section className="panel__note" aria-label="Appareil hors de votre plage">
          <p className="panel__note-title">Hors de votre plage</p>
          <p>
            Ce Digi est en <span className="num">{d.ip}{len != null ? `/${len}` : ""}</span>
            {via ? (
              <>
                , votre carte {via.name} en <span className="num">{via.ip}/{via.prefixLen}</span>
              </>
            ) : null}
            . ADDP le trouve quand même, mais votre navigateur ne peut pas l'ouvrir tant que
            les deux ne sont pas dans la même plage.
          </p>
        </section>
      )}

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
