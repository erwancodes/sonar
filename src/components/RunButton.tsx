import type { CSSProperties } from "react";

type Props = {
  label: string;
  runningLabel?: string;
  running: boolean;
  onClick?: () => void;
  /** 0..1 : avancement réel. Sans valeur, la barre se remplit en `durationMs`. */
  progress?: number | null;
  durationMs?: number;
  variant?: "on-accent" | "ink";
  type?: "button" | "submit";
  disabled?: boolean;
};

/** Bouton d'action principal, avec une barre d'avancement fine pendant l'exécution. */
export function RunButton({ label, runningLabel, running, onClick, progress, durationMs = 2000, variant = "on-accent", type = "button", disabled }: Props) {
  return (
    <button
      type={type}
      className={`run run--${variant}`}
      onClick={onClick}
      disabled={disabled}
      aria-busy={running}
      data-running={running || undefined}
      style={{ "--run-ms": `${durationMs}ms` } as CSSProperties}
    >
      <span className="run__label">{running ? runningLabel ?? label : label}</span>
      {running && (
        <span className="run__bar" aria-hidden="true">
          <span className={progress == null ? "run__fill run__fill--timed" : "run__fill"} style={progress != null ? { transform: `scaleX(${progress})` } : undefined} />
        </span>
      )}
    </button>
  );
}
