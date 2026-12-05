import { useEffect, useRef } from "react";
import type { NetInterface, Settings, Theme } from "../lib/types";
import { openUrl } from "../lib/api";
import { UpdateCheck, type Updater } from "./Update";

function Modal({ title, onClose, children }: { title: string; onClose: () => void; children: React.ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (el && !el.open) el.showModal();
  }, []);
  return (
    <dialog
      ref={ref}
      className="modal"
      aria-label={title}
      onClose={onClose}
      onClick={(e) => {
        if (e.target === ref.current) ref.current?.close();
      }}
    >
      <div className="modal__body">
        <div className="modal__head">
          <h2>{title}</h2>
          <button type="button" className="link-button" onClick={() => ref.current?.close()}>
            Fermer
          </button>
        </div>
        {children}
      </div>
    </dialog>
  );
}

type SettingsProps = {
  settings: Settings;
  interfaces: NetInterface[];
  onChange: (s: Settings) => void;
  onClose: () => void;
};

const THEMES: Array<[Theme, string]> = [
  ["system", "Système"],
  ["light", "Clair"],
  ["dark", "Sombre"],
];

export function SettingsDialog({ settings, interfaces, onChange, onClose }: SettingsProps) {
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => onChange({ ...settings, [k]: v });
  return (
    <Modal title="Paramètres" onClose={onClose}>
      <div className="form">
        <label className="field">
          <span className="field__label">Interface réseau</span>
          <select value={settings.interfaceIp} onChange={(e) => set("interfaceIp", e.target.value)}>
            <option value="">Toutes les interfaces actives</option>
            {interfaces.map((i) => (
              <option key={i.ip} value={i.ip}>
                {i.name}, {i.ip}/{i.prefixLen}
              </option>
            ))}
          </select>
          <span className="field__hint">La découverte et la recherche hors plage partent sur cette interface, et le scan reprend son sous-réseau.</span>
        </label>

        <label className="field">
          <span className="field__label">Écoute ADDP : {(settings.addpTimeoutMs / 1000).toLocaleString("fr-FR")} s</span>
          <input type="range" min={500} max={10000} step={500} value={settings.addpTimeoutMs} onChange={(e) => set("addpTimeoutMs", Number(e.target.value))} />
          <span className="field__hint">Deux secondes suffisent sur un réseau local. Montez si les appareils sont derrière un lien lent.</span>
        </label>

        <label className="field">
          <span className="field__label">Délai par hôte pendant le scan : {settings.scanTimeoutMs} ms</span>
          <input type="range" min={200} max={3000} step={100} value={settings.scanTimeoutMs} onChange={(e) => set("scanTimeoutMs", Number(e.target.value))} />
          <span className="field__hint">Ping, ports TCP et ARP partent en même temps pour les 254 adresses.</span>
        </label>

        <label className="field">
          <span className="field__label">Débit de la recherche hors plage : {settings.deepPps.toLocaleString("fr-FR")} requêtes ARP par seconde</span>
          <input type="range" min={500} max={20000} step={500} value={settings.deepPps} onChange={(e) => set("deepPps", Number(e.target.value))} />
          <span className="field__hint">Tout le privé (18 millions d'adresses) : 1 h 40 à 3 000, 15 min à 20 000. Les fins d'adresse courantes (.1, .254, .100…) passent en premier. En Wi-Fi, au-delà de 3 000 la borne perd des requêtes ; baissez aussi si le réseau est partagé avec des automates.</span>
        </label>

        <fieldset className="field">
          <legend className="field__label">Mises à jour</legend>
          <div className="segmented" role="radiogroup">
            {(
              [
                [true, "Vérifier au lancement"],
                [false, "Seulement à la demande"],
              ] as const
            ).map(([v, label]) => (
              <button key={label} type="button" role="radio" aria-checked={settings.autoUpdate === v} className="segmented__item" onClick={() => set("autoUpdate", v)}>
                {label}
              </button>
            ))}
          </div>
          <span className="field__hint">Sonar lit le numéro de la dernière version sur GitHub. Rien d'autre n'est envoyé.</span>
        </fieldset>

        <fieldset className="field">
          <legend className="field__label">Thème</legend>
          <div className="segmented" role="radiogroup">
            {THEMES.map(([v, label]) => (
              <button key={v} type="button" role="radio" aria-checked={settings.theme === v} className="segmented__item" onClick={() => set("theme", v)}>
                {label}
              </button>
            ))}
          </div>
        </fieldset>
      </div>
    </Modal>
  );
}

export function AboutDialog({ onClose, version, updater }: { onClose: () => void; version: string; updater: Updater }) {
  return (
    <Modal title="À propos de Sonar" onClose={onClose}>
      <div className="about">
        <p className="about__lead">
          Sonar trouve les appareils Digi et Moxa d'un réseau local, même quand leur IP n'est pas dans votre plage, et scanne un sous-réseau en moins de cinq
          secondes.
        </p>
        <p>
          <strong>Usage autorisé uniquement.</strong> N'utilisez Sonar que sur des réseaux que vous administrez ou pour lesquels vous avez une
          autorisation explicite. Un scan de sous-réseau peut être détecté et considéré comme intrusif.
        </p>
        <p>
          Aucune donnée ne quitte votre réseau local : pas de compte, pas de télémétrie, pas de suivi. Seule exception, la recherche de mises à jour
          lit un fichier de version sur GitHub ; vous pouvez la couper dans les paramètres.
        </p>
        <p className="about__fine">
          Version {version}. Logiciel libre sous licence MIT. Digi est une marque de Digi International Inc., Moxa une marque de Moxa Inc. Sonar est un projet
          indépendant, ni affilié ni approuvé par ces sociétés.
        </p>
        <UpdateCheck updater={updater} />
        <button type="button" className="btn btn--quiet" onClick={() => openUrl("https://github.com/erwancodes/sonar")}>
          Code source sur GitHub
        </button>
      </div>
    </Modal>
  );
}
