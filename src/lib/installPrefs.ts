// What a new install asks: where, a desktop shortcut or not, open it afterwards or not. The last
// answers are remembered and offered again next time.

export type InstallPrefs = {
  /** The folder apps go into, each in its own folder inside; null = Windows' default. */
  base: string | null;
  shortcut: boolean;
  openAfter: boolean;
};

const KEY = "catail.launcher.install.v1";

export const defaultPrefs = (): InstallPrefs => ({ base: null, shortcut: true, openAfter: true });

export function loadPrefs(): InstallPrefs {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<InstallPrefs>;
    const d = defaultPrefs();
    return {
      base: typeof raw.base === "string" && raw.base.trim() ? raw.base : d.base,
      shortcut: typeof raw.shortcut === "boolean" ? raw.shortcut : d.shortcut,
      openAfter: typeof raw.openAfter === "boolean" ? raw.openAfter : d.openAfter,
    };
  } catch {
    return defaultPrefs();
  }
}

export function savePrefs(prefs: InstallPrefs) {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Storage blocked: asked again next time.
  }
}

const trimSlashes = (path: string) => path.trim().replace(/[\\/]+$/, "");

/** `C:\Users\a\AppData\Local\Catail PDF` → base `C:\Users\a\AppData\Local`, folder `Catail PDF`. */
export function splitPath(full: string): { base: string; folder: string } {
  const clean = trimSlashes(full);
  const i = Math.max(clean.lastIndexOf("\\"), clean.lastIndexOf("/"));
  return i < 0 ? { base: "", folder: clean } : { base: clean.slice(0, i), folder: clean.slice(i + 1) };
}

/** Where the app lands inside a picked folder: its own folder, unless the picked one already is. */
export function targetFor(base: string, folder: string): string {
  const clean = trimSlashes(base);
  if (splitPath(clean).folder.toLowerCase() === folder.toLowerCase()) return clean;
  return `${clean}\\${folder}`;
}
