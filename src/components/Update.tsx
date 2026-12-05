// Mise à jour : vérification au lancement (désactivable), encart dans le rail, bouton dans À propos.
import { useCallback, useEffect, useState } from "react";
import * as api from "../lib/api";

export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; info: api.UpdateInfo }
  | { kind: "installing"; info: api.UpdateInfo; pct: number | null }
  | { kind: "error"; message: string; info?: api.UpdateInfo };

export type Updater = {
  state: UpdateState;
  check: () => void;
  install: (info: api.UpdateInfo) => void;
};

const errorText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

export function useUpdater(checkAtLaunch: boolean): Updater {
  const [state, setState] = useState<UpdateState>({ kind: "idle" });

  // Vérification silencieuse au lancement : pas de réseau = rien à signaler.
  useEffect(() => {
    if (!checkAtLaunch) return;
    const t = setTimeout(() => {
      api
        .checkUpdate()
        .then((info) => info && setState((s) => (s.kind === "idle" ? { kind: "available", info } : s)))
        .catch(() => {});
    }, 1500);
    return () => clearTimeout(t);
    // Une seule fois par lancement.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const check = useCallback(() => {
    setState({ kind: "checking" });
    api
      .checkUpdate()
      .then((info) => setState(info ? { kind: "available", info } : { kind: "current" }))
      .catch((e) => setState({ kind: "error", message: errorText(e) }));
  }, []);

  const install = useCallback((info: api.UpdateInfo) => {
    if (info.portable) {
      api.openUrl(api.RELEASES_URL);
      return;
    }
    setState({ kind: "installing", info, pct: 0 });
    api
      .installUpdate((pct) => setState({ kind: "installing", info, pct }))
      .then(() => setState({ kind: "installing", info, pct: 100 }))
      .catch((e) => setState({ kind: "error", message: errorText(e), info }));
  }, []);

  return { state, check, install };
}

function installLabel(state: UpdateState): string {
  if (state.kind !== "installing") return state.kind !== "idle" && "info" in state && state.info?.portable ? "Télécharger" : "Mettre à jour";
  if (state.pct === 100) return "Installation…";
  return state.pct == null ? "Téléchargement…" : `Téléchargement ${state.pct} %`;
}

/** Encart du rail, visible seulement quand une version plus récente existe. */
export function UpdateCard({ updater }: { updater: Updater }) {
  const { state, install } = updater;
  const info = "info" in state ? state.info : undefined;
  if (!info) return null;
  const busy = state.kind === "installing";
  return (
    <div className="update" role="status">
      <p className="update__title">Sonar {info.version} est disponible</p>
      <p className="update__hint">
        {state.kind === "error"
          ? state.message
          : busy
            ? "Sonar va se fermer, s'installer puis se relancer tout seul."
            : info.portable
              ? "Version portable : téléchargez le nouvel exe et remplacez l'ancien."
              : "Un clic, sans réinstaller. Vos réglages sont gardés."}
      </p>
      <button type="button" className="btn btn--accent update__btn" disabled={busy} onClick={() => install(info)}>
        {installLabel(state)}
      </button>
      {state.kind === "installing" && state.pct != null && (
        <div className="update__bar" aria-hidden>
          <span style={{ transform: `scaleX(${state.pct / 100})` }} />
        </div>
      )}
    </div>
  );
}

/** Ligne de l'écran À propos : vérification à la demande. */
export function UpdateCheck({ updater }: { updater: Updater }) {
  const { state, check, install } = updater;
  const line =
    state.kind === "checking"
      ? "Recherche en cours…"
      : state.kind === "current"
        ? "Sonar est à jour."
        : state.kind === "available"
          ? `La version ${state.info.version} est disponible.`
          : state.kind === "installing"
            ? `Installation de la version ${state.info.version}…`
            : state.kind === "error"
              ? state.message
              : null;
  const info = "info" in state ? state.info : undefined;
  return (
    <div className="about__update">
      {line && <p className={state.kind === "error" ? "about__error" : undefined}>{line}</p>}
      <div className="about__actions">
        {info && state.kind !== "installing" ? (
          <button type="button" className="btn btn--accent" onClick={() => install(info)}>
            {info.portable ? "Télécharger" : `Mettre à jour vers ${info.version}`}
          </button>
        ) : (
          <button type="button" className="btn btn--line" disabled={state.kind === "checking" || state.kind === "installing"} onClick={check}>
            Rechercher les mises à jour
          </button>
        )}
      </div>
    </div>
  );
}
