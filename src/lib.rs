use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "android"))]
use std::process::Command;
#[cfg(not(target_os = "android"))]
use tauri::menu::{Menu, MenuItem};
#[cfg(not(target_os = "android"))]
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Runtime, State, Window};
#[cfg(not(target_os = "android"))]
use tauri_plugin_dialog::DialogExt;

// Bundled desktop binaries; Android's engine ships its own.
mod accel;
#[cfg(not(target_os = "android"))]
mod binary_manager;
mod commands;
mod engine;
#[cfg(not(target_os = "android"))]
mod engine_update;
mod loopback;
mod router;
mod selftest;
mod session;
mod snapshot;
#[cfg(not(target_os = "android"))]
mod torrent;
mod jobs;
mod metadata_cache;
mod page_files;
mod probe;
mod proc;
mod queue;
mod runner;
mod ytdlp;

/// A link another app shared to U-Download before the webview was listening.
/// Links shared while the app is open arrive as the `shared-url` event.
#[tauri::command]
async fn get_shared_url<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        engine::on_engine(&app_handle, |engine| engine.take_shared_url())
            .await?
            .ok_or_else(|| "empty".to_string())
    }
    // Desktop: a link given on the command line (`u-download <link>`, or an
    // "Open with" from another app) is the shared link.
    #[cfg(not(target_os = "android"))]
    {
        let _ = app_handle;
        link_from_args(&std::env::args().skip(1).collect::<Vec<_>>()).ok_or_else(|| "empty".to_string())
    }
}

#[cfg_attr(target_os = "android", allow(dead_code))]
fn link_from_args(args: &[String]) -> Option<String> {
    args.iter()
        .find(|a| {
            let lower = a.to_ascii_lowercase();
            lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("magnet:")
                || lower.ends_with(".torrent")
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::link_from_args;

    #[test]
    fn takes_the_first_link_from_the_command_line() {
        let args: Vec<String> = ["--screenshot", "a.png", "https://youtu.be/x", "magnet:?xt=1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(link_from_args(&args).as_deref(), Some("https://youtu.be/x"));
        assert_eq!(link_from_args(&["--self-test".to_string()]), None);
    }
}

/// `Download/U-Download` on shared storage, where Android downloads land.
#[tauri::command]
async fn get_android_videos_dir<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        Ok(engine::on_engine(&app_handle, |engine| engine.info()).await??.default_output_dir)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app_handle;
        Err("unsupported".into())
    }
}

/// Updates yt-dlp in place. Extractors break whenever a site changes, so this
/// is how downloads keep working between app releases.
#[tauri::command]
async fn update_engine<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    if router::FILES_ONLY {
        return Err("This edition updates through Google Play".into());
    }
    #[cfg(target_os = "android")]
    {
        engine::on_engine(&app_handle, |engine| engine.update_ytdlp()).await?
    }
    #[cfg(not(target_os = "android"))]
    {
        tokio::task::spawn_blocking(move || engine_update::update(&app_handle))
            .await
            .map_err(|e| format!("The update could not run: {e}"))?
    }
}

#[tauri::command]
async fn check_ffmpeg<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        // ffmpeg ships inside the engine; it is usable once the engine is.
        engine::on_engine(&app_handle, |engine| engine.info()).await??;
        Ok("✅ FFmpeg: bundled with the download engine".to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let paths = binary_manager::resolve_paths(&app_handle)?;
        binary_manager::ensure_executable(&paths)?;

        match proc::hide_console(&mut Command::new(&paths.ffmpeg)).arg("-version").output() {
            Ok(output) => {
                let version = String::from_utf8_lossy(&output.stdout);
                Ok(format!(
                    "✅ FFmpeg: {}",
                    version.lines().next().unwrap_or("unknown")
                ))
            }
            Err(e) => Err(format!("❌ FFmpeg: Bundled binary not found or not executable ({})", e)),
        }
    }
}

#[tauri::command]
async fn select_output_folder<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    // yt-dlp writes through file paths, and the Android folder picker only
    // hands out content:// URIs, so Android downloads always go to the one
    // shared folder the engine can write to.
    #[cfg(target_os = "android")]
    {
        Ok(engine::on_engine(&app_handle, |engine| engine.info()).await??.default_output_dir)
    }
    #[cfg(not(target_os = "android"))]
    {
        // Waits as long as the person takes; off the async workers.
        tokio::task::spawn_blocking(move || app_handle.dialog().file().blocking_pick_folder())
            .await
            .map_err(|e| format!("The folder dialog failed: {e}"))?
            .map(|path| path.to_string())
            .ok_or_else(|| "No folder selected".to_string())
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
async fn test_dependencies<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    let info = engine::on_engine(&app_handle, |engine| engine.info()).await??;
    // youtubedl-android only records a version after its first self-update;
    // until then, yt-dlp is asked directly.
    let version = if info.ytdlp_version == "unknown" {
        let app = app_handle.clone();
        tokio::task::spawn_blocking(move || engine::capture(&app, &["--version".to_string()], false))
            .await
            .map_err(|e| format!("Version check failed: {e}"))?
            .map(|out| out.trim().to_string())
            .unwrap_or_else(|e| format!("unknown ({e})"))
    } else {
        info.ytdlp_version
    };
    Ok([
        format!("✅ yt-dlp: {version}"),
        "✅ aria2c, ffmpeg, QuickJS: bundled with the download engine".to_string(),
        "✅ Saving to: Download/U-Download".to_string(),
    ]
    .join("\n"))
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn test_dependencies<R: Runtime>(app_handle: AppHandle<R>) -> Result<String, String> {
    let mut paths = binary_manager::resolve_paths(&app_handle)?;
    binary_manager::ensure_executable(&paths)?;
    paths.yt_dlp = engine_update::preferred(&app_handle, paths.yt_dlp);
    let mut results = Vec::new();

    // Test yt-dlp (bundled)
    match proc::hide_console(&mut Command::new(&paths.yt_dlp)).arg("--version").output() {
        Ok(output) => {
            let version = String::from_utf8_lossy(&output.stdout);
            results.push(format!("✅ yt-dlp: {}", version.trim()));
        }
        Err(e) => {
            results.push(format!("❌ yt-dlp: Bundled binary error ({})", e));
        }
    }

    // Test aria2c (bundled)
    match proc::hide_console(&mut Command::new(&paths.aria2c)).arg("--version").output() {
        Ok(output) => {
            let version = String::from_utf8_lossy(&output.stdout);
            results.push(format!(
                "✅ aria2c: {}",
                version.lines().next().unwrap_or("unknown")
            ));
        }
        Err(e) => {
            results.push(format!("❌ aria2c: Bundled binary error ({})", e));
        }
    }

    // Reported because its absence is silent until a download fails: the
    // bundled ffmpeg is built against OpenSSL with no trust store of its own,
    // so with no CA bundle every HTTPS fetch it makes — including every
    // trimmed download, which yt-dlp routes through ffmpeg — dies with
    // "certificate verify failed".
    match &paths.ca_cert {
        Some(ca) => results.push(format!("✅ CA bundle: {}", ca.display())),
        None => results.push(
            "⚠️ CA bundle: none found — HTTPS fetches made by ffmpeg may fail certificate verification"
                .to_string(),
        ),
    }

    // Reported because it is optional and its absence is silent otherwise: with
    // no JS runtime, recent yt-dlp finds no usable YouTube format at all.
    match binary_manager::resolve_js_runtime(&paths) {
        Some(rt) => results.push(format!("✅ JS runtime: {} ({})", rt.name, rt.path.display())),
        None => results.push(
            "⚠️ JS runtime: none found — YouTube extraction may return no usable formats"
                .to_string(),
        ),
    }

    Ok(results.join("\n"))
}

/// The concurrency the UI last asked for.
///
/// Only `enqueue_job` carries a concurrency argument, but cancelling, pausing
/// and resuming all change how many slots are free and therefore all need to
/// re-run the scheduler. They read the last requested value from here rather
/// than guessing a default that could under-dispatch.
type ConcurrencyState = Arc<AtomicU32>;

const DEFAULT_CONCURRENCY: u32 = 2;

async fn runner_context<R: Runtime>(
    window: &Window<R>,
    concurrency: u32,
) -> Result<runner::RunnerContext, String> {
    let settings = window.state::<commands::SharedEngineSettings>().inner().clone();
    let rate_limit = settings.rate_limit.load(Ordering::Relaxed);
    let accel = runner::AccelContext {
        settings: accel::Settings {
            connections: settings.connections.load(Ordering::Relaxed),
            min_split: accel::MIN_SPLIT,
        },
        limiter: settings.limiter.clone(),
    };
    #[cfg(target_os = "android")]
    {
        // Waits out the engine's first-launch unpack, so a job is never
        // queued against an engine that cannot start.
        let info = engine::on_engine(window.app_handle(), |engine| engine.info()).await??;
        Ok(runner::RunnerContext {
            toolchain: ytdlp::Toolchain::Android {
                ca_bundle: info.ca_bundle,
                temp_dir: info.temp_dir,
            },
            accel,
            concurrency: concurrency.max(1),
            rate_limit,
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        let paths = binary_manager::resolve_paths(window.app_handle())?;
        binary_manager::ensure_executable(&paths)?;
        let js_runtime = binary_manager::resolve_js_runtime(&paths);
        Ok(runner::RunnerContext {
            toolchain: ytdlp::Toolchain::Desktop {
                ffmpeg: paths.ffmpeg.to_string_lossy().into_owned(),
                js_runtime: js_runtime.map(|rt| rt.flag_value()),
            },
            yt_dlp: engine_update::preferred(window.app_handle(), paths.yt_dlp),
            binaries_dir: paths.dir,
            aria2c: paths.aria2c,
            ca_bundle: paths.ca_cert.map(|p| p.to_string_lossy().into_owned()),
            accel,
            concurrency: concurrency.max(1),
            rate_limit,
        })
    }
}

// Tauri commands take their arguments as named JSON fields; a struct would
// only move the same eleven names into a type the webview must match.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn enqueue_job<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
    concurrency_state: State<'_, ConcurrencyState>,
    metadata_cache: State<'_, metadata_cache::SharedMetadataCache>,
    url: String,
    format: ytdlp::FormatChoice,
    trim: Option<ytdlp::TrimRange>,
    output_folder: String,
    concurrency: Option<u32>,
    kind: Option<router::LinkKind>,
    options: Option<ytdlp::MediaOptions>,
) -> Result<jobs::JobId, String> {
    let url = url.trim().to_string();
    let kind = match kind {
        Some(kind) if !router::FILES_ONLY => kind,
        _ => router::classify(&url),
    };
    if kind == router::LinkKind::Search {
        return Err("That is not a link. Search for it instead, or paste the full address.".into());
    }
    if router::FILES_ONLY && kind == router::LinkKind::Media {
        return Err(router::FILES_ONLY_REFUSAL.into());
    }
    let options = options.unwrap_or_default().validated()?;
    if output_folder.trim().is_empty() {
        return Err("Choose a folder to save into first".into());
    }
    // Resolved before the job is inserted, so a missing binary is reported to
    // the caller instead of leaving a job queued that can never start.
    let ctx = runner_context(&window, concurrency.unwrap_or(DEFAULT_CONCURRENCY)).await?;
    concurrency_state.store(ctx.concurrency, Ordering::Relaxed);

    // Lock scope: one insert.
    let id = {
        let mut reg = registry.lock().unwrap();
        reg.insert(jobs::Job::new(url.clone(), format, trim, output_folder).with_kind(kind, options))
    };

    // Announced before dispatch, because `pump` emits only for the jobs it can
    // actually claim. The frontend populates its map from `list_jobs` once at
    // mount and from events thereafter, so an enqueue beyond the concurrency
    // limit would otherwise not appear in the UI at all until a slot freed up.
    runner::emit_job(&window, registry.inner(), &id);

    runner::pump(window.clone(), registry.inner().clone(), ctx);

    // Deliberately not awaited: fetching title/thumbnail is a network round
    // trip through yt-dlp (`--dump-single-json`) that can take several
    // seconds, and `enqueue_job` must return immediately so the job appears
    // in the queue right away rather than the UI waiting on it. This task
    // runs entirely off that path, on the async runtime rather than the
    // caller's turn, and reports back via its own `job-updated` emit once it
    // lands — same pattern as every progress update the runner emits.
    //
    // A probe failure (age-gated video, offline, unsupported site, ...) must
    // not fail the job: it is logged and nothing is written, leaving the job
    // exactly as usable as it was — the frontend falls back to the raw URL
    // and no thumbnail. See `probe::fetch_job_metadata` and
    // `jobs::JobRegistry::set_metadata` for the empty-means-unknown contract
    // that makes this safe regardless of whether the download's own
    // filename-stem guess (`set_output_path`) landed first.
    // Only media pages have a title and thumbnail to look up; a file's name
    // arrives with its first response and a torrent's from its metadata.
    if kind == router::LinkKind::Media {
        let window = window.clone();
        let registry = registry.inner().clone();
        // The same cache `resolve_preview` reads, cloned out of managed state
        // like `registry` above. If the trim panel already probed this URL the
        // fetch below returns immediately; if that probe is still running, this
        // waits on it instead of starting a second one.
        let cache = metadata_cache.inner().clone();
        let app_handle = window.app_handle().clone();
        let id = id.clone();
        tokio::spawn(async move {
            match probe::fetch_job_metadata(&app_handle, &cache, &url).await {
                Ok(meta) => {
                    // Lock scope: two conditional string writes, no I/O.
                    {
                        registry.lock().unwrap().set_metadata(&id, &meta.title, &meta.thumbnail);
                    }
                    runner::emit_job(&window, &registry, &id);
                }
                Err(e) => {
                    eprintln!("Metadata probe failed for job {id}: {e}");
                }
            }
        });
    }

    Ok(id)
}

#[tauri::command]
fn list_jobs(registry: State<'_, jobs::SharedJobs>) -> Vec<jobs::Job> {
    // Lock scope: one snapshot of the registry.
    registry.lock().unwrap().list()
}

#[tauri::command]
async fn cancel_job<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
    concurrency_state: State<'_, ConcurrencyState>,
    job_id: jobs::JobId,
) -> Result<(), String> {
    let (was_running, idle) = {
        // Lock scope: map writes only — `cancel` hands the kill and the reap
        // to a detached thread precisely so this does not block.
        let mut reg = registry.lock().unwrap();
        let was_running = is_running(&reg, &job_id);
        // Paused, or waiting its turn after a resume: no run will clean up its
        // partial files. One that is still winding down cleans up itself.
        let idle = reg.get(&job_id).filter(|j| !j.status.is_terminal() && !reg.has_run(&job_id));
        reg.cancel(&job_id);
        (was_running, idle)
    };
    if let Some(job) = idle {
        match runner_context(&window, concurrency_state.load(Ordering::Relaxed)).await {
            Ok(ctx) => runner::discard_partials(&ctx, &job),
            Err(e) => eprintln!("Could not clear the partial files of job {job_id}: {e}"),
        }
    }
    stop_engine_job(&window, &job_id, was_running).await;
    runner::emit_job(&window, registry.inner(), &job_id);
    repump(&window, &registry, &concurrency_state).await;
    Ok(())
}

#[tauri::command]
async fn pause_job<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
    concurrency_state: State<'_, ConcurrencyState>,
    job_id: jobs::JobId,
) -> Result<(), String> {
    let was_running = {
        // Lock scope: map writes only. Pausing an in-flight job goes through
        // the same non-blocking `cancel` as above.
        let mut reg = registry.lock().unwrap();
        let was_running = is_running(&reg, &job_id);
        queue::pause(&mut reg, &job_id);
        was_running
    };
    stop_engine_job(&window, &job_id, was_running).await;
    runner::emit_job(&window, registry.inner(), &job_id);
    repump(&window, &registry, &concurrency_state).await;
    Ok(())
}

#[tauri::command]
async fn resume_job<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
    concurrency_state: State<'_, ConcurrencyState>,
    job_id: jobs::JobId,
) -> Result<(), String> {
    {
        // Lock scope: one status write.
        let mut reg = registry.lock().unwrap();
        queue::resume(&mut reg, &job_id);
    }
    runner::emit_job(&window, registry.inner(), &job_id);
    // Without this the resumed job would sit in `Queued` until some unrelated
    // job finished or another was enqueued.
    repump(&window, &registry, &concurrency_state).await;
    Ok(())
}

/// Whether a job has a yt-dlp invocation that a cancel or pause must stop.
fn is_running(reg: &jobs::JobRegistry, id: &jobs::JobId) -> bool {
    // The native engine watches its own stop flag.
    reg.get(id).is_some_and(|job| job.status.is_active() && job.kind != router::LinkKind::File)
}

/// Stops the engine's process for a job the registry just cancelled or paused.
///
/// Desktop needs nothing here: the registry owns the child and kills it. On
/// Android the process belongs to the engine, so it is told separately — and
/// only for running jobs, since a cancel id it never sees again would stay in
/// its pending-cancel set for the life of the process.
async fn stop_engine_job<R: Runtime>(window: &Window<R>, id: &jobs::JobId, was_running: bool) {
    #[cfg(target_os = "android")]
    if was_running {
        let id = id.clone();
        if let Err(e) = engine::on_engine(window.app_handle(), move |engine| engine.cancel(&id)).await {
            eprintln!("Could not stop engine job: {e}");
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = (window, id, was_running);
}

/// Pauses every download that is waiting or running.
#[tauri::command]
async fn pause_all<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
) -> Result<(), String> {
    let paused = {
        // Lock scope: one pass over the list. All of them in one scope, so no
        // freed slot starts the next job half-way through.
        let mut reg = registry.lock().unwrap();
        let ids: Vec<_> = reg
            .list()
            .into_iter()
            .filter(|j| !j.status.is_terminal() && j.status != jobs::JobStatus::Paused)
            .map(|j| j.id)
            .collect();
        ids.into_iter()
            .map(|id| {
                let was_running = is_running(&reg, &id);
                queue::pause(&mut reg, &id);
                (id, was_running)
            })
            .collect::<Vec<_>>()
    };
    for (id, was_running) in paused {
        stop_engine_job(&window, &id, was_running).await;
        runner::emit_job(&window, registry.inner(), &id);
    }
    Ok(())
}

/// Puts every paused download back in the queue.
#[tauri::command]
async fn resume_all<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
    concurrency_state: State<'_, ConcurrencyState>,
) -> Result<(), String> {
    let resumed = {
        // Lock scope: one status write per paused job.
        let mut reg = registry.lock().unwrap();
        let ids: Vec<_> =
            reg.list().into_iter().filter(|j| j.status == jobs::JobStatus::Paused).map(|j| j.id).collect();
        ids.iter().for_each(|id| queue::resume(&mut reg, id));
        ids
    };
    for id in &resumed {
        runner::emit_job(&window, registry.inner(), id);
    }
    repump(&window, &registry, &concurrency_state).await;
    Ok(())
}

/// Takes one finished, failed or cancelled job off the list. Its file stays.
#[tauri::command]
fn remove_job<R: Runtime>(window: Window<R>, registry: State<'_, jobs::SharedJobs>, job_id: jobs::JobId) {
    use tauri::Emitter;
    if registry.lock().unwrap().remove(&job_id) {
        let _ = window.emit("jobs-cleared", [job_id]);
    }
}

/// Opens a finished download in the app the system uses for it. Takes a job,
/// not a path, so the interface can only ever open files it downloaded.
#[tauri::command]
async fn open_job<R: Runtime>(
    app_handle: AppHandle<R>,
    registry: State<'_, jobs::SharedJobs>,
    job_id: jobs::JobId,
) -> Result<(), String> {
    let path = { registry.lock().unwrap().get(&job_id) }
        .and_then(|job| job.output_path)
        .ok_or("That download has no file")?;
    if !path.exists() {
        return Err("The file is no longer there. It was moved or deleted.".into());
    }
    let path = path.to_string_lossy().into_owned();
    #[cfg(target_os = "android")]
    {
        engine::on_engine(&app_handle, move |engine| engine.open_file(&path)).await?
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app_handle.opener().open_path(path, None::<&str>).map_err(|e| format!("The file could not be opened: {e}"))
    }
}

/// Applies "downloads at once" right away instead of at the next download.
#[tauri::command]
async fn set_concurrency<R: Runtime>(
    window: Window<R>,
    registry: State<'_, jobs::SharedJobs>,
    concurrency_state: State<'_, ConcurrencyState>,
    concurrency: u32,
) -> Result<(), String> {
    concurrency_state.store(concurrency.max(1), Ordering::Relaxed);
    let waiting = { !registry.lock().unwrap().queued_ids().is_empty() };
    if waiting {
        repump(&window, &registry, &concurrency_state).await;
    }
    Ok(())
}

/// Re-runs the scheduler after a command changed how many slots are free.
///
/// A binary that cannot be resolved must not turn a successful cancel, pause
/// or resume into an error — the state change already happened — so a failed
/// context simply means nothing is dispatched.
async fn repump<R: Runtime>(
    window: &Window<R>,
    registry: &State<'_, jobs::SharedJobs>,
    concurrency_state: &State<'_, ConcurrencyState>,
) {
    if let Ok(ctx) = runner_context(window, concurrency_state.load(Ordering::Relaxed)).await {
        runner::pump(window.clone(), registry.inner().clone(), ctx);
    }
}

/// Builds the main window from tauri.conf.json (`create: false` there), so a
/// check run can open it without taking focus from whatever the person is
/// doing.
fn open_main_window<R: Runtime>(
    app: &mut tauri::App<R>,
    mode: &selftest::Mode,
    selftest_state: &selftest::SharedSelfTest,
) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg_attr(not(desktop), allow(unused_variables))] // Phones have no focus to steal.
    let quiet = *mode != selftest::Mode::Normal;
    #[cfg(target_os = "macos")]
    if quiet {
        // An accessory app never becomes the active app on launch.
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
    let config = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .ok_or("tauri.conf.json defines no window")?;
    // Read by the interface before it draws, so the Play edition never shows
    // controls it does not have.
    let edition = if router::FILES_ONLY { "play" } else { "full" };
    let builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?
        .initialization_script(format!("window.__UDL_EDITION__ = \"{edition}\";"));
    #[cfg(desktop)]
    let builder = builder.focused(!quiet);
    #[cfg(desktop)]
    let builder = match selftest::window_size_from_args(&std::env::args().collect::<Vec<_>>()) {
        Some((w, h)) => builder.min_inner_size(w, h).inner_size(w, h),
        None => builder,
    };
    let window = builder.build()?;

    match mode.clone() {
        selftest::Mode::Normal => {}
        selftest::Mode::SelfTest(out) => {
            let test = selftest::start(app.handle(), out)?;
            if let Ok(mut slot) = selftest_state.lock() {
                *slot = Some(test);
            }
        }
        selftest::Mode::Screenshot(out) => {
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // About 120 frames at 60 Hz once the page has loaded and its
                // entrance motion has settled.
                // `UDL_SHOT_DELAY_MS` lets a check wait for slow content (a
                // preview copy downloading); capped so a typo cannot hang it.
                let delay = std::env::var("UDL_SHOT_DELAY_MS")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
                    .map_or(SCREENSHOT_DELAY_MS, |ms| ms.clamp(500, 120_000));
                std::thread::sleep(std::time::Duration::from_millis(delay));
                let exit = handle.clone();
                let started = snapshot::capture(&window, out, move |result| {
                    let code = match result {
                        Ok(()) => 0,
                        Err(e) => {
                            eprintln!("screenshot: {e}");
                            1
                        }
                    };
                    exit.exit(code);
                });
                if let Err(e) = started {
                    eprintln!("screenshot: {e}");
                    handle.exit(1);
                }
            });
        }
    }
    Ok(())
}

const SCREENSHOT_DELAY_MS: u64 = 4000;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let job_registry: jobs::SharedJobs = Arc::new(Mutex::new(jobs::JobRegistry::new()));
    let concurrency_state: ConcurrencyState = Arc::new(AtomicU32::new(DEFAULT_CONCURRENCY));
    // One cache for the whole session, shared by the trim panel's preview probe
    // and the job queue's metadata fetch — the two callers that used to make the
    // same 35-second `yt-dlp --dump-single-json` call separately.
    let metadata_cache: metadata_cache::SharedMetadataCache = metadata_cache::new_shared();
    let args: Vec<String> = std::env::args().collect();
    let mode = selftest::mode_from_args(&args);
    let selftest_state: selftest::SharedSelfTest = Arc::new(Mutex::new(None));

    let builder = tauri::Builder::default();
    // First, as the plugin asks: a second launch hands its link to the running
    // app and exits, instead of two apps writing one download list.
    #[cfg(desktop)]
    let builder = if mode == selftest::Mode::Normal {
        builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            use tauri::Emitter;
            show_main_window(app);
            if let Some(link) = link_from_args(args.get(1..).unwrap_or_default()) {
                let _ = app.emit("shared-url", link);
            }
        }))
    } else {
        builder
    };
    let builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(job_registry.clone())
        .manage(concurrency_state)
        .manage(metadata_cache)
        .manage(commands::new_engine_settings())
        .manage(selftest_state.clone());

    // Self-update, verified against the minisign public key in tauri.conf.json.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_udl_engine::init());

    let builder = builder.invoke_handler(tauri::generate_handler![
        select_output_folder,
        test_dependencies,
        check_ffmpeg,
        get_shared_url,
        get_android_videos_dir,
        update_engine,
        enqueue_job,
        list_jobs,
        cancel_job,
        pause_job,
        resume_job,
        pause_all,
        resume_all,
        remove_job,
        open_job,
        set_concurrency,
        probe::resolve_preview,
        probe::fetch_preview_proxy,
        commands::classify_link,
        page_files::find_page_files,
        commands::inspect_link,
        commands::search_media,
        commands::get_engine_settings,
        commands::set_engine_settings,
        commands::clear_finished,
        selftest::selftest_config,
        selftest::selftest_finish,
        selftest::selftest_snapshot
    ]);

    // Check runs use a throwaway list, never the person's own.
    let keep_session = mode == selftest::Mode::Normal;
    let quit_registry = job_registry.clone();

    builder
        .setup(move |_app| {
            // Before the window, whose first act is to ask for the list.
            if keep_session {
                let path = _app.path().app_data_dir()?.join(session::FILE_NAME);
                {
                    job_registry.lock().unwrap().restore(session::load(&path));
                }
                session::autosave(path, job_registry.clone());
            }
            open_main_window(_app, &mode, &selftest_state)?;
            #[cfg(not(target_os = "android"))]
            let app = _app;
            #[cfg(not(target_os = "android"))]
            if mode == selftest::Mode::Normal {
                let show_item = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
                let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

                let _tray = TrayIconBuilder::new()
                    .icon(app.default_window_icon().unwrap().clone())
                    .menu(&menu)
                    .tooltip("U-Download")
                    .on_menu_event(|app, event| {
                        if event.id.as_ref() == "show" {
                            show_main_window(app);
                        } else if event.id.as_ref() == "quit" {
                            let app_handle = app.clone();
                            app.dialog()
                                .message("Are you sure you want to quit U-Download?")
                                .title("Quit Confirmation")
                                .kind(tauri_plugin_dialog::MessageDialogKind::Info)
                                .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                                    "Yes".to_owned(),
                                    "No".to_owned(),
                                ))
                                .show(move |answer| {
                                    if answer {
                                        std::thread::spawn(move || {
                                            app_handle.exit(0);
                                        });
                                    }
                                });
                        }
                    })
                    .build(app)?;
            }
            Ok(())
        })
        // Closing the window leaves downloads running: it hides, and the tray,
        // the Dock or a second launch brings it back. Without `prevent_close`
        // the window is destroyed, and losing its last window ends the app.
        // Check runs have no tray to come back from, and Android closes as usual.
        .on_window_event(move |_window, _event| {
            #[cfg(desktop)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = _event {
                if keep_session {
                    api.prevent_close();
                    if let Err(e) = _window.hide() {
                        eprintln!("Could not hide the window: {e}");
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(move |_app, event| match event {
            // Closing the window only hides it; the Dock icon brings it back.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => show_main_window(_app),
            tauri::RunEvent::Exit => quit(_app, &quit_registry, keep_session),
            _ => {}
        });
}

#[cfg(desktop)]
fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Ends every downloader process and saves the list. The downloaders run in
/// process groups of their own and would carry on without the app.
fn quit<R: Runtime>(app: &AppHandle<R>, jobs: &jobs::SharedJobs, keep_session: bool) {
    let children = { jobs.lock().unwrap().stop_all() };
    for mut child in children {
        proc::kill_tree(&mut child);
        let _ = child.wait();
    }
    if keep_session {
        match app.path().app_data_dir() {
            Ok(dir) => session::save(&dir.join(session::FILE_NAME), jobs),
            Err(e) => eprintln!("session: no data folder to save the download list in: {e}"),
        }
    }
}
