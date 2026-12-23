#![allow(dead_code)]

use serde::Deserialize;
use std::path::{Path, PathBuf};
use tokio::process::Command;
use tracing::{debug, warn};

/// How many different videos to try for one track.
const MAX_CANDIDATES: usize = 3;
/// How much worse than the best match a fallback video may score.
const MAX_FALLBACK_SCORE_GAP: i32 = 10;

fn hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    let mut std_cmd = std::process::Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std_cmd.creation_flags(0x08000000);
    }
    Command::from(std_cmd)
}

// ---------------------------------------------------------------------------
// Local executable path
// ---------------------------------------------------------------------------

/// Returns the path to the local yt-dlp executable (next to the running binary).
pub fn get_ytdlp_path() -> std::path::PathBuf {
    let exe_name = if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };

    // 1. Try executable directory (for released app)
    if let Ok(mut path) = std::env::current_exe() {
        path.pop();
        path.push(exe_name);
        if path.exists() {
            return path;
        }
    }

    // 2. Try current working directory (for cargo run)
    if let Ok(mut path) = std::env::current_dir() {
        path.push(exe_name);
        if path.exists() {
            return path;
        }
    }

    // Fallback: expect it in PATH
    std::path::PathBuf::from(exe_name)
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
struct YtdlpEntry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    uploader: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    #[serde(default)]
    channel_is_verified: Option<bool>,
}

#[derive(Debug)]
pub struct YtDownloadResult {
    pub file_path: PathBuf,
    pub video_title: String,
}

// ---------------------------------------------------------------------------
// URL helpers
// ---------------------------------------------------------------------------

pub fn parse_youtube_url(input: &str) -> Option<String> {
    let input = input.trim();
    let re = regex::Regex::new(
        r"(?:youtube\.com/(?:watch\?(?:[^#\s]*&)?v=|embed/|v/|shorts/)|youtu\.be/)([A-Za-z0-9_-]{11})",
    )
    .ok()?;
    re.captures(input).map(|c| c[1].to_string())
}

// ---------------------------------------------------------------------------
// Search + score + download
// ---------------------------------------------------------------------------

pub async fn search_and_download(
    artist: &str,
    title: &str,
    expected_duration_secs: f64,
    output_dir: &Path,
    on_download: impl Fn(),
) -> Result<YtDownloadResult, String> {
    let exe = get_ytdlp_path();

    let queries = [
        format!("{artist} - {title} Official Audio"),
        format!("{artist} - {title} Topic"),
        format!("{artist} {title}"),
    ];

    let mut all_entries: Vec<YtdlpEntry> = Vec::new();

    for query in &queries {
        let search_arg = format!("ytsearch5:{query}");
        debug!("yt-dlp search: {search_arg}");

        let output = hidden_command(&exe)
            .args(["--dump-json", "--flat-playlist", "--no-warnings", "--extractor-args", "youtube:player_client=default,ios", &search_arg])
            .output()
            .await
            .map_err(|e| format!("Impossible de lancer yt-dlp ({}): {e}", exe.display()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            warn!("yt-dlp search failed for '{query}': {stderr}");
            continue;
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if let Ok(entry) = serde_json::from_str::<YtdlpEntry>(line) {
                if !entry.id.is_empty() && !all_entries.iter().any(|e| e.id == entry.id) {
                    all_entries.push(entry);
                }
            }
        }

        if !all_entries.is_empty() {
            break;
        }
    }

    if all_entries.is_empty() {
        return Err(format!(
            "Aucun résultat YouTube pour \"{artist} - {title}\""
        ));
    }

    // Score each result, best first (stable sort: YouTube's order breaks ties)
    let mut scored: Vec<(i32, &YtdlpEntry)> = all_entries
        .iter()
        .map(|entry| {
            let score = score_entry(entry, artist, title, expected_duration_secs);
            debug!(
                "  score={score:+4} | {} | dur={:?}s | {}",
                entry.id, entry.duration, entry.title
            );
            (score, entry)
        })
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));

    let best_score = scored[0].0;
    if best_score < -30 {
        return Err(format!(
            "Pas de bon match YouTube pour \"{artist} - {title}\" (score: {best_score})"
        ));
    }

    on_download();

    // If YouTube keeps refusing the best video, fall back to one that matches almost as well
    let mut last_error = String::new();
    for (score, entry) in scored
        .iter()
        .take_while(|(score, _)| *score >= best_score - MAX_FALLBACK_SCORE_GAP)
        .take(MAX_CANDIDATES)
    {
        let video_url = entry
            .webpage_url
            .clone()
            .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={}", entry.id));
        debug!("Selected: {} (score {score})", entry.title);

        match download_audio(&exe, &video_url, output_dir, &entry.id).await {
            Ok(()) => {
                return Ok(YtDownloadResult {
                    file_path: find_downloaded_file(output_dir, &entry.id)?,
                    video_title: entry.title.clone(),
                });
            }
            Err(e) => {
                warn!("Download of {} failed: {e}", entry.id);
                last_error = e;
            }
        }
    }
    Err(last_error)
}

pub async fn download_direct(
    video_url: &str,
    output_dir: &Path,
) -> Result<YtDownloadResult, String> {
    let exe = get_ytdlp_path();

    let output = hidden_command(&exe)
        .args(["--dump-json", "--no-playlist", "--no-warnings", "--extractor-args", "youtube:player_client=default,ios", video_url])
        .output()
        .await
        .map_err(|e| format!("Impossible de lancer yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("yt-dlp metadata échoué: {stderr}"));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let entry: YtdlpEntry = serde_json::from_str(stdout.lines().next().unwrap_or("{}"))
        .map_err(|e| format!("Parse yt-dlp JSON: {e}"))?;

    download_audio(&exe, video_url, output_dir, &entry.id).await?;
    let file_path = find_downloaded_file(output_dir, &entry.id)?;

    Ok(YtDownloadResult {
        file_path,
        video_title: entry.title,
    })
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn score_entry(entry: &YtdlpEntry, artist: &str, title: &str, expected_dur: f64) -> i32 {
    let mut score: i32 = 0;
    let t = entry.title.to_lowercase();
    let artist_lower = artist.to_lowercase();
    let title_lower = title.to_lowercase();

    if t.contains("official audio") { score += 15; }
    if t.contains("topic") { score += 12; }
    if t.contains(&artist_lower) && t.contains(&title_lower) { score += 10; }
    if let Some(ref ch) = entry.channel {
        let ch_lower = ch.to_lowercase();
        if ch_lower.contains("topic") || ch_lower.contains(&artist_lower) { score += 8; }
    }
    if entry.channel_is_verified == Some(true) { score += 5; }

    let bad_words = [
        "live", "concert", "cover", "remix", "karaoke", "parody",
        "parodie", "reprise", "acoustic version", "slowed", "sped up",
        "8d audio", "nightcore",
    ];
    for w in &bad_words {
        if t.contains(w) { score -= 25; }
    }
    if t.contains("lyric") { score -= 5; }

    if expected_dur > 0.0 {
        if let Some(dur) = entry.duration {
            let diff = (dur - expected_dur).abs();
            if diff <= 3.0 { score += 15; }
            else if diff <= 7.0 { score += 8; }
            else if diff <= 12.0 { /* neutral */ }
            else if diff <= 30.0 { score -= 15; }
            else { score -= 40; }
        }
    }

    score
}

/// Downloads the audio, retrying when YouTube answers 403.
///
/// Those refusals are intermittent and tied to the media URL, so each attempt
/// runs yt-dlp again to obtain a fresh one, with different client settings.
async fn download_audio(exe: &Path, video_url: &str, output_dir: &Path, video_id: &str) -> Result<(), String> {
    let output_template = output_dir.join(format!("{video_id}.%(ext)s"));
    // (delay before the attempt in seconds, extra yt-dlp arguments)
    let attempts: [(u64, &[&str]); 3] = [
        (0, &["--extractor-args", "youtube:player_client=default,ios"]),
        (2, &[]),
        // Unlocks other YouTube clients when Node.js is installed, ignored otherwise
        (5, &["--js-runtimes", "node"]),
    ];

    let mut last_error = String::new();
    for (delay, extra_args) in attempts {
        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;

        let output = hidden_command(exe)
            .args(["-f", "bestaudio/best", "--no-playlist", "--no-warnings"])
            .args(extra_args)
            .arg("-o")
            .arg(&output_template)
            .arg(video_url)
            .output()
            .await
            .map_err(|e| format!("Impossible de lancer yt-dlp: {e}"))?;

        if output.status.success() {
            return Ok(());
        }
        last_error = format!("yt-dlp erreur: {}", String::from_utf8_lossy(&output.stderr).trim());
        if !last_error.contains("HTTP Error 403") {
            break;
        }
        warn!("YouTube returned 403 for {video_id}");
    }
    Err(last_error)
}

fn find_downloaded_file(dir: &Path, video_id: &str) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("Impossible de lire le dossier: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with(video_id) && !name_str.ends_with(".part") && entry.path().is_file() {
            return Ok(entry.path());
        }
    }
    Err(format!(
        "Fichier téléchargé introuvable pour {video_id} dans {}",
        dir.display()
    ))
}
