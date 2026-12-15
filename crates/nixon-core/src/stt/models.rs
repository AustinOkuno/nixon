//! Catalogue and downloader for whisper.cpp ggml models.
//!
//! CPU speed/quality tradeoffs (rough, 4-8 modern cores, a ~5 s dictation):
//! - `tiny` / `tiny.en` (75 MB): ~0.1-0.2 s. Fine for short English, weak on names, accents
//!   and other languages.
//! - `base` / `base.en` (142 MB): ~0.3-0.5 s. The default: good everyday dictation and keeps
//!   the < 1 s latency budget on most laptops.
//! - `small` / `small.en` (466 MB): ~1-2 s. Clearly better punctuation, names and accents.
//! - `large-v3-turbo-q5_0` (547 MB): ~2-4 s on CPU, near large-v3 quality; the best choice
//!   with a GPU build (`whisper-vulkan` / `whisper-cuda`), where it is well under 1 s.
//! - `large-v3-turbo` (1.6 GB): same quality as q5_0 with more memory; only worth it on GPU.
//!
//! `.en` models are English-only and slightly more accurate for English at the same size;
//! the others are multilingual and auto-detect the language.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelInfo {
    /// Short name used in the UI and IPC, e.g. "base.en".
    pub name: &'static str,
    /// File name inside the models directory, e.g. "ggml-base.en.bin".
    pub file: &'static str,
    /// Approximate download size in MB.
    pub size_mb: u64,
    pub english_only: bool,
}

pub const MODELS: &[ModelInfo] = &[
    model("tiny", "ggml-tiny.bin", 75, false),
    model("tiny.en", "ggml-tiny.en.bin", 75, true),
    model("base", "ggml-base.bin", 142, false),
    model("base.en", "ggml-base.en.bin", 142, true),
    model("small", "ggml-small.bin", 466, false),
    model("small.en", "ggml-small.en.bin", 466, true),
    model(
        "large-v3-turbo-q5_0",
        "ggml-large-v3-turbo-q5_0.bin",
        547,
        false,
    ),
    model("large-v3-turbo", "ggml-large-v3-turbo.bin", 1549, false),
];

const fn model(
    name: &'static str,
    file: &'static str,
    size_mb: u64,
    english_only: bool,
) -> ModelInfo {
    ModelInfo {
        name,
        file,
        size_mb,
        english_only,
    }
}

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";
/// First bytes of every whisper.cpp ggml model (0x67676d6c little-endian).
const GGML_MAGIC: &[u8; 4] = b"lmgg";

impl ModelInfo {
    pub fn url(&self) -> String {
        format!("{BASE_URL}{}", self.file)
    }
}

/// Look up a model by name ("base.en") or file name ("ggml-base.en.bin").
pub fn find(name_or_file: &str) -> Option<&'static ModelInfo> {
    MODELS
        .iter()
        .find(|m| m.name == name_or_file || m.file == name_or_file)
}

/// Where a model file lives inside the models directory.
pub fn model_path(dir: &Path, file: &str) -> PathBuf {
    dir.join(file)
}

/// Download a catalogue model into `dest_dir` and return its path.
///
/// Streams into `<file>.part`, checks the size (Content-Length when sent, and at least half
/// the catalogue size) and the ggml magic, then renames atomically. `progress(downloaded,
/// total)` is called as bytes arrive. Blocking: call it off the UI/hotkey threads.
pub fn download(
    name: &str,
    dest_dir: &Path,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf> {
    let m = find(name).ok_or_else(|| Error::Other(format!("unknown model: {name}")))?;
    download_from(
        &m.url(),
        &model_path(dest_dir, m.file),
        m.size_mb * 1_000_000 / 2,
        progress,
    )
}

/// Download `url` to `dest` via `dest.part`; fails if fewer than `min_bytes` arrive.
pub fn download_from(
    url: &str,
    dest: &Path,
    min_bytes: u64,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let res = fetch(url, &part, min_bytes, &mut progress)
        .and_then(|()| fs::rename(&part, dest).map_err(Error::from));
    if res.is_err() {
        let _ = fs::remove_file(&part);
    }
    res.map(|()| dest.to_path_buf())
}

fn fetch(
    url: &str,
    part: &Path,
    min_bytes: u64,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let err = |e: String| Error::Other(format!("model download from {url}: {e}"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    let resp = agent.get(url).call().map_err(|e| err(e.to_string()))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(err(format!("HTTP {status}")));
    }
    let total = resp.body().content_length();
    let mut reader = resp.into_body().into_reader();
    let mut file = File::create(part)?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    let mut head = Vec::with_capacity(4);
    progress(0, total);
    loop {
        let n = reader.read(&mut buf).map_err(|e| err(e.to_string()))?;
        if n == 0 {
            break;
        }
        if head.len() < 4 {
            let take = (4 - head.len()).min(n);
            head.extend_from_slice(&buf[..take]);
        }
        file.write_all(&buf[..n])?;
        done += n as u64;
        progress(done, total);
    }
    file.sync_all()?;
    if let Some(t) = total.filter(|t| *t != done) {
        return Err(err(format!("incomplete: got {done} of {t} bytes")));
    }
    if done < min_bytes {
        return Err(err(format!(
            "file too small ({done} bytes, expected at least {min_bytes})"
        )));
    }
    if head != GGML_MAGIC {
        return Err(err("not a ggml model file".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    #[test]
    fn catalogue() {
        assert_eq!(MODELS.len(), 8);
        let b = find("base").unwrap();
        assert_eq!(b.file, "ggml-base.bin");
        assert!(!b.english_only);
        assert_eq!(
            b.url(),
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"
        );
        assert_eq!(find("ggml-tiny.en.bin").unwrap().name, "tiny.en");
        assert!(find("tiny.en").unwrap().english_only);
        assert_eq!(
            find("large-v3-turbo-q5_0").unwrap().file,
            "ggml-large-v3-turbo-q5_0.bin"
        );
        assert!(find("huge").is_none());
        for m in MODELS {
            assert!(m.file.starts_with("ggml-") && m.file.ends_with(".bin"));
            assert_eq!(m.english_only, m.name.ends_with(".en"));
        }
        // The settings default must be in the catalogue.
        let default = crate::settings::Settings::default().stt.local_model;
        assert!(find(&default).is_some(), "{default}");
    }

    #[test]
    fn model_path_joins() {
        assert_eq!(
            model_path(Path::new("/m"), "ggml-base.bin"),
            Path::new("/m").join("ggml-base.bin")
        );
    }

    #[test]
    fn unknown_model_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(download("nope", dir.path(), |_, _| {}).is_err());
    }

    /// Serves one response per entry, then exits. `declared_len` overrides Content-Length.
    fn serve(responses: Vec<(u16, Vec<u8>, Option<usize>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for (status, body, declared) in responses {
                let (mut s, _) = listener.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                while r.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                    line.clear();
                }
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    declared.unwrap_or(body.len())
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://{addr}/ggml-test.bin")
    }

    fn fake_model(len: usize) -> Vec<u8> {
        let mut v = GGML_MAGIC.to_vec();
        v.extend((0..len - 4).map(|i| i as u8));
        v
    }

    #[test]
    fn downloads_with_progress_and_atomic_rename() {
        let body = fake_model(600_000);
        let url = serve(vec![(200, body.clone(), None)]);
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("models").join("ggml-test.bin");
        let mut calls = vec![];
        let p = download_from(&url, &dest, 100_000, |d, t| calls.push((d, t))).unwrap();
        assert_eq!(p, dest);
        assert_eq!(fs::read(&dest).unwrap(), body);
        assert!(!dir.path().join("models/ggml-test.bin.part").exists());
        assert_eq!(calls.first(), Some(&(0, Some(600_000))));
        assert_eq!(calls.last(), Some(&(600_000, Some(600_000))));
        assert!(calls.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn rejects_bad_downloads_and_cleans_up() {
        let mut not_ggml = fake_model(2000);
        not_ggml[..4].copy_from_slice(b"<htm");
        let url = serve(vec![
            (404, b"not found".to_vec(), None),
            (200, fake_model(100), None),        // too small
            (200, not_ggml, None),               // HTML error page, say
            (200, fake_model(1000), Some(5000)), // connection closed early
        ]);
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("ggml-test.bin");
        for expect in ["HTTP 404", "too small", "not a ggml", ""] {
            let e = download_from(&url, &dest, 500, |_, _| {}).unwrap_err();
            assert!(e.to_string().contains(expect), "{e}");
            assert!(!dest.exists());
            assert!(!dir.path().join("ggml-test.bin.part").exists());
        }
    }
}
