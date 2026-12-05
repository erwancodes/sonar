import { useEffect, useRef, useState } from "react";
import type { Device, NetInterface, Source } from "../lib/types";
import { ipToNumber, vendorOf, VENDOR_LABEL } from "../lib/types";
import { copyText } from "../lib/api";

type Props = {
  device: Device;
  interfaces: NetInterface[];
  outside: boolean;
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

const FOUND_BY: Record<Source, string> = {
  addp: "Découverte ADDP",
  moxa: "Recherche Moxa (UDP 4800)",
  scan: "Scan réseau",
  arp: "Recherche hors plage (ARP)",
};

const numberToIp = (n: number) => [24, 16, 8, 0].map((s) => (n >>> s) & 255).join(".");

/** Une IP libre dans la plage de l'appareil, pour l'ajouter à la carte réseau du PC. */
function aliasFor(ip: string, mask: string): string {
  const n = ipToNumber(ip);
  const m = ipToNumber(mask);
  const net = (n & m) >>> 0;
  const bcast = (net | (~m >>> 0)) >>> 0;
  for (const cand of [bcast - 5, bcast - 4, net + 200, net + 2]) {
    if (cand > net && cand < bcast && cand !== n) return numberToIp(cand);
  }
  return numberToIp(n === bcast - 1 ? n - 1 : n + 1);
}

export function DetailPanel({ device: d, interfaces, outside, onClose, onOpen }: Props) {
  const via = interfaces.find((i) => i.name === d.via) ?? interfaces[0];
  const len = prefixLen(d.netmask);
  const vendor = vendorOf(d);
  // Masque de l'appareil s'il le donne, sinon /24 (sauf lien local en /16).
  const mask = d.netmask && d.netmask !== "0.0.0.0" ? d.netmask : d.ip.startsWith("169.254.") ? "255.255.0.0" : "255.255.255.0";
  const alias = aliasFor(d.ip, mask);
  const netsh = via ? `netsh interface ipv4 add address "${via.name}" ${alias} ${mask}` : null;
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
    ["Trouvé par", FOUND_BY[d.source]],
  ];

  return (
    <aside className="panel tile" aria-label={`Détail de ${d.ip}`}>
      <div className="panel__head">
        <div>
          <p className={`panel__ip${d.ip.length > 12 ? " panel__ip--long" : ""}`}>{d.ip}</p>
          <p className="panel__model">
            {vendor !== "other" && <span className={`dot dot--${vendor}`} aria-hidden="true" />}
            {d.model ?? (vendor !== "other" ? `Appareil ${VENDOR_LABEL[vendor]}` : "Appareil réseau")}
          </p>
        </div>
        <button ref={closeRef} type="button" className="link-button" onClick={onClose}>
          Fermer
        </button>
      </div>

      {outside && (
        <section className="panel__note" aria-label="Appareil hors de votre plage">
          <p className="panel__note-title">Hors de votre plage</p>
          <p>
            Cet appareil est en <span className="num">{d.ip}{len != null ? `/${len}` : ""}</span>
            {via ? (
              <>
                , votre carte {via.name} en <span className="num">{via.ip}/{via.prefixLen}</span>
              </>
            ) : null}
            . Sonar le voit, mais votre navigateur ne peut pas l'ouvrir tant que les deux ne sont pas dans la même plage.
          </p>
          {netsh && (
            <>
              <p>
                Pour l'ouvrir, ajoutez une seconde IP à votre carte, dans une invite de commandes lancée en administrateur. Votre IP actuelle ne change pas.
              </p>
              <code className="panel__cmd num">{netsh}</code>
              <div className="panel__copy">
                <CopyButton text={netsh} label="Copier" />
                <CopyButton
                  text={`netsh interface ipv4 delete address "${via!.name}" ${alias}`}
                  label="Copier pour annuler"
                />
              </div>
            </>
          )}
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
