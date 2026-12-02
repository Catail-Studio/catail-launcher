// The launcher's one window: a card per app, bulk install/update, the cat and language.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import { AppCard } from "./components/AppCard";
import { ConfirmDialog, type ConfirmRequest } from "./components/ConfirmDialog";
import { InstallDialog } from "./components/InstallDialog";
import { ThemeMenu } from "./components/ThemeMenu";
import { translate, type Lang } from "./i18n";
import { errorCode, installable, statusOf, updatable } from "./lib/apps";
import { isCatTheme, wearCat } from "./lib/cats";
import * as ipc from "./lib/ipc";
import type { AppView, LauncherInfo, Progress, Release } from "./lib/ipc";
import { load, save, type Settings } from "./lib/settings";
import { iconOf } from "./lib/icons";
import { loadPrefs, savePrefs, type InstallPrefs } from "./lib/installPrefs";

const POLL_MS = 3000;
const PRIVACY: Record<Lang, string> = {
  tr: "https://catailstudio.com/gizlilik.html#launcher",
  en: "https://catailstudio.com/en/privacy.html#launcher",
};

type Toast = { kind: "ok" | "error"; text: string; key: number };

export function App() {
  const [settings, setSettings] = useState<Settings>(load);
  const [info, setInfo] = useState<LauncherInfo>({ version: "", channel: "direct" });
  const [apps, setApps] = useState<AppView[]>([]);
  const [selfUpdate, setSelfUpdate] = useState<Release | null>(null);
  const [offline, setOffline] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [progress, setProgress] = useState<Record<string, Progress>>({});
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);
  const [toast, setToast] = useState<Toast | null>(null);
  const [selfBusy, setSelfBusy] = useState(false);
  /** Apps waiting for the "where, shortcut, open" questions before installing. */
  const [asking, setAsking] = useState<AppView[] | null>(null);
  const [installPrefs, setInstallPrefs] = useState<InstallPrefs>(loadPrefs);
  const lang = settings.lang;
  const t = useCallback((key: string, vars?: Record<string, string | number>) => translate(lang, key, vars), [lang]);
  const store = info.channel === "store";

  const update = (patch: Partial<Settings>) =>
    setSettings((s) => {
      const next = { ...s, ...patch };
      save(next);
      return next;
    });

  // Dress the window and tell the other apps.
  useEffect(() => {
    wearCat(settings.cat);
    document.documentElement.lang = lang;
    void ipc.announce(settings.cat, lang).catch(() => undefined);
  }, [settings.cat, lang]);

  const notify = useCallback((kind: Toast["kind"], text: string) => setToast({ kind, text, key: Date.now() }), []);
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), toast.kind === "error" ? 7000 : 3500);
    return () => clearTimeout(timer);
  }, [toast]);

  // Merge a fresh list in, keeping release info Rust already sent.
  const absorb = useCallback((fresh: AppView[]) => setApps(fresh), []);
  const absorbOne = useCallback((one: AppView) => setApps((list) => list.map((a) => (a.id === one.id ? one : a))), []);

  const doRefresh = useCallback(
    async (force: boolean) => {
      setRefreshing(true);
      try {
        const r = await ipc.refresh(force);
        absorb(r.apps);
        setSelfUpdate(r.selfUpdate);
        setOffline(r.offline);
      } catch {
        setOffline(true);
      } finally {
        setRefreshing(false);
      }
    },
    [absorb],
  );

  // First paint from this computer, then a look online; afterwards poll this computer only.
  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        setInfo(await ipc.launcherInfo());
        const local = await ipc.listApps();
        if (alive) absorb(local);
      } catch {
        // Outside the app.
      }
      try {
        await getCurrentWindow().show();
      } catch {
        // Browser preview.
      }
      if (alive) void doRefresh(false);
    })();
    const poll = () => void ipc.listApps().then((l) => alive && absorb(l)).catch(() => undefined);
    const timer = setInterval(poll, POLL_MS);
    window.addEventListener("focus", poll);
    return () => {
      alive = false;
      clearInterval(timer);
      window.removeEventListener("focus", poll);
    };
  }, [absorb, doRefresh]);

  // Wear the studio's cat and language while asked to.
  useEffect(() => {
    if (!settings.followStudio) return;
    const follow = async () => {
      try {
        const look = await ipc.studioLook();
        const patch: Partial<Settings> = {};
        if (look.cat && isCatTheme(look.cat) && look.cat !== settings.cat) patch.cat = look.cat;
        const l = look.language ? (look.language.startsWith("tr") ? "tr" : "en") : null;
        if (l && l !== settings.lang) patch.lang = l;
        if (Object.keys(patch).length > 0) update(patch);
      } catch {
        // Outside the app.
      }
    };
    void follow();
    const timer = setInterval(follow, POLL_MS);
    return () => clearInterval(timer);
  }, [settings.followStudio, settings.cat, settings.lang]);

  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    ipc
      .onProgress((p) => setProgress((all) => ({ ...all, [p.id]: p })))
      .then((fn) => (gone ? fn() : (off = fn)))
      .catch(() => undefined);
    return () => {
      gone = true;
      off?.();
    };
  }, []);

  const failed = useCallback((error: unknown) => notify("error", t(`error.${errorCode(error)}`)), [notify, t]);

  const runInstall = useCallback(
    async (app: AppView, choices?: ipc.InstallChoices) => {
      const wasInstalled = !!app.installed;
      absorbOne({ ...app, busy: true });
      try {
        const after = await ipc.installApp(app.id, choices);
        absorbOne(after);
        notify("ok", t(wasInstalled ? "done.updated" : "done.installed", { name: app.name }));
      } catch (e) {
        failed(e);
        void ipc.listApps().then(absorb).catch(() => undefined);
      } finally {
        setProgress(({ [app.id]: _, ...rest }) => rest);
      }
    },
    [absorb, absorbOne, failed, notify, t],
  );

  const runUninstall = useCallback(
    async (app: AppView) => {
      absorbOne({ ...app, busy: true });
      try {
        absorbOne(await ipc.uninstallApp(app.id));
        notify("ok", t("done.uninstalled", { name: app.name }));
      } catch (e) {
        failed(e);
        void ipc.listApps().then(absorb).catch(() => undefined);
      } finally {
        setProgress(({ [app.id]: _, ...rest }) => rest);
      }
    },
    [absorb, absorbOne, failed, notify, t],
  );

  // Updating an open app closes it; say so first.
  const askInstall = (app: AppView) => {
    if (app.installed && app.running) {
      setConfirm({
        title: t("confirm.runningTitle", { name: app.name }),
        body: t("confirm.runningBody"),
        action: t("action.update"),
        onYes: () => void runInstall(app),
      });
    } else if (!app.installed) {
      setAsking([app]);
    } else {
      void runInstall(app);
    }
  };

  const askUninstall = (app: AppView) =>
    setConfirm({
      title: t("confirm.uninstallTitle", { name: app.name }),
      body: t("confirm.uninstallBody") + (app.running ? ` ${t("confirm.runningUninstallBody")}` : ""),
      action: t("action.uninstall"),
      danger: true,
      onYes: () => void runUninstall(app),
    });

  const bulk = async (list: AppView[], choices?: Record<string, ipc.InstallChoices>) => {
    // One at a time: installers don't like company, and the cards fill in one by one.
    for (const app of list) await runInstall(app, choices?.[app.id]);
  };

  const toInstall = useMemo(() => installable(apps), [apps]);
  const toUpdate = useMemo(() => updatable(apps), [apps]);
  const anyBusy = apps.some((a) => a.busy);

  const open = (app: AppView) => void ipc.openApp(app.id).catch(failed);
  const link = (url: string) => void ipc.openLink(url).catch(failed);

  const runSelfUpdate = async () => {
    setSelfBusy(true);
    try {
      await ipc.updateSelf();
    } catch (e) {
      failed(e);
      setSelfBusy(false);
    }
  };

  return (
    <div className="shell">
      <header className="top">
        <div className="brand">
          <span className="brand__logo" role="img" aria-label="Catail Studio" />
          <div>
            <h1>
              <img className="brand__icon" src={iconOf("launcher")!} alt="" />
              Launcher
            </h1>
            <p className="muted">{t("app.subtitle")}</p>
          </div>
        </div>
        <div className="top__tools">
          {!store && (
            <button
              className="btn btn--ghost btn--icon"
              onClick={() => void doRefresh(true)}
              disabled={refreshing}
              data-label={t("app.refresh")}
              aria-label={t("app.refresh")}
            >
              <RefreshCw size={17} className={refreshing ? "spin" : undefined} />
            </button>
          )}
          <ThemeMenu settings={settings} t={t} onChange={update} />
        </div>
      </header>

      {selfUpdate && !store && (
        <div className="banner banner--accent">
          <span>{t("self.available", { version: selfUpdate.version })}</span>
          <button className="btn btn--accent btn--small" onClick={() => void runSelfUpdate()} disabled={selfBusy}>
            {selfBusy ? <RefreshCw size={14} className="spin" /> : null}
            {t("self.update")}
          </button>
        </div>
      )}
      {offline && <div className="banner">{t("app.offline")}</div>}
      {store && <div className="banner">{t("app.storeNote")}</div>}

      <main className="grid">
        {apps.map((app, i) => (
          <AppCard
            key={app.id}
            app={app}
            index={i}
            lang={lang}
            t={t}
            store={store}
            progress={progress[app.id]}
            status={statusOf(app)}
            onOpen={() => open(app)}
            onInstall={() => askInstall(app)}
            onUninstall={() => (store ? link("ms-settings:appsfeatures") : askUninstall(app))}
            onPage={() => link(app.page[lang] || app.page.tr)}
            onStore={() => app.storeId && link(`ms-windows-store://pdp/?ProductId=${app.storeId}`)}
          />
        ))}
      </main>

      <footer className="bottom">
        <p className="muted">
          {t("app.standalone")} ·{" "}
          <button className="linkish" onClick={() => link(PRIVACY[lang])}>
            {t("app.privacy")}
          </button>{" "}
          ·{" "}
          <button className="linkish" onClick={() => link(lang === "tr" ? "https://catailstudio.com/" : "https://catailstudio.com/en/")}>
            {t("app.site")}
          </button>
          {info.version && <span className="version"> · v{info.version}</span>}
        </p>
        {!store && (
          <div className="bottom__actions">
            {toUpdate.length > 0 && (
              <button className="btn" disabled={anyBusy} onClick={() => void bulk(toUpdate)}>
                {t("action.updateAll", { count: toUpdate.length })}
              </button>
            )}
            {toInstall.length > 1 && (
              <button className="btn btn--accent" disabled={anyBusy} onClick={() => setAsking(toInstall)}>
                {t("action.installAll", { count: toInstall.length })}
              </button>
            )}
          </div>
        )}
      </footer>

      {asking && (
        <InstallDialog
          apps={asking}
          prefs={installPrefs}
          t={t}
          onCancel={() => setAsking(null)}
          onConfirm={(choices, prefs) => {
            const list = asking;
            setAsking(null);
            setInstallPrefs(prefs);
            savePrefs(prefs);
            void bulk(list, choices);
          }}
        />
      )}
      {confirm && <ConfirmDialog request={confirm} cancel={t("action.cancel")} onClose={() => setConfirm(null)} />}
      {toast && (
        <div key={toast.key} className={`toast toast--${toast.kind}`} role="status">
          {toast.text}
        </div>
      )}
    </div>
  );
}
