// One app: its letter mark, where it stands, and what can be done with it.
import { Download, ExternalLink, MoreHorizontal, Play, RefreshCw, Store, Trash2 } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Lang } from "../i18n";
import { formatSize, type Status } from "../lib/apps";
import { iconOf } from "../lib/icons";
import type { AppView, Progress } from "../lib/ipc";

type Props = {
  app: AppView;
  index: number;
  lang: Lang;
  t: (key: string, vars?: Record<string, string | number>) => string;
  store: boolean;
  status: Status;
  progress?: Progress;
  onOpen: () => void;
  onInstall: () => void;
  onUninstall: () => void;
  onPage: () => void;
  onStore: () => void;
};

function statusLine({ app, lang, t, status }: Props): string {
  switch (status) {
    case "installed":
      return t("status.installed", { version: app.installed?.version || "?" });
    case "updatable":
      return t("status.updatable", { from: app.installed?.version ?? "?", to: app.latest?.version ?? "?" });
    case "notInstalled":
return app.latest?.size
        ? t("status.notInstalled", { version: app.latest.version, size: formatSize(app.latest.size, lang) })
        : t("status.notInstalledNoSize", { version: app.latest?.version ?? "?" });
    case "notReleased":
      return t("status.notReleased");
    case "busy":
      return app.installed ? t("status.installed", { version: app.installed.version || "?" }) : "";
    default:
      return t("status.unknown");
  }
}

export function AppCard(props: Props) {
  const { app, index, lang, t, store, status, progress, onOpen, onInstall, onUninstall, onPage, onStore } = props;
  const [menu, setMenu] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menu) return;
    const close = (e: PointerEvent) => {
      if (!menuRef.current?.contains(e.target as Node)) setMenu(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenu(false);
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [menu]);

  const percent =
    progress?.stage === "download" && progress.total
      ? Math.min(100, Math.round((progress.received / progress.total) * 100))
      : null;
  const installed = !!app.installed;

  let primary: ReactNode = null;
  if (status === "busy") {
    primary = null;
  } else if (store) {
    primary = installed ? (
      <button className="btn btn--accent" onClick={onOpen}>
        <Play size={15} /> {t("action.open")}
      </button>
    ) : (
      <button className="btn btn--accent" onClick={onStore} disabled={!app.storeId}>
        <Store size={15} /> {app.storeId ? t("action.store") : t("action.storeSoon")}
      </button>
    );
  } else if (status === "updatable") {
    primary = (
      <>
        <button className="btn" onClick={onOpen}>
          <Play size={15} /> {t("action.open")}
        </button>
        <button className="btn btn--accent" onClick={onInstall}>
          <RefreshCw size={15} /> {t("action.update")}
        </button>
      </>
    );
  } else if (installed) {
    primary = (
      <button className="btn btn--accent" onClick={onOpen}>
        <Play size={15} /> {t("action.open")}
      </button>
    );
  } else {
    primary = (
      <button className="btn btn--accent" onClick={onInstall} disabled={status !== "notInstalled"}>
        <Download size={15} /> {status === "notReleased" ? t("status.notReleased") : t("action.install")}
      </button>
    );
  }

  const pick = (fn: () => void) => () => {
    setMenu(false);
    fn();
  };

  return (
    <article
      className={`card card--${status}${app.running ? " card--running" : ""}`}
      style={{ animationDelay: `${index * 70}ms` }}
      data-app={app.id}
    >
      <div className="card__head">
        {iconOf(app.id) ? (
          <img className="logo-mark" src={iconOf(app.id)!} alt="" aria-hidden="true" />
        ) : (
          <span className="mark" aria-hidden="true">
            <span>{app.mark}</span>
          </span>
        )}
        <div className="card__title">
          <h2>{app.name}</h2>
          <p className="card__status">
            {app.running && (
              <span className="pill">
                <i /> {t("status.running")}
              </span>
            )}
            <span>{statusLine(props)}</span>
          </p>
        </div>
        <div className="card__menu" ref={menuRef}>
          <button
            className="btn btn--ghost btn--icon"
            aria-label={t("action.more")}
            aria-expanded={menu}
            onClick={() => setMenu((m) => !m)}
          >
            <MoreHorizontal size={17} />
          </button>
          {menu && (
            <div className="menu" role="menu">
              <button role="menuitem" onClick={pick(onPage)}>
                <ExternalLink size={15} /> {t("action.page")}
              </button>
              {installed && status !== "busy" && (
                <button role="menuitem" className="menu__danger" onClick={pick(onUninstall)}>
                  <Trash2 size={15} /> {t("action.uninstall")}
                </button>
              )}
            </div>
          )}
        </div>
      </div>

      <p className="card__tagline">{app.tagline[lang] || app.tagline.tr}</p>

      {status === "busy" ? (
        <div className="progress" aria-live="polite">
          <div className="progress__label">
            <span>{progress ? t(`stage.${progress.stage}`) : t("stage.download")}</span>
            <span>{percent !== null ? `${percent}%` : ""}</span>
          </div>
          <div className={`progress__track${percent === null ? " progress__track--wait" : ""}`}>
            <div className="progress__fill" style={percent !== null ? { width: `${percent}%` } : undefined} />
          </div>
        </div>
      ) : (
        <div className="card__actions">{primary}</div>
      )}
    </article>
  );
}
