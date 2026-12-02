//! What the window can ask for.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
#[cfg(not(feature = "store"))]
use tauri::Emitter;
use tauri::{AppHandle, State};

use crate::bridge;
use crate::catalog::{self, Catalog, CatalogApp, Localized};
use crate::detect::{self, Installed};
use crate::releases::{self, Release};

#[cfg(not(feature = "store"))]
pub const EVENT_PROGRESS: &str = "launcher://progress";
/// How long a release lookup stays fresh.
const RELEASE_TTL: Duration = Duration::from_secs(5 * 60);

pub struct AppState {
    pub catalog: Mutex<Catalog>,
    remote_checked: Mutex<bool>,
    releases: Mutex<HashMap<String, (Instant, Option<Release>)>>,
    busy: Mutex<HashSet<String>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            catalog: Mutex::new(catalog::built_in()),
            remote_checked: Mutex::new(false),
            releases: Mutex::new(HashMap::new()),
            busy: Mutex::new(HashSet::new()),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub const CHANNEL: &str = if cfg!(feature = "store") {
    "store"
} else {
    "direct"
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherInfo {
    pub version: &'static str,
    /// "direct" (website/GitHub) or "store".
    pub channel: &'static str,
}

#[tauri::command]
pub fn launcher_info() -> LauncherInfo {
    LauncherInfo {
        version: env!("CARGO_PKG_VERSION"),
        channel: CHANNEL,
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub mark: String,
    pub tagline: Localized,
    pub page: Localized,
    pub store_id: Option<String>,
    pub installed: Option<Installed>,
    pub running: bool,
    /// The newest published installer, once looked up; `None` also before the first lookup.
    pub latest: Option<Release>,
    /// Whether `latest` has been looked up (a `None` after that means "not released yet").
    pub checked: bool,
    pub busy: bool,
}

fn view(state: &AppState, app: &CatalogApp) -> AppView {
    let cached = lock(&state.releases).get(&app.id).cloned();
    let installed = detect::installed(app);
    let running = installed.is_some() && detect::running(app);
    AppView {
        id: app.id.clone(),
        name: app.name.clone(),
        mark: app.mark.clone(),
        tagline: app.tagline.clone(),
        page: app.page.clone(),
        store_id: app.store_id.clone(),
        installed,
        running,
        checked: cached.is_some(),
        latest: cached.and_then(|(_, r)| r),
        busy: lock(&state.busy).contains(&app.id),
    }
}

fn views(state: &AppState) -> Vec<AppView> {
    let apps: Vec<CatalogApp> = lock(&state.catalog)
        .apps
        .iter()
        .filter(|a| !a.is_self)
        .cloned()
        .collect();
    apps.iter().map(|a| view(state, a)).collect()
}

/// The cards, from this computer alone (no network): fast, for the first paint and polling.
#[tauri::command]
pub fn list_apps(state: State<'_, AppState>) -> Vec<AppView> {
    views(&state)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refreshed {
    pub apps: Vec<AppView>,
    /// The launcher's own newer version, if there is one (website/GitHub build only).
    pub self_update: Option<Release>,
    /// Some lookups failed (no internet, GitHub busy).
    pub offline: bool,
}

/// Reads the website's catalog (once per run) and every app's newest release.
#[tauri::command]
pub async fn refresh(state: State<'_, AppState>, force: bool) -> Result<Refreshed, String> {
    let client = releases::client()?;
    let check_remote = force || !*lock(&state.remote_checked);
    if check_remote {
        let fetched = async {
            let get = |url: String| {
                let client = client.clone();
                async move {
                    let r = client.get(url).send().await.ok()?.error_for_status().ok()?;
                    r.bytes().await.ok()
                }
            };
            let (body, sig) = (
                get(catalog::REMOTE_URL.into()).await?,
                get(format!("{}.sig", catalog::REMOTE_URL)).await?,
            );
            Some((body, String::from_utf8_lossy(&sig).into_owned()))
        }
        .await;
        let chosen = catalog::choose(fetched.as_ref().map(|(b, s)| (b.as_ref(), s.as_str())));
        *lock(&state.catalog) = chosen;
        *lock(&state.remote_checked) = true;
    }

    let apps: Vec<CatalogApp> = lock(&state.catalog).apps.clone();
    let mut offline = false;
    // Side by side: one GitHub request per app.
    let handles: Vec<_> = apps
        .iter()
        .map(|app| {
            let client = client.clone();
            let app = app.clone();
            let fresh = lock(&state.releases)
                .get(&app.id)
                .filter(|(at, _)| !force && at.elapsed() < RELEASE_TTL)
                .cloned();
            tauri::async_runtime::spawn(async move {
                match fresh {
                    Some((_, release)) => (app.id.clone(), Ok(release)),
                    None => (app.id.clone(), releases::latest(&client, &app).await),
                }
            })
        })
        .collect();
    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        results.push(handle.await.map_err(|e| e.to_string())?);
    }
    for (id, result) in results {
        match result {
            Ok(release) => {
                lock(&state.releases).insert(id, (Instant::now(), release));
            }
            Err(_) => offline = true,
        }
    }

    let self_update = if cfg!(feature = "store") {
        None
    } else {
        let catalog = lock(&state.catalog);
        let own = catalog
            .apps
            .iter()
            .find(|a| a.is_self)
            .map(|a| a.id.clone());
        own.and_then(|id| lock(&state.releases).get(&id).and_then(|(_, r)| r.clone()))
            .filter(|r| catalog::newer(&r.version, env!("CARGO_PKG_VERSION")))
    };
    Ok(Refreshed {
        apps: views(&state),
        self_update,
        offline,
    })
}

fn find_app(state: &AppState, id: &str) -> Result<CatalogApp, String> {
    lock(&state.catalog)
        .app(id)
        .cloned()
        .ok_or_else(|| "UNKNOWN_APP".to_string())
}

#[tauri::command]
pub fn open_app(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let app = find_app(&state, &id)?;
    let exe = detect::installed(&app)
        .and_then(|i| i.exe)
        .ok_or("NOT_INSTALLED")?;
    bridge::launch(std::path::Path::new(&exe), &[]).map_err(|e| e.to_string())
}

/// Opens a page in the browser or a Windows page. Only the studio's own places, the Store and
/// Windows' app settings.
#[tauri::command]
pub fn open_link(url: String) -> Result<(), String> {
    let allowed = [
        "https://catailstudio.com/",
        "https://github.com/Catail-Studio/",
        "ms-windows-store://",
        "ms-settings:appsfeatures",
    ];
    if !allowed.iter().any(|p| url.starts_with(p)) {
        return Err("LINK_NOT_ALLOWED".into());
    }
    std::process::Command::new("explorer")
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Where an app goes unless the person picks another folder: the installer's own default,
/// `%LOCALAPPDATA%\<product name>`.
#[tauri::command]
pub fn default_install_dir(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let app = find_app(&state, &id)?;
    let base = std::env::var_os("LOCALAPPDATA").ok_or("NO_LOCALAPPDATA")?;
    Ok(std::path::PathBuf::from(base)
        .join(&app.uninstall_key)
        .display()
        .to_string())
}

/// Checks a folder the person picked before anything is downloaded.
#[cfg(not(feature = "store"))]
#[tauri::command]
pub fn check_install_dir(dir: String) -> Result<(), String> {
    crate::install::check_folder(std::path::Path::new(dir.trim()))
}

#[cfg(feature = "store")]
#[tauri::command]
pub fn check_install_dir(_dir: String) -> Result<(), String> {
    Err("STORE_BUILD".into())
}

#[derive(Serialize, Default)]
pub struct Look {
    pub cat: Option<String>,
    pub language: Option<String>,
}

/// The cat and language of the studio's other apps (Catail-SS first), to dress alike.
#[tauri::command]
pub fn studio_look() -> Look {
    [bridge::CATAIL, bridge::CONVERT, bridge::PDF]
        .iter()
        .filter_map(|app| bridge::read(app))
        .find(|p| !p.cat.is_empty())
        .map(|p| Look {
            cat: Some(p.cat),
            language: Some(p.language).filter(|l| !l.is_empty()),
        })
        .unwrap_or_default()
}

/// Notes the launcher's own cat and language in the bridge folder.
#[tauri::command]
pub fn announce(cat: String, language: String) {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    bridge::announce(&bridge::Presence {
        app: bridge::LAUNCHER.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        exe,
        cat,
        language,
        queue: None,
    });
}

// ---- Installing: website/GitHub build only -------------------------------------------------

#[cfg(not(feature = "store"))]
struct Busy<'a> {
    state: &'a AppState,
    id: String,
}

#[cfg(not(feature = "store"))]
impl<'a> Busy<'a> {
    fn take(state: &'a AppState, id: &str) -> Result<Self, String> {
        if !lock(&state.busy).insert(id.to_string()) {
            return Err("BUSY".into());
        }
        Ok(Self {
            state,
            id: id.to_string(),
        })
    }
}

#[cfg(not(feature = "store"))]
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        lock(&self.state.busy).remove(&self.id);
    }
}

#[cfg(not(feature = "store"))]
async fn release_for(
    state: &AppState,
    client: &reqwest::Client,
    app: &CatalogApp,
) -> Result<Release, String> {
    let cached = lock(&state.releases)
        .get(&app.id)
        .filter(|(at, _)| at.elapsed() < RELEASE_TTL)
        .cloned();
    let release = match cached {
        Some((_, r)) => r,
        None => {
            let r = releases::latest(client, app).await?;
            lock(&state.releases).insert(app.id.clone(), (Instant::now(), r.clone()));
            r
        }
    };
    release.ok_or_else(|| "NOT_RELEASED".to_string())
}

/// Installs the app, or updates it to the newest version. A running copy is closed by the
/// installer and opened again afterwards.
#[cfg(not(feature = "store"))]
#[tauri::command]
pub async fn install(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    id: String,
    choices: Option<crate::install::Choices>,
) -> Result<AppView, String> {
    use crate::install as inst;

    let app = find_app(&state, &id)?;
    let _busy = Busy::take(&state, &id)?;
    let client = releases::client()?;
    let release = release_for(&state, &client, &app).await?;
    let before = detect::installed(&app);
    let reopen = before.is_some() && detect::running(&app);
    let choices = choices.unwrap_or_default();
    // An update keeps its folder and shortcuts and reopens the app if it was open; a new
    // install does what the person picked.
    let run = if before.is_some() {
        inst::Run {
            update: true,
            open_after: reopen,
            ..Default::default()
        }
    } else {
        if let Some(dir) = choices.dir.as_deref().filter(|d| !d.trim().is_empty()) {
            inst::check_folder(std::path::Path::new(dir.trim()))?;
        }
        inst::Run {
            update: false,
            shortcut: choices.desktop_shortcut,
            open_after: choices.open_after,
            dir: choices.dir.clone(),
        }
    };
    let emit = |p: inst::Progress| {
        let _ = app_handle.emit(EVENT_PROGRESS, p);
    };
    let file = inst::fetch(&client, &app, &release, &emit).await?;
    emit(inst::Progress {
        id: id.clone(),
        stage: "install",
        received: 0,
        total: None,
    });
    tauri::async_runtime::spawn_blocking(move || inst::run_installer(&file, &run))
        .await
        .map_err(|e| e.to_string())??;
    drop(_busy);
    Ok(view(&state, &app))
}

#[cfg(not(feature = "store"))]
#[tauri::command]
pub async fn uninstall(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AppView, String> {
    let app = find_app(&state, &id)?;
    let _busy = Busy::take(&state, &id)?;
    let _ = app_handle.emit(
        EVENT_PROGRESS,
        crate::install::Progress {
            id: id.clone(),
            stage: "remove",
            received: 0,
            total: None,
        },
    );
    let target = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::install::uninstall(&target))
        .await
        .map_err(|e| e.to_string())??;
    drop(_busy);
    Ok(view(&state, &app))
}

/// Downloads the launcher's own newer version, starts its installer and quits; the installer
/// opens the new launcher when it is done.
#[cfg(not(feature = "store"))]
#[tauri::command]
pub async fn update_self(app_handle: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use crate::install as inst;

    let app = lock(&state.catalog)
        .apps
        .iter()
        .find(|a| a.is_self)
        .cloned()
        .ok_or("UNKNOWN_APP")?;
    let _busy = Busy::take(&state, &app.id)?;
    let client = releases::client()?;
    let release = release_for(&state, &client, &app).await?;
    if !catalog::newer(&release.version, env!("CARGO_PKG_VERSION")) {
        return Err("UP_TO_DATE".into());
    }
    let emit = |p: inst::Progress| {
        let _ = app_handle.emit(EVENT_PROGRESS, p);
    };
    let file = inst::fetch(&client, &app, &release, &emit).await?;
    inst::start_installer(&file)?;
    app_handle.exit(0);
    Ok(())
}

// The Store build answers these too, so the window code stays the same; it never installs.
#[cfg(feature = "store")]
#[tauri::command]
pub async fn install(
    _app_handle: AppHandle,
    _state: State<'_, AppState>,
    _id: String,
    _choices: Option<serde_json::Value>,
) -> Result<AppView, String> {
    Err("STORE_BUILD".into())
}

#[cfg(feature = "store")]
#[tauri::command]
pub async fn uninstall(
    _app_handle: AppHandle,
    _state: State<'_, AppState>,
    _id: String,
) -> Result<AppView, String> {
    Err("STORE_BUILD".into())
}

#[cfg(feature = "store")]
#[tauri::command]
pub async fn update_self(
    _app_handle: AppHandle,
    _state: State<'_, AppState>,
) -> Result<(), String> {
    Err("STORE_BUILD".into())
}
