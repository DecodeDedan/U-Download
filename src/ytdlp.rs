use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct TrimRange {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Mp4,
    Mp3,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum FormatChoice {
    Quick { kind: MediaKind, height: Option<u32> },
    Exact { format_id: String },
}

#[derive(Debug, Clone)]
pub struct DownloadSpec {
    pub url: String,
    pub format: FormatChoice,
    pub trim: Option<TrimRange>,
    /// The person's folder. Finished files are moved here.
    pub output_folder: String,
    /// File name template, relative to `output_folder`.
    pub output_template: String,
    /// This job's own folder for unfinished files.
    pub temp_dir: String,
    pub options: MediaOptions,
}

/// The Seal/Stacher-style choices a media job carries. Every field arrives
/// from the webview, so `validated` is applied before any of it reaches a
/// command line.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MediaOptions {
    /// Download every item of a playlist link instead of only the one video.
    pub playlist: bool,
    /// yt-dlp `-I` item spec such as `1-5,8`.
    pub playlist_items: Option<String>,
    pub subtitles: bool,
    pub subtitle_langs: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    /// Cut sponsor, self-promotion and interaction-reminder segments.
    pub sponsorblock: bool,
    /// Skip formats a site marks as watermarked (TikTok, Douyin).
    pub no_watermark: bool,
    /// Desktop only: read the site's login from this browser.
    pub cookies_browser: Option<String>,
    /// Audio-only container: mp3, m4a, opus, flac or wav.
    pub audio_format: String,
    pub file_naming: FileNaming,
}

/// How a finished video is named. A fixed list rather than a free template,
/// which could write outside the chosen folder.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FileNaming {
    #[default]
    Title,
    ChannelTitle,
    DateTitle,
    TitleId,
}

impl FileNaming {
    fn template(self) -> &'static str {
        match self {
            FileNaming::Title => "%(title).150B",
            FileNaming::ChannelTitle => "%(uploader,channel|Unknown).60B - %(title).120B",
            FileNaming::DateTitle => "%(upload_date>%Y-%m-%d|undated)s %(title).150B",
            FileNaming::TitleId => "%(title).150B [%(id)s]",
        }
    }
}

impl Default for MediaOptions {
    fn default() -> Self {
        MediaOptions {
            playlist: false,
            playlist_items: None,
            subtitles: false,
            subtitle_langs: "en.*".to_string(),
            embed_metadata: true,
            embed_thumbnail: true,
            sponsorblock: false,
            no_watermark: true,
            cookies_browser: None,
            audio_format: "mp3".to_string(),
            file_naming: FileNaming::default(),
        }
    }
}

const BROWSERS: &[&str] = &["chrome", "chromium", "firefox", "safari", "edge", "brave", "opera", "vivaldi"];
const AUDIO_FORMATS: &[&str] = &["mp3", "m4a", "opus", "flac", "wav"];

fn only_chars(value: &str, allowed: impl Fn(char) -> bool, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.chars().all(allowed)
}

impl MediaOptions {
    /// The options with anything unsafe or unknown refused, so nothing typed
    /// into the interface can become an extra yt-dlp argument.
    pub fn validated(self) -> Result<MediaOptions, String> {
        let playlist_items = self.playlist_items.clone().filter(|i| !i.trim().is_empty());
        if let Some(items) = &playlist_items {
            if !only_chars(items, |c| c.is_ascii_digit() || ",:-".contains(c), 64) {
                return Err("Playlist items look like 1-5,8".into());
            }
        }
        if !only_chars(&self.subtitle_langs, |c| c.is_ascii_alphanumeric() || ".*,_-".contains(c), 64) {
            return Err("Subtitle languages look like en.*,fr".into());
        }
        if let Some(browser) = &self.cookies_browser {
            if !BROWSERS.contains(&browser.as_str()) {
                return Err(format!("Unknown browser for cookies: {browser}"));
            }
        }
        if !AUDIO_FORMATS.contains(&self.audio_format.as_str()) {
            return Err(format!("Unknown audio format: {}", self.audio_format));
        }
        Ok(MediaOptions { playlist_items, ..self })
    }
}

/// What yt-dlp calls a job's file inside the chosen folder: playlists get a
/// folder of their own with numbered items, single videos land straight in it.
pub fn output_template(options: &MediaOptions) -> String {
    let name = options.file_naming.template();
    if options.playlist {
        format!("%(playlist_title,playlist_id|Playlist)s/%(playlist_index|0)03d - {name}.%(ext)s")
    } else {
        format!("{name}.%(ext)s")
    }
}

/// Every video component of a selector, minus watermarked copies. Checked
/// against yt-dlp 2026.08.19 offline (`--load-info-json`): plain `best` picks
/// TikTok's `download` format, which carries the watermark; this picks
/// `play_h264`. The unfiltered tail keeps sites where every format is marked.
const VIDEO_NO_WATERMARK: &str =
    "bv*[format_note!*=?watermark]+ba/b[format_note!*=?watermark]/bv*+ba/b";
const VIDEO_ANY: &str = "bv*+ba/b";

/// aria2c tuning, taken from Motrix's default ("auto") engine profile.
///
/// Speed comes from splitting one file across 16 parallel ranged connections:
/// YouTube and most CDNs cap throughput per connection, not per client. Every
/// download gets all 16 whatever the queue concurrency; yt-dlp itself already
/// asks for 16 (`-x16 -s16`) and aria2 honours a flag's last occurrence, so a
/// smaller value here would only slow the download down. 16 is also the most
/// upstream aria2 accepts per server, so this works with any aria2c build.
///
/// The rest keeps those connections busy: a 32M write cache instead of 16
/// streams of small disk writes, and dead connections dropped and retried
/// after 30s instead of aria2's 60s default.
const ARIA2C_ARGS: &str = "--split=16 --max-connection-per-server=16 --min-split-size=1M \
     --disk-cache=32M --connect-timeout=30 --timeout=30 --max-tries=5 --retry-wait=10";

/// Fragments of an HLS/DASH stream fetched at once. yt-dlp never hands
/// fragments to aria2c, so this is the parallelism those sites get.
const CONCURRENT_FRAGMENTS: &str = "16";

const YOUTUBE_HOSTS: [&str; 3] = ["youtube.com", "youtu.be", "youtube-nocookie.com"];

/// YouTube is the one site where aria2c loses. It throttles a plain ranged
/// connection (measured: ~90KB/s each, 940KiB/s across 16), but not the
/// `&range=` chunked requests yt-dlp's own downloader makes (7.9MiB/s on the
/// same stream), so YouTube stays on yt-dlp's downloader.
pub(crate) fn is_youtube(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    YOUTUBE_HOSTS
        .iter()
        .any(|yt| host == *yt || host.ends_with(&format!(".{yt}")))
}

/// Builds the full yt-dlp argument vector for one job.
///
/// Trimming is performed by yt-dlp itself via `--download-sections`, never by a
/// post-hoc FFmpeg stream copy. `-c copy` cannot cut on a non-keyframe, so it
/// silently snaps the cut to the nearest keyframe — the cause of the off-target
/// output this replaces. `--force-keyframes-at-cuts` re-encodes only the
/// boundary GOPs, keeping the cut exact and the interior fast.
/// `js_runtime` is the `<name>:<path>` value for yt-dlp's `--js-runtimes`, or
/// `None` when the machine has no JavaScript runtime. Recent yt-dlp needs one
/// to extract YouTube formats — without it every selector here fails as
/// "Requested format is not available" — but a missing runtime must still
/// produce a working command line, so `None` adds no argument at all.
///
/// It is a parameter rather than a `DownloadSpec` field for the same reason
/// `ffmpeg_path` is: both are properties of the installation the runner
/// resolved, not of the job the user queued.
/// How yt-dlp is run on this platform, which decides how ffmpeg, the JS
/// runtime and aria2c are named to it.
#[derive(Debug, Clone)]
pub enum Toolchain {
    /// Bundled binaries, spawned directly.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Desktop {
        ffmpeg: String,
        /// `name:path` for `--js-runtimes`; `None` reproduces the
        /// pre-runtime command line exactly.
        js_runtime: Option<String>,
    },
    /// youtubedl-android, which passes its own `--ffmpeg-location` and QuickJS
    /// runtime and ships aria2c as `libaria2c.so`.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Android {
        /// Android has no PEM trust store for aria2c to find on its own.
        ca_bundle: String,
        /// App-private scratch space. ffmpeg's trimmed-section writes fail on
        /// shared storage, so every intermediate file lives here and yt-dlp
        /// moves only the finished file to the download folder.
        temp_dir: String,
    },
}

impl Toolchain {
    /// Where one job's unfinished files live, so a cancel can delete them all.
    /// On desktop that is a hidden folder beside the finished files, which
    /// makes the last step a rename instead of a copy between disks.
    pub fn scratch_dir(&self, job_id: &str, output_folder: &str) -> String {
        match self {
            Toolchain::Desktop { .. } => {
                format!("{}/.u-download-{job_id}", output_folder.trim_end_matches(['/', '\\']))
            }
            Toolchain::Android { temp_dir, .. } => format!("{}/{job_id}", temp_dir.trim_end_matches('/')),
        }
    }
}

pub fn build_download_args(spec: &DownloadSpec, toolchain: &Toolchain) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let trimming = spec.trim.is_some();

    if let Toolchain::Desktop { js_runtime: Some(runtime), .. } = toolchain {
        args.push("--js-runtimes".into());
        args.push(runtime.clone());
    }

    args.push("--progress".into());
    args.push("--newline".into());
    if spec.options.playlist {
        args.push("--yes-playlist".into());
        if let Some(items) = &spec.options.playlist_items {
            args.push("-I".into());
            args.push(items.clone());
        }
    } else {
        args.push("--no-playlist".into());
    }
    // The file's date is when it was saved, so a phone gallery shows it first.
    args.push("--no-mtime".into());
    if let Toolchain::Desktop { ffmpeg, .. } = toolchain {
        args.push("--no-update".into());
        args.push("--ffmpeg-location".into());
        args.push(ffmpeg.clone());
    }

    // An external downloader cannot serve ranged section requests, so trimmed
    // jobs fall back to yt-dlp's native ranged fetch.
    if !trimming {
        args.push("--concurrent-fragments".into());
        args.push(CONCURRENT_FRAGMENTS.into());
    }
    if !trimming && !is_youtube(&spec.url) {
        match toolchain {
            Toolchain::Desktop { .. } => {
                args.push("--external-downloader".into());
                args.push("aria2c".into());
                args.push("--external-downloader-args".into());
                args.push(ARIA2C_ARGS.into());
            }
            // yt-dlp keeps only the last `aria2c:` value, and youtubedl-android
            // sets one (summary interval + CA bundle) before ours, so ours
            // must carry both or aria2c loses its readout and its trust store.
            Toolchain::Android { ca_bundle, .. } => {
                args.push("--downloader".into());
                args.push("libaria2c.so".into());
                args.push("--downloader-args".into());
                args.push(format!(
                    "aria2c:{ARIA2C_ARGS} --summary-interval=1 --ca-certificate={ca_bundle}"
                ));
            }
        }
    }

    // `res` is the shorter side, so "720p" means the same on a vertical
    // TikTok as on a landscape YouTube video; filtering on `height` refused
    // every format of a 720x1280 clip. AV1 and Opus are YouTube's "best", and
    // many Android players open them with no picture or no sound.
    let cap = match &spec.format {
        FormatChoice::Quick { kind: MediaKind::Mp4, height: Some(h) } => Some(*h),
        _ => None,
    };
    let android = matches!(toolchain, Toolchain::Android { .. });
    if cap.is_some() || android {
        let mut sort = vec![cap.map_or("res".to_string(), |h| format!("res:{h}"))];
        if android {
            sort.push("vcodec:h264".into());
            sort.push("acodec:m4a".into());
        }
        args.push("-S".into());
        args.push(sort.join(","));
    }

    match &spec.format {
        FormatChoice::Quick { kind: MediaKind::Mp3, .. } => {
            args.push("-f".into());
            args.push("ba/b".into());
            args.push("-x".into());
            args.push("--audio-format".into());
            args.push(spec.options.audio_format.clone());
            args.push("--audio-quality".into());
            args.push("192K".into());
        }
        FormatChoice::Quick { kind: MediaKind::Mp4, .. } => {
            args.push("--merge-output-format".into());
            args.push("mp4".into());
            args.push("-f".into());
            args.push(if spec.options.no_watermark { VIDEO_NO_WATERMARK } else { VIDEO_ANY }.into());
        }
        FormatChoice::Exact { format_id } => {
            args.push("--merge-output-format".into());
            args.push("mp4".into());
            args.push("-f".into());
            // Pairing with bestaudio guards against a video-only id producing a
            // silent file; the bare id is kept as fallback for muxed formats.
            args.push(format!("{format_id}+bestaudio/{format_id}"));
        }
    }

    push_extras(&mut args, spec, toolchain);

    if let Some(range) = spec.trim {
        args.push("--download-sections".into());
        args.push(format!(
            "*{}-{}",
            format_section_timestamp(range.start),
            format_section_timestamp(range.end)
        ));
        args.push("--force-keyframes-at-cuts".into());
    }

    // An absolute `-o` makes yt-dlp ignore `-P temp:`, and `-P` does not expand
    // `%(...)s`, so the plain folder goes in `home:` and everything templated
    // stays in `-o`.
    args.push("-P".into());
    args.push(format!("home:{}", spec.output_folder));
    args.push("-P".into());
    args.push(format!("temp:{}", spec.temp_dir));
    args.push("-o".into());
    args.push(spec.output_template.clone());
    args.push(spec.url.clone());

    args
}

/// Subtitles, metadata, SponsorBlock and cookies.
fn push_extras(args: &mut Vec<String>, spec: &DownloadSpec, toolchain: &Toolchain) {
    let o = &spec.options;
    let audio_only = matches!(spec.format, FormatChoice::Quick { kind: MediaKind::Mp3, .. });
    if o.subtitles && !audio_only {
        args.extend(["--write-subs", "--write-auto-subs", "--embed-subs", "--sub-langs"].map(String::from));
        args.push(o.subtitle_langs.clone());
    }
    if o.embed_metadata {
        args.push("--embed-metadata".into());
    }
    // wav cannot hold a cover picture.
    if o.embed_thumbnail && !(audio_only && o.audio_format == "wav") {
        args.push("--embed-thumbnail".into());
        args.push("--convert-thumbnails".into());
        args.push("jpg".into());
    }
    // Cutting segments rewrites the file; a trimmed job is already a cut.
    if o.sponsorblock && spec.trim.is_none() {
        args.push("--sponsorblock-remove".into());
        args.push("sponsor,selfpromo,interaction".into());
    }
    if let (Some(browser), Toolchain::Desktop { .. }) = (&o.cookies_browser, toolchain) {
        args.push("--cookies-from-browser".into());
        args.push(browser.clone());
    }
}

use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgressLine {
    pub percentage: f64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_seconds: Option<u64>,
    /// Media position reached, in seconds, for downloaders that report a
    /// timeline rather than a byte count.
    ///
    /// Only ffmpeg fills this in. ffmpeg never prints a percentage — it does
    /// not know the length of what it is fetching — so the percentage has to
    /// be derived by the caller, which is the only party that knows the
    /// requested section's duration. When this is `Some`, `percentage` is 0.0
    /// and means nothing; the caller must use this field instead.
    pub out_time_seconds: Option<f64>,
}

fn unit_multiplier(unit: &str) -> f64 {
    match unit.to_ascii_uppercase().as_str() {
        "KIB" | "KB" | "K" => 1024.0,
        "MIB" | "MB" | "M" => 1024.0 * 1024.0,
        "GIB" | "GB" | "G" => 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    }
}

fn parse_size(value: &str, unit: &str) -> Option<u64> {
    value.parse::<f64>().ok().map(|v| (v * unit_multiplier(unit)) as u64)
}

/// Parses `HH:MM:SS` or `MM:SS` into seconds. Returns None for "Unknown".
fn parse_clock(value: &str) -> Option<u64> {
    let parts: Vec<&str> = value.split(':').collect();
    let nums: Option<Vec<u64>> = parts.iter().map(|p| p.parse::<u64>().ok()).collect();
    let nums = nums?;
    match nums.len() {
        2 => Some(nums[0] * 60 + nums[1]),
        3 => Some(nums[0] * 3600 + nums[1] * 60 + nums[2]),
        _ => None,
    }
}

/// Parses one `--newline` progress line from yt-dlp stdout.
///
/// The four patterns are constant string literals compiled once per process
/// via `OnceLock` rather than once per call — this function runs on the hot
/// path (once per stdout line of an active download). A bad pattern here
/// would be a programming error, so it panics loudly at first use instead of
/// silently disabling progress reporting for the rest of the job.
pub fn parse_progress_line(line: &str) -> Option<ProgressLine> {
    // While an external downloader is running, yt-dlp emits no `[download] N%`
    // lines of its own — aria2c's console readout is passed through instead.
    // Every untrimmed job takes that path, so without this branch the common
    // case would report no progress at all until it finished.
    let trimmed = line.trim();
    if trimmed.starts_with("[#") {
        return parse_aria2c_line(trimmed);
    }

    // Every *trimmed* job takes this path. `--download-sections` makes yt-dlp
    // fetch through ffmpeg instead of the external downloader, so neither
    // branch above nor the `[download]` branch below ever matches and the job
    // would sit at 0% for its whole duration.
    if trimmed.starts_with("frame=") || trimmed.starts_with("size=") {
        return parse_ffmpeg_line(trimmed);
    }

    if !line.starts_with("[download]") {
        return None;
    }

    static PCT_RE: OnceLock<Regex> = OnceLock::new();
    let pct_re = PCT_RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)%").unwrap());
    let percentage = pct_re
        .captures(line)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok())?;

    static SIZE_RE: OnceLock<Regex> = OnceLock::new();
    let size_re = SIZE_RE.get_or_init(|| Regex::new(r"of\s+~?\s*(\d+(?:\.\d+)?)([KMG]i?B)").unwrap());
    let total_bytes = size_re
        .captures(line)
        .and_then(|c| parse_size(c.get(1)?.as_str(), c.get(2)?.as_str()));

    static SPEED_RE: OnceLock<Regex> = OnceLock::new();
    let speed_re = SPEED_RE.get_or_init(|| Regex::new(r"at\s+(\d+(?:\.\d+)?)([KMG]i?B)/s").unwrap());
    let speed_bytes_per_sec = speed_re
        .captures(line)
        .and_then(|c| parse_size(c.get(1)?.as_str(), c.get(2)?.as_str()));

    static ETA_RE: OnceLock<Regex> = OnceLock::new();
    let eta_re = ETA_RE.get_or_init(|| Regex::new(r"ETA\s+(\d{1,2}(?::\d{2})+)").unwrap());
    let eta_seconds = eta_re
        .captures(line)
        .and_then(|c| c.get(1))
        .and_then(|m| parse_clock(m.as_str()));

    Some(ProgressLine {
        percentage,
        total_bytes,
        speed_bytes_per_sec,
        eta_seconds,
        out_time_seconds: None,
    })
}

/// Parses one aria2c console-readout line, of the shape
///
/// ```text
/// [#f1a2b3 1.2MiB/10MiB(12%) CN:16 DL:2.1MiB ETA:4s]
/// ```
///
/// onto the same `ProgressLine` the `[download]` parser produces, so the runner
/// does not care which downloader is driving. `CN:` (connection count) has no
/// field to land in and is ignored. Lines without a percentage — aria2c prints
/// `[#f1a2b3 0B/0B CN:1 DL:0B]` before the size is known — yield `None` rather
/// than a bogus 0%.
fn parse_aria2c_line(line: &str) -> Option<ProgressLine> {
    static ARIA_PCT_RE: OnceLock<Regex> = OnceLock::new();
    let pct_re = ARIA_PCT_RE.get_or_init(|| Regex::new(r"\((\d+(?:\.\d+)?)%\)").unwrap());
    let percentage = pct_re
        .captures(line)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok())?;

    // "1.2MiB/10MiB(12%)" — the figure after the slash is the total.
    static ARIA_SIZE_RE: OnceLock<Regex> = OnceLock::new();
    let size_re = ARIA_SIZE_RE
        .get_or_init(|| Regex::new(r"/(\d+(?:\.\d+)?)([KMG]?i?B)\(").unwrap());
    let total_bytes = size_re
        .captures(line)
        .and_then(|c| parse_size(c.get(1)?.as_str(), c.get(2)?.as_str()));

    // aria2c reports DL: in bytes per second without saying so.
    static ARIA_SPEED_RE: OnceLock<Regex> = OnceLock::new();
    let speed_re = ARIA_SPEED_RE
        .get_or_init(|| Regex::new(r"DL:(\d+(?:\.\d+)?)([KMG]?i?B)").unwrap());
    let speed_bytes_per_sec = speed_re
        .captures(line)
        .and_then(|c| parse_size(c.get(1)?.as_str(), c.get(2)?.as_str()));

    static ARIA_ETA_RE: OnceLock<Regex> = OnceLock::new();
    let eta_re = ARIA_ETA_RE.get_or_init(|| Regex::new(r"ETA:([0-9hms]+)").unwrap());
    let eta_seconds = eta_re
        .captures(line)
        .and_then(|c| c.get(1))
        .and_then(|m| parse_aria2c_eta(m.as_str()));

    Some(ProgressLine {
        percentage,
        total_bytes,
        speed_bytes_per_sec,
        eta_seconds,
        out_time_seconds: None,
    })
}

/// Parses aria2c's compact duration (`4s`, `1m4s`, `1h2m3s`) into seconds.
fn parse_aria2c_eta(token: &str) -> Option<u64> {
    let mut total: u64 = 0;
    let mut digits = String::new();
    let mut saw_unit = false;

    for ch in token.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        let value = digits.parse::<u64>().ok()?;
        digits.clear();
        total += match ch {
            'h' => value.checked_mul(3600)?,
            'm' => value.checked_mul(60)?,
            's' => value,
            _ => return None,
        };
        saw_unit = true;
    }

    // A trailing bare number ("4") is not a duration aria2c would print.
    if !digits.is_empty() || !saw_unit {
        return None;
    }
    Some(total)
}

/// Parses one ffmpeg status readout, of the shape
///
/// ```text
/// frame=  150 fps= 36 q=32.0 Lsize=     358KiB time=00:00:05.00 bitrate= 586.2kbits/s speed=1.21x
/// size=     358KiB time=00:00:05.00 bitrate= 586.2kbits/s speed=1.21x
/// ```
///
/// This is the *only* progress a trimmed job produces: `--download-sections`
/// makes yt-dlp fetch through ffmpeg rather than the external downloader, and
/// yt-dlp prints no percentage of its own while ffmpeg runs.
///
/// `time=` is the one field worth having. ffmpeg reports a position on the
/// media timeline, not a fraction — it has no idea how long the section is —
/// so this returns the position and leaves `percentage` at 0.0 for the runner
/// to fill in from the job's own trim range. `size=` is bytes written so far,
/// not a total, and `speed=` is a realtime ratio rather than bytes per second;
/// neither maps onto the byte fields, so both are deliberately dropped instead
/// of being reported as something they are not.
///
/// ffmpeg really does print `time=N/A` — it appears in live output before the
/// first frame lands. That yields `None`, matching the aria2c startup line:
/// a 0% update would overwrite a real one.
fn parse_ffmpeg_line(line: &str) -> Option<ProgressLine> {
    static FFMPEG_TIME_RE: OnceLock<Regex> = OnceLock::new();
    let time_re = FFMPEG_TIME_RE
        .get_or_init(|| Regex::new(r"time=\s*(-?)(\d+):(\d{2}):(\d{2}(?:\.\d+)?)").unwrap());

    let caps = time_re.captures(line)?;
    let hours: f64 = caps.get(2)?.as_str().parse().ok()?;
    let minutes: f64 = caps.get(3)?.as_str().parse().ok()?;
    let seconds: f64 = caps.get(4)?.as_str().parse().ok()?;

    let mut total = hours * 3600.0 + minutes * 60.0 + seconds;
    // ffmpeg can emit a small negative position while it primes its buffers.
    // Clamped rather than rejected: the readout is genuine progress output.
    if caps.get(1).map(|m| m.as_str() == "-").unwrap_or(false) {
        total = 0.0;
    }

    Some(ProgressLine {
        percentage: 0.0,
        total_bytes: None,
        speed_bytes_per_sec: None,
        eta_seconds: None,
        out_time_seconds: Some(total),
    })
}

/// Fallback trim for extractors that do not support `--download-sections`.
///
/// `-ss` is placed *before* `-i` so ffmpeg seeks by index instead of decoding
/// from the start, and the streams are genuinely re-encoded. Stream copy is
/// deliberately absent: it can only cut on keyframes.
// Not called yet: the runner trims exclusively through yt-dlp, and detecting
// "this extractor ignored --download-sections" is the follow-up that will
// reach for this. Kept (with its tests) rather than deleted so that follow-up
// does not have to re-derive the argument order that makes the cut exact.
#[allow(dead_code)]
pub fn build_ffmpeg_trim_args(
    input: &str,
    output: &str,
    range: TrimRange,
    audio_only: bool,
) -> Vec<String> {
    let duration = (range.end - range.start).max(0.0);

    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-ss".into(),
        format_section_timestamp(range.start),
        "-i".into(),
        input.into(),
        "-t".into(),
        format_section_timestamp(duration),
    ];

    if audio_only {
        args.push("-c:a".into());
        args.push("libmp3lame".into());
    } else {
        args.push("-c:v".into());
        args.push("libx264".into());
        args.push("-preset".into());
        args.push("veryfast".into());
        args.push("-c:a".into());
        args.push("aac".into());
    }

    args.push(output.into());
    args
}

/// Formats a timestamp for yt-dlp's `--download-sections` argument.
///
/// yt-dlp accepts `HH:MM:SS.mmm`. Milliseconds are rounded, then carried into
/// seconds so that 9.9999 becomes `00:00:10.000` rather than an invalid
/// `00:00:09.1000`.
pub fn format_section_timestamp(seconds: f64) -> String {
    let clamped = if seconds.is_finite() && seconds > 0.0 { seconds } else { 0.0 };

    let total_millis = (clamped * 1000.0).round() as u64;
    let millis = total_millis % 1000;
    let total_secs = total_millis / 1000;

    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let secs = total_secs % 60;

    format!("{:02}:{:02}:{:02}.{:03}", hours, minutes, secs, millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_zero() {
        assert_eq!(format_section_timestamp(0.0), "00:00:00.000");
    }

    #[test]
    fn formats_whole_seconds() {
        assert_eq!(format_section_timestamp(65.0), "00:01:05.000");
    }

    #[test]
    fn formats_fractional_seconds() {
        assert_eq!(format_section_timestamp(5.25), "00:00:05.250");
    }

    #[test]
    fn formats_past_one_hour() {
        assert_eq!(format_section_timestamp(3661.5), "01:01:01.500");
    }

    #[test]
    fn clamps_negative_to_zero() {
        assert_eq!(format_section_timestamp(-3.0), "00:00:00.000");
    }

    #[test]
    fn rounds_milliseconds_without_overflowing_seconds() {
        // 9.9999 must not produce "00:00:09.1000"
        assert_eq!(format_section_timestamp(9.9999), "00:00:10.000");
    }

    fn spec_with_trim(trim: Option<TrimRange>) -> DownloadSpec {
        DownloadSpec {
            url: "https://example.com/v".to_string(),
            format: FormatChoice::Quick { kind: MediaKind::Mp4, height: Some(720) },
            trim,
            output_folder: "/out".to_string(),
            output_template: "%(title)s.%(ext)s".to_string(),
            temp_dir: "/out/.u-download-job".to_string(),
            options: MediaOptions::default(),
        }
    }

    fn joined(args: &[String]) -> String {
        args.join(" ")
    }

    fn desktop(js_runtime: Option<&str>) -> Toolchain {
        Toolchain::Desktop {
            ffmpeg: "/bin/ffmpeg".to_string(),
            js_runtime: js_runtime.map(str::to_string),
        }
    }

    fn android() -> Toolchain {
        Toolchain::Android {
            ca_bundle: "/data/engine/cert.pem".to_string(),
            temp_dir: "/data/app/cache/downloads".to_string(),
        }
    }

    fn spec_for_url(url: &str) -> DownloadSpec {
        DownloadSpec { url: url.to_string(), ..spec_with_trim(None) }
    }

    // youtubedl-android adds its own --ffmpeg-location and QuickJS runtime;
    // a second copy from us would override them with paths that do not exist.
    #[test]
    fn android_names_neither_ffmpeg_nor_a_js_runtime() {
        for trim in [None, Some(TrimRange { start: 1.0, end: 2.0 })] {
            let args = build_download_args(&spec_with_trim(trim), &android());
            assert!(!args.iter().any(|a| a == "--ffmpeg-location" || a == "--js-runtimes"), "{args:?}");
        }
    }

    // The library's own aria2c args carry the CA bundle; yt-dlp keeps only the
    // last `aria2c:` value, so ours must repeat it alongside the 16-connection
    // profile or every HTTPS download fails certificate verification.
    #[test]
    fn android_hands_other_sites_to_libaria2c_with_the_motrix_profile_and_ca_bundle() {
        let args = build_download_args(&spec_for_url("https://vimeo.com/1"), &android());
        let i = index_of(&args, "--downloader");
        assert_eq!(args[i + 1], "libaria2c.so");
        let j = index_of(&args, "--downloader-args");
        let value = &args[j + 1];
        assert!(value.starts_with("aria2c:--split=16 --max-connection-per-server=16"), "{value}");
        assert!(value.contains("--ca-certificate=/data/engine/cert.pem"), "{value}");
        assert!(value.contains("--summary-interval=1"), "{value}");
    }

    #[test]
    fn android_keeps_youtube_on_ytdlps_own_parallel_downloader() {
        let args = build_download_args(&spec_for_url("https://youtu.be/abc"), &android());
        assert!(!args.iter().any(|a| a == "--downloader"), "{args:?}");
        let i = index_of(&args, "--concurrent-fragments");
        assert_eq!(args[i + 1], "16");
    }

    // ffmpeg's section writes fail on shared storage; work happens in the
    // app's private cache and only the finished file is moved to Download/.
    // `-P home:` instead of an absolute `-o`, which would make yt-dlp ignore
    // the temp path entirely.
    #[test]
    fn android_stages_work_in_the_private_temp_dir_and_saves_to_the_folder() {
        let args = build_download_args(&spec_with_trim(None), &android());
        let joined = joined(&args);
        assert!(joined.contains("-P home:/out"), "{joined}");
        assert!(joined.contains("-P temp:/out/.u-download-job"), "{joined}");
        let o = index_of(&args, "-o");
        assert_eq!(args[o + 1], "%(title)s.%(ext)s");
    }

    // A cancelled job leaves a .part behind; a directory per job is what lets
    // it be deleted without touching another job's work in progress.
    #[test]
    fn each_job_gets_its_own_temp_dir() {
        assert_eq!(android().scratch_dir("job-1", "/out"), "/data/app/cache/downloads/job-1");
        assert_eq!(desktop(None).scratch_dir("job-1", "/out/"), "/out/.u-download-job-1");
    }

    // yt-dlp does not expand `%(...)s` inside `-P`, so a playlist's folder
    // name there became a real folder called "%(playlist_title...)s".
    #[test]
    fn nothing_templated_ever_goes_into_the_home_path() {
        let mut spec = spec_with_trim(None);
        spec.options.playlist = true;
        spec.output_template = output_template(&spec.options);
        for toolchain in [android(), desktop(None)] {
            let args = build_download_args(&spec, &toolchain);
            assert_eq!(args[index_of(&args, "-P") + 1], "home:/out");
            assert!(args[index_of(&args, "-o") + 1].starts_with("%(playlist_title"));
        }
    }

    #[test]
    fn file_names_follow_the_chosen_style() {
        let named = |file_naming| output_template(&MediaOptions { file_naming, ..Default::default() });
        assert_eq!(named(FileNaming::Title), "%(title).150B.%(ext)s");
        assert_eq!(named(FileNaming::TitleId), "%(title).150B [%(id)s].%(ext)s");
        assert!(named(FileNaming::ChannelTitle).starts_with("%(uploader,channel|Unknown)"));
    }

    // "Best" on YouTube is AV1 + Opus, which many Android players open with
    // no picture or no sound. Same resolution, but the codecs every phone
    // decodes in hardware win the tie.
    #[test]
    fn android_prefers_h264_and_aac_without_lowering_resolution() {
        let args = build_download_args(&spec_with_trim(None), &android());
        let i = index_of(&args, "-S");
        assert_eq!(args[i + 1], "res:720,vcodec:h264,acodec:m4a");
        let best = DownloadSpec {
            format: FormatChoice::Quick { kind: MediaKind::Mp4, height: None },
            ..spec_with_trim(None)
        };
        let args = build_download_args(&best, &android());
        assert_eq!(args[index_of(&args, "-S") + 1], "res,vcodec:h264,acodec:m4a");
    }

    #[test]
    fn desktop_best_quality_keeps_ytdlps_default_format_order() {
        let best = DownloadSpec {
            format: FormatChoice::Quick { kind: MediaKind::Mp4, height: None },
            ..spec_with_trim(None)
        };
        let args = build_download_args(&best, &desktop(None));
        assert!(!args.iter().any(|a| a == "-S"), "{args:?}");
    }

    #[test]
    fn android_trimmed_jobs_skip_aria2c() {
        let spec = DownloadSpec {
            trim: Some(TrimRange { start: 1.0, end: 2.0 }),
            ..spec_for_url("https://vimeo.com/1")
        };
        let args = build_download_args(&spec, &android());
        assert!(!args.iter().any(|a| a == "--downloader"), "{args:?}");
    }

    #[test]
    fn trimmed_job_requests_only_the_selected_section() {
        let spec = spec_with_trim(Some(TrimRange { start: 10.0, end: 20.0 }));
        let args = build_download_args(&spec, &desktop(None));
        assert!(joined(&args).contains("--download-sections *00:00:10.000-00:00:20.000"));
    }

    #[test]
    fn trimmed_job_forces_keyframes_at_cuts() {
        let spec = spec_with_trim(Some(TrimRange { start: 10.0, end: 20.0 }));
        let args = build_download_args(&spec, &desktop(None));
        assert!(args.contains(&"--force-keyframes-at-cuts".to_string()));
    }

    // Regression guard for spec section 2.1: `-c copy` forces keyframe snapping,
    // which is what made trimmed output land seconds away from the selection.
    #[test]
    fn no_trim_path_ever_uses_stream_copy() {
        for trim in [None, Some(TrimRange { start: 1.0, end: 2.0 })] {
            let spec = spec_with_trim(trim);
            let args = build_download_args(&spec, &desktop(None));
            let text = joined(&args);
            assert!(!text.contains("-c copy"), "stream copy must never appear: {}", text);
            assert!(
                !args.iter().any(|a| a == "copy"),
                "stream copy must never appear on a trim path: {:?}", args
            );
        }
    }

    // Spec section 5.2: sections are incompatible with an external downloader.
    #[test]
    fn trimmed_job_omits_aria2c() {
        let spec = spec_with_trim(Some(TrimRange { start: 10.0, end: 20.0 }));
        let args = build_download_args(&spec, &desktop(None));
        assert!(!args.contains(&"--external-downloader".to_string()));
        assert!(!joined(&args).contains("aria2c"));
    }

    #[test]
    fn untrimmed_job_keeps_aria2c_acceleration() {
        let spec = spec_with_trim(None);
        let args = build_download_args(&spec, &desktop(None));
        assert!(args.contains(&"--external-downloader".to_string()));
        assert!(args.contains(&"aria2c".to_string()));
        assert!(!args.contains(&"--download-sections".to_string()));
    }

    #[test]
    fn mp3_trim_uses_sections_and_audio_extraction() {
        let spec = DownloadSpec {
            format: FormatChoice::Quick { kind: MediaKind::Mp3, height: None },
            ..spec_with_trim(Some(TrimRange { start: 3.0, end: 9.0 }))
        };
        let args = build_download_args(&spec, &desktop(None));
        assert!(args.contains(&"-x".to_string()));
        assert!(joined(&args).contains("--audio-format mp3"));
        assert!(joined(&args).contains("--download-sections *00:00:03.000-00:00:09.000"));
    }

    #[test]
    fn exact_video_only_format_is_paired_with_best_audio() {
        let spec = DownloadSpec {
            format: FormatChoice::Exact { format_id: "137".to_string() },
            ..spec_with_trim(None)
        };
        let args = build_download_args(&spec, &desktop(None));
        assert!(joined(&args).contains("-f 137+bestaudio/137"));
    }

    #[test]
    fn quick_height_caps_the_short_side_so_vertical_videos_work() {
        let spec = spec_with_trim(None);
        let args = build_download_args(&spec, &desktop(None));
        assert_eq!(args[index_of(&args, "-S") + 1], "res:720");
        assert!(!joined(&args).contains("height<="), "{args:?}");
    }

    #[test]
    fn skips_watermarked_formats_by_default_and_on_request_keeps_them() {
        let args = build_download_args(&spec_with_trim(None), &desktop(None));
        assert_eq!(args[index_of(&args, "-f") + 1], VIDEO_NO_WATERMARK);
        let mut spec = spec_with_trim(None);
        spec.options.no_watermark = false;
        let args = build_download_args(&spec, &desktop(None));
        assert_eq!(args[index_of(&args, "-f") + 1], VIDEO_ANY);
    }

    #[test]
    fn playlist_jobs_download_the_chosen_items_into_their_own_folder() {
        let mut spec = spec_with_trim(None);
        spec.options.playlist = true;
        spec.options.playlist_items = Some("1-3,7".into());
        let args = build_download_args(&spec, &desktop(None));
        assert!(args.contains(&"--yes-playlist".to_string()));
        assert_eq!(args[index_of(&args, "-I") + 1], "1-3,7");
        assert!(!args.contains(&"--no-playlist".to_string()));
        assert!(output_template(&spec.options).starts_with("%(playlist_title"));
    }

    #[test]
    fn extras_follow_the_options() {
        let mut spec = spec_with_trim(None);
        spec.options.subtitles = true;
        spec.options.sponsorblock = true;
        spec.options.cookies_browser = Some("firefox".into());
        let desktop_args = joined(&build_download_args(&spec, &desktop(None)));
        assert!(desktop_args.contains("--embed-subs --sub-langs en.*"), "{desktop_args}");
        assert!(desktop_args.contains("--sponsorblock-remove sponsor,selfpromo,interaction"));
        assert!(desktop_args.contains("--cookies-from-browser firefox"));
        assert!(desktop_args.contains("--embed-metadata"));
        // Android has no browser to read cookies from.
        assert!(!joined(&build_download_args(&spec, &android())).contains("--cookies-from-browser"));
        // A trimmed job is already cut; SponsorBlock would cut it again.
        spec.trim = Some(TrimRange { start: 1.0, end: 5.0 });
        assert!(!joined(&build_download_args(&spec, &desktop(None))).contains("sponsorblock"));
    }

    #[test]
    fn audio_jobs_use_the_chosen_container_and_skip_subtitles() {
        let mut spec = DownloadSpec {
            format: FormatChoice::Quick { kind: MediaKind::Mp3, height: None },
            ..spec_with_trim(None)
        };
        spec.options.subtitles = true;
        spec.options.audio_format = "flac".into();
        let args = build_download_args(&spec, &desktop(None));
        assert_eq!(args[index_of(&args, "--audio-format") + 1], "flac");
        assert!(!args.contains(&"--embed-subs".to_string()));
    }

    #[test]
    fn options_from_the_interface_are_validated() {
        let ok = MediaOptions { playlist_items: Some("1-5,8".into()), ..Default::default() };
        assert!(ok.validated().is_ok());
        let empty = MediaOptions { playlist_items: Some(String::new()), ..Default::default() };
        assert_eq!(empty.validated().unwrap().playlist_items, None);
        for bad in [
            MediaOptions { playlist_items: Some("1 --exec rm".into()), ..Default::default() },
            MediaOptions { subtitle_langs: "en --exec x".into(), ..Default::default() },
            MediaOptions { cookies_browser: Some("netscape".into()), ..Default::default() },
            MediaOptions { audio_format: "exe".into(), ..Default::default() },
        ] {
            assert!(bad.validated().is_err());
        }
    }

    fn aria2c_args(args: &[String]) -> &str {
        let at = index_of(args, "--external-downloader-args");
        &args[at + 1]
    }

    #[test]
    fn untrimmed_job_opens_sixteen_connections() {
        let args = build_download_args(&spec_with_trim(None), &desktop(None));
        let aria2 = aria2c_args(&args);
        assert!(aria2.contains("--split=16"), "{aria2}");
        assert!(aria2.contains("--max-connection-per-server=16"), "{aria2}");
        assert!(aria2.contains("--min-split-size=1M"), "{aria2}");
    }

    // yt-dlp already passes -x16 -s16 to aria2c, and aria2 honours the last
    // occurrence of a flag: anything below 16 here slows every download.
    #[test]
    fn aria2c_arguments_never_drop_below_ytdlp_defaults() {
        let args = build_download_args(&spec_with_trim(None), &desktop(None));
        let aria2 = aria2c_args(&args);
        for token in aria2.split_whitespace() {
            for flag in ["--split=", "--max-connection-per-server="] {
                if let Some(n) = token.strip_prefix(flag) {
                    assert!(n.parse::<u32>().unwrap() >= 16, "{token} in {aria2}");
                }
            }
        }
    }

    fn spec_for(url: &str) -> DownloadSpec {
        DownloadSpec { url: url.to_string(), ..spec_with_trim(None) }
    }

    // Measured: YouTube throttled one stream to ~90KB/s per connection and
    // aria2c's 16 ranged connections reached 940KiB/s, while yt-dlp's own
    // downloader (which requests `&range=` chunks) pulled 7.9MiB/s.
    #[test]
    fn youtube_uses_ytdlp_native_downloader_not_aria2c() {
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
            "https://YOUTUBE.com/shorts/abc",
        ] {
            let args = build_download_args(&spec_for(url), &desktop(None));
            assert!(!args.contains(&"--external-downloader".to_string()), "{url}");
        }
    }

    #[test]
    fn lookalike_hosts_are_not_treated_as_youtube() {
        for url in [
            "https://notyoutube.com/watch?v=x",
            "https://youtube.com.evil.example/watch?v=x",
            "https://vimeo.com/76979871",
            "not a url",
        ] {
            let args = build_download_args(&spec_for(url), &desktop(None));
            assert!(args.contains(&"--external-downloader".to_string()), "{url}");
        }
    }

    // HLS/DASH fragments are never handed to aria2c; -N is what parallelises
    // them, on every site.
    #[test]
    fn untrimmed_jobs_fetch_sixteen_fragments_at_once() {
        for url in ["https://www.youtube.com/watch?v=x", "https://vimeo.com/76979871"] {
            let args = build_download_args(&spec_for(url), &desktop(None));
            assert_eq!(args[index_of(&args, "--concurrent-fragments") + 1], "16", "{url}");
        }
    }

    #[test]
    fn aria2c_gets_motrix_io_and_recovery_tuning() {
        let args = build_download_args(&spec_with_trim(None), &desktop(None));
        let aria2 = aria2c_args(&args);
        for flag in [
            "--disk-cache=32M",
            "--connect-timeout=30",
            "--timeout=30",
            "--max-tries=5",
            "--retry-wait=10",
        ] {
            assert!(aria2.contains(flag), "missing {flag} in {aria2}");
        }
    }

    // Proves the element-based stream-copy guard actually catches what the
    // substring check misses: `-c:v copy` re-encodes audio while silently
    // stream-copying video, which still keyframe-snaps the cut. The old
    // `!text.contains("-c copy")` check does not see this because of the
    // colon; the element-based predicate must.
    #[test]
    fn stream_copy_guard_detects_scoped_copy_flag() {
        let hypothetical_bad_args: Vec<String> = vec!["-c:v".into(), "copy".into()];
        assert!(
            !hypothetical_bad_args.join(" ").contains("-c copy"),
            "sanity check: the colon must defeat the substring check"
        );
        assert!(
            hypothetical_bad_args.iter().any(|a| a == "copy"),
            "the element-based guard must flag a scoped copy flag that the substring check misses"
        );
    }

    fn index_of(args: &[String], needle: &str) -> usize {
        args.iter().position(|a| a == needle).expect("argument missing")
    }

    // Spec section 5.3: `-ss` after `-i` makes ffmpeg decode from zero and, with
    // stream copy, snap to a keyframe. Placement is load-bearing, not cosmetic.
    #[test]
    fn seek_flag_precedes_input_flag() {
        let args = build_ffmpeg_trim_args("in.mp4", "out.mp4", TrimRange { start: 10.0, end: 20.0 }, false);
        assert!(index_of(&args, "-ss") < index_of(&args, "-i"));
    }

    #[test]
    fn fallback_reencodes_rather_than_copying() {
        let args = build_ffmpeg_trim_args("in.mp4", "out.mp4", TrimRange { start: 10.0, end: 20.0 }, false);
        let text = args.join(" ");
        assert!(!text.contains("-c copy"));
        assert!(
            !args.iter().any(|a| a == "copy"),
            "stream copy must never appear on a trim path: {:?}", args
        );
        assert!(text.contains("-c:v libx264"));
        assert!(text.contains("-c:a aac"));
    }

    #[test]
    fn duration_is_the_span_not_the_end_timestamp() {
        let args = build_ffmpeg_trim_args("in.mp4", "out.mp4", TrimRange { start: 10.0, end: 25.5 }, false);
        let t = index_of(&args, "-t");
        assert_eq!(args[t + 1], "00:00:15.500");
    }

    #[test]
    fn audio_only_fallback_omits_video_encoder() {
        let args = build_ffmpeg_trim_args("in.mp3", "out.mp3", TrimRange { start: 1.0, end: 4.0 }, true);
        let text = args.join(" ");
        assert!(!text.contains("libx264"));
        assert!(text.contains("-c:a"));
    }

    #[test]
    fn inverted_range_yields_zero_duration_rather_than_negative() {
        let args = build_ffmpeg_trim_args("in.mp4", "out.mp4", TrimRange { start: 20.0, end: 10.0 }, false);
        let t = index_of(&args, "-t");
        assert_eq!(args[t + 1], "00:00:00.000");
    }

    #[test]
    fn parses_a_standard_ytdlp_progress_line() {
        let line = "[download]  42.5% of  120.50MiB at   3.20MiB/s ETA 00:22";
        let p = parse_progress_line(line).expect("should parse");
        assert!((p.percentage - 42.5).abs() < 0.01);
        assert_eq!(p.eta_seconds, Some(22));
        assert!(p.speed_bytes_per_sec.unwrap() > 3_000_000);
    }

    #[test]
    fn parses_eta_with_hours() {
        let line = "[download]   1.0% of  4.00GiB at 500.00KiB/s ETA 01:02:03";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.eta_seconds, Some(3723));
    }

    #[test]
    fn parses_line_with_unknown_speed() {
        let line = "[download]   0.0% of ~ 10.00MiB at    Unknown B/s ETA Unknown";
        let p = parse_progress_line(line).expect("should parse");
        assert!((p.percentage - 0.0).abs() < 0.01);
        assert_eq!(p.speed_bytes_per_sec, None);
        assert_eq!(p.eta_seconds, None);
    }

    // Spec: an untrimmed job runs through aria2c, and yt-dlp then prints no
    // `[download] N%` lines of its own.
    #[test]
    fn parses_an_aria2c_readout_line() {
        let line = "[#f1a2b3 1.2MiB/10MiB(12%) CN:16 DL:2.1MiB ETA:4s]";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.percentage, 12.0);
        assert_eq!(p.total_bytes, Some(10 * 1024 * 1024));
        assert_eq!(p.speed_bytes_per_sec, Some((2.1 * 1024.0 * 1024.0) as u64));
        assert_eq!(p.eta_seconds, Some(4));
    }

    #[test]
    fn aria2c_line_without_eta_still_reports_progress() {
        let line = "[#f1a2b3 1.2MiB/10MiB(12%) CN:16 DL:2.1MiB]";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.percentage, 12.0);
        assert_eq!(p.total_bytes, Some(10 * 1024 * 1024));
        assert_eq!(p.speed_bytes_per_sec, Some((2.1 * 1024.0 * 1024.0) as u64));
        assert_eq!(p.eta_seconds, None);
    }

    #[test]
    fn parses_aria2c_eta_with_minutes_and_hours() {
        let minutes = parse_progress_line("[#a 1MiB/10MiB(10%) CN:8 DL:500KiB ETA:1m4s]")
            .expect("should parse");
        assert_eq!(minutes.eta_seconds, Some(64));

        let hours = parse_progress_line("[#a 1MiB/10MiB(10%) CN:8 DL:500KiB ETA:1h2m3s]")
            .expect("should parse");
        assert_eq!(hours.eta_seconds, Some(3723));
    }

    #[test]
    fn aria2c_speed_units_are_scaled() {
        let p = parse_progress_line("[#a 1MiB/10MiB(10%) CN:8 DL:512KiB ETA:9s]")
            .expect("should parse");
        assert_eq!(p.speed_bytes_per_sec, Some(512 * 1024));
    }

    // aria2c prints this before it knows the size; 0% would be a lie, and the
    // runner would emit a progress event that undoes a real one.
    #[test]
    fn ignores_aria2c_startup_line_with_no_percentage() {
        assert!(parse_progress_line("[#f1a2b3 0B/0B CN:1 DL:0B]").is_none());
    }

    #[test]
    fn ignores_non_progress_output() {
        assert!(parse_progress_line("[info] Downloading format 137").is_none());
        assert!(parse_progress_line("").is_none());
        assert!(parse_progress_line("[Merger] Merging formats into \"out.mp4\"").is_none());
    }

    #[test]
    fn parses_completed_line() {
        let line = "[download] 100% of  120.50MiB in 00:38";
        let p = parse_progress_line(line).expect("should parse");
        assert!((p.percentage - 100.0).abs() < 0.01);
    }

    // A trimmed job's only progress output. Without this branch every trimmed
    // download — the whole point of the feature — sat at 0% until it finished.
    #[test]
    fn parses_an_ffmpeg_status_line() {
        let line = "frame=  150 fps= 36 q=32.0 Lsize=     358KiB time=00:00:05.00 bitrate= 586.2kbits/s speed=1.21x";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.out_time_seconds, Some(5.0));
        // The section length is unknown here, so the parser must not invent a
        // percentage; the runner derives it from the job's trim range.
        assert_eq!(p.percentage, 0.0);
    }

    // Captured verbatim from the bundled ffmpeg 9.0.1, trailing padding and
    // all. It carries a second clock field, `elapsed=`, which must not be
    // mistaken for the media position.
    #[test]
    fn parses_a_verbatim_line_from_the_bundled_ffmpeg() {
        let line = "frame=   26 fps=0.0 q=-0.0 size=N/A time=00:00:01.04 bitrate=N/A speed=2.06x elapsed=0:00:00.50    ";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.out_time_seconds, Some(1.04));
    }

    #[test]
    fn parses_an_audio_only_ffmpeg_status_line() {
        let line = "size=     358KiB time=00:01:30.25 bitrate= 586.2kbits/s speed=1.21x";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.out_time_seconds, Some(90.25));
    }

    #[test]
    fn parses_an_ffmpeg_position_past_one_hour() {
        let line = "frame=  150 fps= 36 q=32.0 size=N/A time=01:02:03.50 bitrate=N/A speed= 448x";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.out_time_seconds, Some(3723.5));
    }

    // Seen in live output. A 0% update here would overwrite a real one, so
    // this yields nothing at all — the same rule the aria2c startup line follows.
    #[test]
    fn ignores_an_ffmpeg_line_with_an_unknown_time() {
        assert!(parse_progress_line("frame=    0 fps=0.0 q=0.0 size=N/A time=N/A bitrate=N/A speed=N/A").is_none());
        assert!(parse_progress_line("size=N/A time=N/A bitrate=N/A speed=N/A").is_none());
    }

    #[test]
    fn clamps_a_negative_ffmpeg_position_to_zero() {
        let line = "frame=    0 fps=0.0 q=0.0 size=N/A time=-00:00:00.02 bitrate=N/A speed=N/A";
        let p = parse_progress_line(line).expect("should parse");
        assert_eq!(p.out_time_seconds, Some(0.0));
    }

    // The ffmpeg branch keys off a line prefix; nothing that merely mentions a
    // time may be dragged into it.
    #[test]
    fn ffmpeg_branch_does_not_capture_other_output() {
        assert!(parse_progress_line("[info] Downloading 1 format(s): 137+140").is_none());
        assert!(parse_progress_line("ERROR: unable to download video data time=00:00:01.00").is_none());
    }

    // Without this flag, current yt-dlp resolves no YouTube format at all and
    // every download fails as "Requested format is not available".
    #[test]
    fn js_runtime_is_passed_through_with_its_name_and_path() {
        let spec = spec_with_trim(None);
        let args = build_download_args(&spec, &desktop(Some("node:/usr/local/bin/node")));
        let i = index_of(&args, "--js-runtimes");
        assert_eq!(args[i + 1], "node:/usr/local/bin/node");
    }

    #[test]
    fn bundled_deno_runtime_keeps_its_own_name() {
        let spec = spec_with_trim(Some(TrimRange { start: 1.0, end: 2.0 }));
        let args = build_download_args(&spec, &desktop(Some("deno:/app/binaries/deno")));
        let i = index_of(&args, "--js-runtimes");
        assert_eq!(args[i + 1], "deno:/app/binaries/deno");
    }

    // A machine with no runtime must still get a command line yt-dlp accepts:
    // degrade, never fail.
    #[test]
    fn absent_js_runtime_adds_no_argument() {
        for trim in [None, Some(TrimRange { start: 1.0, end: 2.0 })] {
            let spec = spec_with_trim(trim);
            let args = build_download_args(&spec, &desktop(None));
            assert!(
                !args.iter().any(|a| a == "--js-runtimes"),
                "no runtime must mean no flag: {:?}", args
            );
            assert!(!joined(&args).contains("--js-runtimes"));
        }
    }

    // Regression guard: the byte-oriented parsers must be untouched by the
    // timeline field the ffmpeg branch introduced.
    #[test]
    fn byte_based_progress_reports_no_timeline_position() {
        let ytdlp = parse_progress_line("[download]  42.5% of  120.50MiB at   3.20MiB/s ETA 00:22")
            .expect("should parse");
        assert_eq!(ytdlp.out_time_seconds, None);

        let aria = parse_progress_line("[#f1a2b3 1.2MiB/10MiB(12%) CN:16 DL:2.1MiB ETA:4s]")
            .expect("should parse");
        assert_eq!(aria.out_time_seconds, None);
    }
}
