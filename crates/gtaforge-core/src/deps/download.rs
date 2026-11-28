//! Downloads a file and verifies its sha256.
//!
//! Rules:
//! - https only. Plain http is allowed only to `127.0.0.1`, for tests.
//! - A response that is HTML (a landing or login page instead of the file)
//!   is treated as "hotlinking blocked", so the caller opens the official page.
//! - The body is streamed to a temp file and hashed as it arrives. On any hash
//!   mismatch the file is deleted. A mismatching file is never returned and
//!   never executed.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("only https downloads are allowed: {0}")]
    InsecureUrl(String),
    #[error("the server returned a web page instead of the file; open the official page instead")]
    HotlinkBlocked,
    #[error("download failed: {0}")]
    Http(String),
    #[error("download is larger than the {0} byte limit")]
    TooLarge(u64),
    #[error(
        "downloaded file does not match the expected sha256 (expected {expected}, got {actual}); it was deleted"
    )]
    HashMismatch { expected: String, actual: String },
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

impl DownloadError {
    pub fn code(&self) -> &'static str {
        match self {
            DownloadError::InsecureUrl(_) => "E_DL_INSECURE",
            DownloadError::HotlinkBlocked => "E_DL_HOTLINK",
            DownloadError::Http(_) => "E_DL_HTTP",
            DownloadError::TooLarge(_) => "E_DL_TOO_LARGE",
            DownloadError::HashMismatch { .. } => "E_HASH_MISMATCH",
            DownloadError::Io(_) => "E_IO",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadRequest<'a> {
    pub url: &'a str,
    pub expected_sha256: &'a str,
    /// Final file name inside `dest_dir`.
    pub file_name: &'a str,
    pub dest_dir: &'a Path,
    pub max_bytes: u64,
}

fn check_url(url: &str) -> Result<(), DownloadError> {
    if url.starts_with("https://") || url.starts_with("http://127.0.0.1:") {
        Ok(())
    } else {
        Err(DownloadError::InsecureUrl(url.to_owned()))
    }
}

/// Download with progress callback `(received, total_if_known)`.
pub fn download_verified(
    req: &DownloadRequest<'_>,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, DownloadError> {
    check_url(req.url)?;
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("GTAForge/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            // Redirects must stay on https (GitHub → its CDN).
            if attempt.previous().len() > 5 {
                attempt.error("too many redirects")
            } else if attempt.url().scheme() == "https"
                || attempt.url().host_str() == Some("127.0.0.1")
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|e| DownloadError::Http(e.to_string()))?;

    let mut resp = client
        .get(req.url)
        .send()
        .map_err(|e| DownloadError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(DownloadError::Http(format!("HTTP {}", resp.status())));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if content_type.starts_with("text/html") {
        return Err(DownloadError::HotlinkBlocked);
    }
    let total = resp.content_length();
    if total.is_some_and(|t| t > req.max_bytes) {
        return Err(DownloadError::TooLarge(req.max_bytes));
    }

    std::fs::create_dir_all(req.dest_dir)?;
    let final_path = req.dest_dir.join(req.file_name);
    let tmp = req.dest_dir.join(format!("{}.part", req.file_name));
    let result = (|| -> Result<String, DownloadError> {
        let mut out = std::fs::File::create(&tmp)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut received: u64 = 0;
        loop {
            let n = resp
                .read(&mut buf)
                .map_err(|e| DownloadError::Http(e.to_string()))?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > req.max_bytes {
                return Err(DownloadError::TooLarge(req.max_bytes));
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            progress(received, total);
        }
        out.flush()?;
        Ok(crate::hash::hex(&hasher.finalize()))
    })();

    match result {
        Ok(actual) if actual == req.expected_sha256 => {
            std::fs::rename(&tmp, &final_path)?;
            Ok(final_path)
        }
        Ok(actual) => {
            let _ = std::fs::remove_file(&tmp);
            Err(DownloadError::HashMismatch {
                expected: req.expected_sha256.to_owned(),
                actual,
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// One-shot local HTTP server returning `body` with `content_type`.
    fn serve(body: Vec<u8>, content_type: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut req = [0u8; 2048];
                let _ = s.read(&mut req);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{}/file.zip", addr.port())
    }

    fn req<'a>(url: &'a str, sha: &'a str, dir: &'a Path) -> DownloadRequest<'a> {
        DownloadRequest {
            url,
            expected_sha256: sha,
            file_name: "file.zip",
            dest_dir: dir,
            max_bytes: 10_000_000,
        }
    }

    #[test]
    fn verified_download_succeeds() {
        let body = b"PK\x03\x04 pretend zip".to_vec();
        let sha = crate::hash::sha256_bytes(&body);
        let url = serve(body.clone(), "application/zip");
        let dir = tempfile::tempdir().expect("tmp");
        let mut last = 0;
        let p = download_verified(&req(&url, &sha, dir.path()), |r, _| last = r).expect("download");
        assert_eq!(std::fs::read(p).expect("read"), body);
        assert_eq!(last, body.len() as u64);
    }

    #[test]
    fn hash_mismatch_deletes_the_file() {
        let url = serve(b"tampered".to_vec(), "application/octet-stream");
        let dir = tempfile::tempdir().expect("tmp");
        let r = download_verified(&req(&url, &"0".repeat(64), dir.path()), |_, _| {});
        assert!(
            matches!(r, Err(DownloadError::HashMismatch { .. })),
            "{r:?}"
        );
        assert_eq!(
            std::fs::read_dir(dir.path()).expect("ls").count(),
            0,
            "nothing may remain"
        );
    }

    #[test]
    fn html_response_means_hotlink_blocked() {
        let url = serve(b"<html>login</html>".to_vec(), "text/html; charset=utf-8");
        let dir = tempfile::tempdir().expect("tmp");
        let r = download_verified(&req(&url, &"0".repeat(64), dir.path()), |_, _| {});
        assert!(matches!(r, Err(DownloadError::HotlinkBlocked)), "{r:?}");
    }

    #[test]
    fn size_limit_is_enforced() {
        let url = serve(vec![1u8; 5000], "application/zip");
        let dir = tempfile::tempdir().expect("tmp");
        let zeros = "0".repeat(64);
        let mut r = req(&url, &zeros, dir.path());
        r.max_bytes = 100;
        assert!(matches!(
            download_verified(&r, |_, _| {}),
            Err(DownloadError::TooLarge(_))
        ));
    }

    #[test]
    fn plain_http_is_refused() {
        let dir = tempfile::tempdir().expect("tmp");
        let r = download_verified(
            &req(
                "http://www.dev-c.com/files/x.zip",
                &"0".repeat(64),
                dir.path(),
            ),
            |_, _| {},
        );
        assert!(matches!(r, Err(DownloadError::InsecureUrl(_))));
    }
}
