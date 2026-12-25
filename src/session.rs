//! Keeps the download list across restarts.
//!
//! The list is written to `queue.json` in the app's data folder every couple
//! of seconds while it changes, and once more on quit, so a crash or a power
//! cut loses at most the last moments.

use crate::jobs::{Job, SharedJobs};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub const FILE_NAME: &str = "queue.json";
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(2);
/// Finished downloads kept in the list; older ones drop off.
const MAX_FINISHED: usize = 500;

/// Held from the snapshot to the rename, so quitting while an autosave runs
/// can neither mix the two files nor put the older list back.
static WRITING: Mutex<()> = Mutex::new(());

/// The saved list, or an empty one when there is none. A file that cannot be
/// used is moved aside rather than overwritten, so nothing is thrown away.
pub fn load(path: &Path) -> Vec<Job> {
    let problem = match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(jobs) => return jobs,
            Err(e) => e.to_string(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => e.to_string(),
    };
    let aside = path.with_extension("json.bad");
    eprintln!("session: {} is unreadable ({problem}); kept as {}", path.display(), aside.display());
    if let Err(e) = std::fs::rename(path, &aside) {
        eprintln!("session: could not move it aside: {e}");
    }
    Vec::new()
}

fn to_json(jobs: Vec<Job>) -> Result<String, String> {
    let finished = jobs.iter().filter(|j| j.status.is_terminal()).count();
    let mut to_drop = finished.saturating_sub(MAX_FINISHED);
    let kept: Vec<Job> = jobs
        .into_iter()
        .filter(|j| {
            let drop = to_drop > 0 && j.status.is_terminal();
            to_drop -= usize::from(drop);
            !drop
        })
        .collect();
    serde_json::to_string(&kept).map_err(|e| e.to_string())
}

/// Replaces the file in one step, so a crash mid-write keeps the old list.
fn write(path: &Path, json: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(json.as_bytes())?;
    // Without this, losing power can leave the renamed file empty.
    file.sync_all()?;
    drop(file);
    std::fs::rename(tmp, path)
}

pub fn save(path: &Path, jobs: &SharedJobs) {
    let _writing = WRITING.lock().unwrap_or_else(|p| p.into_inner());
    // Lock scope: one snapshot.
    let list = { jobs.lock().unwrap().list() };
    if let Err(e) = to_json(list).and_then(|json| write(path, &json).map_err(|e| e.to_string())) {
        eprintln!("session: could not save the download list: {e}");
    }
}

/// Saves whenever the list has changed, for the life of the app.
pub fn autosave(path: PathBuf, jobs: SharedJobs) {
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            std::thread::sleep(AUTOSAVE_INTERVAL);
            let _writing = WRITING.lock().unwrap_or_else(|p| p.into_inner());
            let list = { jobs.lock().unwrap().list() };
            let json = match to_json(list) {
                Ok(json) if json != last => json,
                Ok(_) => continue,
                Err(e) => {
                    eprintln!("session: could not encode the download list: {e}");
                    continue;
                }
            };
            match write(&path, &json) {
                Ok(()) => last = json,
                Err(e) => eprintln!("session: could not save the download list: {e}"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::{JobProgress, JobRegistry, JobStatus};
    use crate::ytdlp::{FormatChoice, MediaKind};
    use std::sync::{Arc, Mutex};

    fn job(url: &str) -> Job {
        Job::new(url.into(), FormatChoice::Quick { kind: MediaKind::Mp4, height: None }, None, "/out".into())
    }

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("udl-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join(FILE_NAME)
    }

    #[test]
    fn unfinished_downloads_come_back_paused_with_their_progress() {
        let path = temp_file("roundtrip");
        let mut reg = JobRegistry::new();
        let running = reg.insert(job("https://a.example/1"));
        reg.set_status(&running, JobStatus::Downloading);
        reg.update_progress(&running, JobProgress { percentage: 40.0, speed_bytes_per_sec: 9, ..Default::default() });
        let waiting = reg.insert(job("https://a.example/2"));
        let done = reg.insert(job("https://a.example/3"));
        reg.set_status(&done, JobStatus::Done);
        save(&path, &Arc::new(Mutex::new(reg)));

        let mut back = JobRegistry::new();
        back.restore(load(&path));

        let running = back.get(&running).unwrap();
        assert_eq!(running.status, JobStatus::Paused);
        assert_eq!(running.progress.percentage, 40.0);
        assert_eq!(running.progress.speed_bytes_per_sec, 0);
        assert_eq!(back.get(&waiting).unwrap().status, JobStatus::Paused);
        assert_eq!(back.get(&done).unwrap().status, JobStatus::Done);
        assert_eq!(back.list().len(), 3);
    }

    #[test]
    fn a_damaged_list_is_set_aside_not_lost() {
        let path = temp_file("damaged");
        write(&path, "{not json").unwrap();
        assert!(load(&path).is_empty());
        assert_eq!(std::fs::read_to_string(path.with_extension("json.bad")).unwrap(), "{not json");
    }

    #[test]
    fn a_list_that_is_not_even_text_is_set_aside_too() {
        let path = temp_file("binary");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(load(&path).is_empty());
        assert!(path.with_extension("json.bad").exists());
    }

    // The id names the folder a cancel deletes.
    #[test]
    fn a_saved_download_with_a_path_for_an_id_is_refused() {
        let mut reg = JobRegistry::new();
        reg.restore(vec![Job { id: "..".into(), ..job("https://a.example/1") }, job("https://a.example/2")]);
        assert_eq!(reg.list().len(), 1);
    }

    #[test]
    fn old_finished_downloads_drop_off_but_unfinished_ones_never_do() {
        let mut jobs: Vec<Job> = (0..MAX_FINISHED + 10)
            .map(|i| Job { status: JobStatus::Done, ..job(&format!("https://a.example/{i}")) })
            .collect();
        jobs.insert(0, job("https://a.example/waiting"));
        let kept: Vec<Job> = serde_json::from_str(&to_json(jobs).unwrap()).unwrap();
        assert_eq!(kept.len(), MAX_FINISHED + 1);
        assert_eq!(kept[0].url, "https://a.example/waiting");
        assert_eq!(kept[1].url, "https://a.example/10");
    }
}
