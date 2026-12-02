// The launcher's Rust side (src-tauri/src/commands.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Localized = { tr: string; en: string };

export type Installed = { version: string; exe: string | null };
export type Release = { version: string; fileName: string; size: number };

export type AppView = {
  id: string;
  name: string;
  mark: string;
  tagline: Localized;
  page: Localized;
  storeId: string | null;
  installed: Installed | null;
  running: boolean;
  latest: Release | null;
  /** Whether `latest` has been looked up yet. */
  checked: boolean;
  busy: boolean;
};

export type Refreshed = { apps: AppView[]; selfUpdate: Release | null; offline: boolean };
export type LauncherInfo = { version: string; channel: "direct" | "store" };
export type Look = { cat: string | null; language: string | null };

export type Progress = {
  id: string;
  stage: "download" | "verify" | "install" | "remove";
  received: number;
  total: number | null;
};

export const launcherInfo = () => invoke<LauncherInfo>("launcher_info");
export const listApps = () => invoke<AppView[]>("list_apps");
export const refresh = (force: boolean) => invoke<Refreshed>("refresh", { force });
export const openApp = (id: string) => invoke<void>("open_app", { id });
export const openLink = (url: string) => invoke<void>("open_link", { url });
export const studioLook = () => invoke<Look>("studio_look");
export const announce = (cat: string, language: string) => invoke<void>("announce", { cat, language });
export type InstallChoices = { dir: string | null; desktopShortcut: boolean; openAfter: boolean };

/** Installs (choices for a new install) or updates (no choices: same folder, same shortcuts). */
export const installApp = (id: string, choices?: InstallChoices) => invoke<AppView>("install", { id, choices: choices ?? null });
export const defaultInstallDir = (id: string) => invoke<string>("default_install_dir", { id });
export const checkInstallDir = (dir: string) => invoke<void>("check_install_dir", { dir });
export async function pickFolder(defaultPath?: string): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, defaultPath });
  return typeof picked === "string" ? picked : null;
}
export const uninstallApp = (id: string) => invoke<AppView>("uninstall", { id });
export const updateSelf = () => invoke<void>("update_self");

export const onProgress = (handler: (p: Progress) => void): Promise<UnlistenFn> =>
  listen<Progress>("launcher://progress", (e) => handler(e.payload));
