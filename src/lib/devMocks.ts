// Development only: lets the window open in a plain browser (`npm run dev`) for UI work. Every
// command answers with sample data, and installs pretend to download; nothing here ships.
// `?store` shows the Store edition, `?offline` a failed lookup.
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { AppView } from "./ipc";

const params = new URLSearchParams(location.search);

const apps: AppView[] = [
  {
    id: "catail",
    name: "Catail-SS",
    mark: "Ss",
    tagline: {
      tr: "Ekran görüntülerini, metinleri ve dosyaları sıraya diz, tek Ctrl+V ile hepsini yapıştır.",
      en: "Line up screenshots, texts and files, then paste them all with one Ctrl+V.",
    },
    page: { tr: "https://catailstudio.com/catail/", en: "https://catailstudio.com/en/catail/" },
    storeId: null,
    installed: { version: "0.9.8", exe: "C:/Catail/catail.exe" },
    running: true,
    latest: { version: "0.9.9", fileName: "Catail_0.9.9_x64-setup.exe", size: 8392064 },
    checked: true,
    busy: false,
  },
  {
    id: "convert",
    name: "Catail Convert",
    mark: "C",
    tagline: {
      tr: "Görselleri, belgeleri, verileri ve arşivleri buluta yüklemeden dönüştür.",
      en: "Convert images, documents, data and archives without uploading them.",
    },
    page: { tr: "https://catailstudio.com/convert/", en: "https://catailstudio.com/en/convert/" },
    storeId: null,
    installed: null,
    running: false,
    latest: { version: "0.1.1", fileName: "Catail.Convert_0.1.1_x64-setup.exe", size: 6421514 },
    checked: true,
    busy: false,
  },
  {
    id: "pdf",
    name: "Catail PDF",
    mark: "P",
    tagline: {
      tr: "PDF'leri bilgisayarında düzenle: sayfaları diz, birleştir, yaz, çiz, imzala.",
      en: "Edit PDFs on your computer: arrange, merge, write, draw and sign.",
    },
    page: { tr: "https://catailstudio.com/pdf/", en: "https://catailstudio.com/en/pdf/" },
    storeId: null,
    installed: null,
    running: false,
    latest: null,
    checked: true,
    busy: false,
  },
  {
    id: "nearroom",
    name: "Catail NearRoom",
    mark: "N",
    tagline: {
      tr: "Oda aç, linki gönder: ekranını ve videoları akıcı şekilde birlikte izleyin.",
      en: "Open a room, send the link, and watch your screen or a video together, smoothly.",
    },
    page: { tr: "https://catailstudio.com/", en: "https://catailstudio.com/en/" },
    storeId: null,
    installed: { version: "0.1.0", exe: "C:/Catail NearRoom/catail-nearroom.exe" },
    running: false,
    latest: null,
    checked: true,
    busy: false,
  },
];

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function pretendInstall(id: string): Promise<AppView> {
  const app = apps.find((a) => a.id === id)!;
  const total = app.latest?.size ?? 5_000_000;
  for (let received = 0; received <= total; received += total / 25) {
    await emit("launcher://progress", { id, stage: "download", received, total });
    await sleep(80);
  }
  await emit("launcher://progress", { id, stage: "verify", received: 0, total: null });
  await sleep(500);
  await emit("launcher://progress", { id, stage: "install", received: 0, total: null });
  await sleep(1200);
  app.installed = { version: app.latest!.version, exe: "C:/x.exe" };
  return { ...app };
}

export function installBrowserMocks() {
  mockWindows("main");
  mockIPC(
    async (cmd, args) => {
      const id = (args as { id?: string } | undefined)?.id ?? "";
      switch (cmd) {
        case "launcher_info":
          return { version: "0.1.0", channel: params.has("store") ? "store" : "direct" };
        case "list_apps":
          return apps.map((a) => ({ ...a }));
        case "refresh":
          await sleep(600);
          return {
            apps: apps.map((a) => ({ ...a })),
            selfUpdate: params.has("self") ? { version: "0.2.0", fileName: "x", size: 1 } : null,
            offline: params.has("offline"),
          };
        case "default_install_dir":
          return `C:\\Users\\you\\AppData\\Local\\${apps.find((a) => a.id === id)?.name.replace("-SS", "") ?? "App"}`;
        case "check_install_dir":
          return (args as { dir: string }).dir.toLowerCase().includes("program files") ? Promise.reject("NOT_WRITABLE") : null;
        case "studio_look":
          return { cat: null, language: null };
        case "install":
          return pretendInstall(id);
        case "uninstall": {
          await emit("launcher://progress", { id, stage: "remove", received: 0, total: null });
          await sleep(1200);
          const app = apps.find((a) => a.id === id)!;
          app.installed = null;
          app.running = false;
          return { ...app };
        }
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
