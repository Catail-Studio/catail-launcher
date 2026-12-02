// What a card shows and offers, worked out from what Rust reports.
import type { AppView } from "./ipc";

export type Status = "busy" | "notReleased" | "unknown" | "notInstalled" | "updatable" | "installed";

/** Compares "1.2.10" and "1.2.9" as numbers (the same rule as catalog.rs). */
export function isNewer(candidate: string, current: string): boolean {
  const parts = (v: string) => v.replace(/^v/i, "").split(".").map((p) => Number.parseInt(p, 10) || 0);
  const a = parts(candidate);
  const b = parts(current);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const x = a[i] ?? 0;
    const y = b[i] ?? 0;
    if (x !== y) return x > y;
  }
  return false;
}

export function statusOf(app: AppView): Status {
  if (app.busy) return "busy";
  if (app.installed) {
    if (app.latest && app.installed.version && isNewer(app.latest.version, app.installed.version)) return "updatable";
    return "installed";
  }
  if (!app.checked) return "unknown";
  return app.latest ? "notInstalled" : "notReleased";
}

/** Apps "Hepsini kur" would install: released, not on this computer. */
export const installable = (apps: AppView[]) => apps.filter((a) => statusOf(a) === "notInstalled");
/** Apps "Hepsini güncelle" would update. */
export const updatable = (apps: AppView[]) => apps.filter((a) => statusOf(a) === "updatable");

export function formatSize(bytes: number, lang: string): string {
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = unit >= 2 ? 1 : 0;
  return `${value.toLocaleString(lang === "tr" ? "tr-TR" : "en-US", { maximumFractionDigits: digits })} ${units[unit]}`;
}

/** The error code at the front of a Rust error ("NETWORK: …" → "NETWORK"). */
export function errorCode(error: unknown): string {
  const text = String(error ?? "");
  const code = text.split(":")[0].trim();
  return /^[A-Z_]+$/.test(code) ? code : "UNKNOWN";
}
