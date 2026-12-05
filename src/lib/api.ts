// Couche d'accès au backend Rust. Dans un navigateur (hors Tauri), un mode démo
// rejoue des appareils fictifs pour pouvoir travailler l'interface sans réseau.
import type { Device, NetInterface, ScanDone, ScanProgress } from "./types";
import { demo } from "./demo";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Unlisten = () => void;

export type Handlers = {
  onDevice: (d: Device) => void;
  onProgress: (p: ScanProgress) => void;
  onDone: (d: ScanDone) => void;
};

async function core() {
  return import("@tauri-apps/api/core");
}

export async function subscribe(h: Handlers): Promise<Unlisten> {
  if (!isTauri) return demo.subscribe(h);
  const { listen } = await import("@tauri-apps/api/event");
  const offs = await Promise.all([
    listen<Device>("device-found", (e) => h.onDevice(e.payload)),
    listen<ScanProgress>("scan-progress", (e) => h.onProgress(e.payload)),
    listen<ScanDone>("scan-done", (e) => h.onDone(e.payload)),
  ]);
  return () => offs.forEach((off) => off());
}

export async function listInterfaces(): Promise<NetInterface[]> {
  if (!isTauri) return demo.interfaces;
  return (await core()).invoke<NetInterface[]>("list_interfaces");
}

export async function discoverDigi(timeoutMs: number, interfaceIp: string): Promise<void> {
  if (!isTauri) return demo.discover(timeoutMs);
  return (await core()).invoke("discover_digi", { timeoutMs, interfaceIp: interfaceIp || null });
}

export async function scanSubnet(prefix: string, timeoutMs: number): Promise<void> {
  if (!isTauri) return demo.scan(prefix);
  return (await core()).invoke("scan_subnet", { prefix, timeoutMs });
}

/** Balayage ARP hors plage (Npcap). Plages vides = plages privées courantes. */
export async function deepScan(ranges: string, pps: number, interfaceIp: string): Promise<void> {
  if (!isTauri) return demo.deep();
  const list = ranges.split(/[,;\s]+/).filter(Boolean);
  return (await core()).invoke("deep_scan", { ranges: list, pps, interfaceIp: interfaceIp || null });
}

/** null si Npcap est installé, sinon le message à afficher. */
export async function npcapStatus(): Promise<string | null> {
  if (!isTauri) return null;
  try {
    await (await core()).invoke("npcap_status");
    return null;
  } catch (e) {
    return String(e);
  }
}

export async function cancelScan(): Promise<void> {
  if (!isTauri) return demo.cancel();
  return (await core()).invoke("cancel_scan");
}

export async function openUrl(url: string): Promise<void> {
  if (!isTauri) {
    window.open(url, "_blank", "noopener");
    return;
  }
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

/** Demande un chemin puis écrit le CSV. Retourne le chemin, ou null si annulé. */
export async function exportCsv(devices: Device[], suggested: string): Promise<string | null> {
  if (!isTauri) {
    const blob = new Blob(["﻿" + demo.csv(devices)], { type: "text/csv;charset=utf-8" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = suggested;
    a.click();
    URL.revokeObjectURL(a.href);
    return suggested;
  }
  const { save } = await import("@tauri-apps/plugin-dialog");
  const path = await save({
    defaultPath: suggested,
    filters: [{ name: "CSV", extensions: ["csv"] }],
  });
  if (!path) return null;
  await (await core()).invoke("export_csv", { devices, path });
  return path;
}

export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const t = document.createElement("textarea");
    t.value = text;
    document.body.appendChild(t);
    t.select();
    document.execCommand("copy");
    t.remove();
  }
}
