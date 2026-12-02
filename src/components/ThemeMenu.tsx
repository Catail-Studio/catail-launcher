// The cat (theme) and the language, in one small panel.
import { Check } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { LANGUAGES } from "../i18n";
import { CAT_THEMES } from "../lib/cats";
import type { Settings } from "../lib/settings";

type Props = {
  settings: Settings;
  t: (key: string) => string;
  onChange: (patch: Partial<Settings>) => void;
};

export function ThemeMenu({ settings, t, onChange }: Props) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);

  return (
    <div className="theme" ref={ref}>
      <button className="btn theme__button" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <span className="swatch" data-swatch={settings.cat} aria-hidden="true" />
        {t("app.theme")}
      </button>
      {open && (
        <div className="theme__panel" role="dialog" aria-label={t("app.theme")}>
          <div className="theme__cats">
            {CAT_THEMES.map((cat) => (
              <button
                key={cat}
                className={`theme__cat${settings.cat === cat ? " is-on" : ""}`}
                aria-pressed={settings.cat === cat}
                onClick={() => onChange({ cat, followStudio: false })}
              >
                <span className="swatch" data-swatch={cat} aria-hidden="true" />
                <span>{t(`cats.${cat}`)}</span>
              </button>
            ))}
          </div>
          <div className="theme__row">
            <span className="muted">{t("app.language")}</span>
            <div className="segmented">
              {LANGUAGES.map(([code, name]) => (
                <button
                  key={code}
                  className={settings.lang === code ? "is-on" : undefined}
                  onClick={() => onChange({ lang: code, followStudio: false })}
                >
                  {name}
                </button>
              ))}
            </div>
          </div>
          <label className="theme__follow">
            <input type="checkbox" checked={settings.followStudio} onChange={(e) => onChange({ followStudio: e.target.checked })} />
            <span className="checkbox" aria-hidden="true">
              <Check size={12} />
            </span>
            {t("app.follow")}
          </label>
        </div>
      )}
    </div>
  );
}
