// Before a new install: where to put it, a desktop shortcut or not, open it afterwards or not.
// For "Hepsini kur" the same answers go for every app, each in its own folder.
import { Check, FolderOpen } from "lucide-react";
import { useEffect, useState } from "react";
import * as ipc from "../lib/ipc";
import type { AppView } from "../lib/ipc";
import { splitPath, targetFor, type InstallPrefs } from "../lib/installPrefs";

export type Choices = { dir: string | null; desktopShortcut: boolean; openAfter: boolean };

type Props = {
  apps: AppView[];
  prefs: InstallPrefs;
  t: (key: string, vars?: Record<string, string | number>) => string;
  onCancel: () => void;
  onConfirm: (choices: Record<string, Choices>, prefs: InstallPrefs) => void;
};

export function InstallDialog({ apps, prefs, t, onCancel, onConfirm }: Props) {
  /** Each app's own folder name and Windows' default base, from the installer's default. */
  const [defaults, setDefaults] = useState<Record<string, { base: string; folder: string }>>({});
  const [base, setBase] = useState<string | null>(prefs.base);
  const [shortcut, setShortcut] = useState(prefs.shortcut);
  const [openAfter, setOpenAfter] = useState(apps.length === 1 ? prefs.openAfter : false);
  const [error, setError] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const single = apps.length === 1;

  useEffect(() => {
    let alive = true;
    void Promise.all(
      apps.map(async (a) => [a.id, splitPath(await ipc.defaultInstallDir(a.id))] as const),
    )
      .then((pairs) => alive && setDefaults(Object.fromEntries(pairs)))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [apps]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onCancel]);

  const first = apps[0];
  const firstDefault = defaults[first.id];
  const shownBase = base ?? firstDefault?.base ?? "";
  const targetOf = (a: AppView) => {
    const d = defaults[a.id];
    if (!d) return "";
    return base ? targetFor(base, d.folder) : `${d.base}\\${d.folder}`;
  };

  const pick = async () => {
    const chosen = await ipc.pickFolder(shownBase || undefined).catch(() => null);
    if (chosen) {
      setBase(chosen);
      setError(null);
    }
  };

  const confirm = async () => {
    setChecking(true);
    setError(null);
    try {
      // A folder that can't take the app (Program Files without an administrator) is caught
      // here, before anything is downloaded.
      for (const a of apps) await ipc.checkInstallDir(targetOf(a));
    } catch {
      setError(t("install.notWritable"));
      setChecking(false);
      return;
    }
    const choices = Object.fromEntries(
      apps.map((a) => [a.id, { dir: base ? targetOf(a) : null, desktopShortcut: shortcut, openAfter }]),
    );
    onConfirm(choices, { base, shortcut, openAfter: single ? openAfter : prefs.openAfter });
  };

  return (
    <div className="scrim" onPointerDown={(e) => e.target === e.currentTarget && onCancel()}>
      <div className="dialog dialog--install" role="dialog" aria-labelledby="install-title">
        <h3 id="install-title">{single ? t("install.title", { name: first.name }) : t("install.titleAll", { count: apps.length })}</h3>

        <div className="install__field">
          <span className="install__label">{t("install.where")}</span>
          <div className="install__path">
            <code title={single ? targetOf(first) : shownBase}>{single ? targetOf(first) : shownBase}</code>
            <button className="btn btn--small" onClick={() => void pick()}>
              <FolderOpen size={14} /> {t("install.change")}
            </button>
          </div>
          {!single && <span className="muted">{t("install.eachOwn")}</span>}
          {base && (
            <button className="linkish install__reset" onClick={() => setBase(null)}>
              {t("install.useDefault")}
            </button>
          )}
        </div>

        <label className="check">
          <input type="checkbox" checked={shortcut} onChange={(e) => setShortcut(e.target.checked)} />
          <span className="checkbox" aria-hidden="true">
            <Check size={12} />
          </span>
          {t("install.shortcut")}
        </label>
        <label className="check">
          <input type="checkbox" checked={openAfter} onChange={(e) => setOpenAfter(e.target.checked)} />
          <span className="checkbox" aria-hidden="true">
            <Check size={12} />
          </span>
          {single ? t("install.openAfter") : t("install.openAfterAll")}
        </label>

        {error && <p className="install__error">{error}</p>}

        <div className="dialog__actions">
          <button className="btn btn--ghost" onClick={onCancel}>
            {t("action.cancel")}
          </button>
          <button className="btn btn--accent" autoFocus disabled={checking || !firstDefault} onClick={() => void confirm()}>
            {t("action.install")}
          </button>
        </div>
      </div>
    </div>
  );
}
