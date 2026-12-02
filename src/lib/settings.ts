// The launcher's own choices, kept in the window's storage.
import { CAT_THEMES, type CatTheme } from "./cats";
import { systemLanguage, type Lang } from "../i18n";

export type Settings = {
  cat: CatTheme;
  lang: Lang;
  /** Wear the cat and language of the studio's other apps (Catail-SS first). */
  followStudio: boolean;
};

const KEY = "catail.launcher.settings.v1";

export const defaults = (): Settings => ({ cat: "orange", lang: systemLanguage(), followStudio: true });

export function load(): Settings {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Settings>;
    const d = defaults();
    return {
      cat: CAT_THEMES.includes(raw.cat as CatTheme) ? (raw.cat as CatTheme) : d.cat,
      lang: raw.lang === "tr" || raw.lang === "en" ? raw.lang : d.lang,
      followStudio: typeof raw.followStudio === "boolean" ? raw.followStudio : d.followStudio,
    };
  } catch {
    return defaults();
  }
}

export function save(settings: Settings) {
  try {
    localStorage.setItem(KEY, JSON.stringify(settings));
  } catch {
    // Storage blocked: the choice lasts until the window closes.
  }
}
