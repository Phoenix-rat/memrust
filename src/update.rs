//! Otomatik güncelleme: depo her güncellendiğinde CI yeni bir sürüm yayımlar
//! (`build-N` etiketi, `memrust.exe` + `memrust.exe.sha256`). Tepsi süreci bunu arka planda
//! denetler, SHA-256'yı doğrular, exe'yi yerinde değiştirir ve kendini yeniden başlatır.
//!
//! Ağ: Windows'un kendi WinHTTP'si (sistem vekil sunucusu ve TLS); ek kütüphane yok.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use crate::sys::{self, wide};

const REPO: &str = "ademiru/memrust";
const ASSET: &str = "memrust.exe";
const MAX_DOWNLOAD: usize = 64 << 20;

/// CI'nin verdiği yapı numarası. Yerel derlemede 0: geliştirme sürümü kendini ezmez.
pub fn current_build() -> u32 {
    option_env!("MEMRUST_BUILD").and_then(|v| v.parse().ok()).unwrap_or(0)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Release {
    pub build: u32,
    exe_url: String,
    sha_url: String,
}

/// En son yayımlanan sürüm (yoksa `None`).
pub fn latest() -> Result<Option<Release>, String> {
    let body = get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))?;
    let text = String::from_utf8(body).map_err(|_| "Invalid response".to_owned())?;
    Ok(parse_release(&text))
}

fn parse_release(json: &str) -> Option<Release> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let build = value["tag_name"].as_str()?.strip_prefix("build-")?.parse().ok()?;
    let assets = value["assets"].as_array()?;
    let url = |name: &str| {
        assets
            .iter()
            .find(|a| a["name"].as_str() == Some(name))
            .and_then(|a| a["browser_download_url"].as_str())
            .filter(|u| u.starts_with("https://github.com/"))
            .map(str::to_owned)
    };
    Some(Release { build, exe_url: url(ASSET)?, sha_url: url(&format!("{ASSET}.sha256"))? })
}

/// İndirir, doğrular ve çalışan exe'nin yerine koyar. Çalışan dosya `.old` olarak kenara
/// alınır (Windows çalışan exe'nin yeniden adlandırılmasına izin verir); bir sonraki açılışta silinir.
pub fn install(release: &Release) -> Result<(), String> {
    let exe = get(&release.exe_url)?;
    let expected = String::from_utf8(get(&release.sha_url)?).map_err(|_| "Invalid checksum".to_owned())?;
    let expected = expected.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    if !exe.starts_with(b"MZ") || exe.len() < 256 * 1024 {
        return Err("Downloaded file is not an executable".to_owned());
    }
    if sha256_hex(&exe)? != expected {
        return Err("SHA-256 mismatch".to_owned());
    }
    replace_exe(&sys::exe_path(), &exe)
}

fn replace_exe(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let staged = sibling(path, "new");
    let old = sibling(path, "old");
    std::fs::write(&staged, bytes).map_err(|e| format!("Write failed: {e}"))?;
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(path, &old) {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("Could not move the old version aside: {e}"));
    }
    if let Err(e) = std::fs::rename(&staged, path) {
        let _ = std::fs::rename(&old, path);
        return Err(format!("Could not put the new version in place: {e}"));
    }
    Ok(())
}

/// Önceki güncellemeden kalan `.old` dosyasını siler (hâlâ kilitliyse sonraki açılışa kalır).
pub fn cleanup() {
    let _ = std::fs::remove_file(sibling(&sys::exe_path(), "old"));
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    path.with_file_name(name)
}

fn sha256_hex(data: &[u8]) -> Result<String, String> {
    let mut digest = [0u8; 32];
    // SAFETY: Tek seferlik SHA-256; giriş ve çıkış tamponları doğru boyutta.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            digest.as_mut_ptr(),
            32,
        )
    };
    if status != 0 {
        return Err("Hashing failed".to_owned());
    }
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

struct Internet(*mut c_void);

impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: WinHTTP tutamacı bir kez kapatılıyor.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn open(handle: *mut c_void, what: &str) -> Result<Internet, String> {
    if handle.is_null() { Err(format!("{what} failed")) } else { Ok(Internet(handle)) }
}

/// Basit HTTPS GET; yönlendirmeleri WinHTTP izler. Yalnız 200 kabul edilir.
fn get(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("HTTPS only")?;
    let (host, path) = rest.split_once('/').map_or((rest, "/".to_owned()), |(h, p)| (h, format!("/{p}")));
    let agent = wide(format!("memrust/{} (build {})", env!("CARGO_PKG_VERSION"), current_build()));
    let headers = wide("Accept: application/vnd.github+json, application/octet-stream\r\n");
    // SAFETY: Tüm dizeler çağrılar boyunca yaşıyor; tutamaçlar Internet ile kapatılıyor.
    unsafe {
        let session = open(
            WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0),
            "Session",
        )?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let connection =
            open(WinHttpConnect(session.0, wide(host).as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0), "Connect")?;
        let request = open(
            WinHttpOpenRequest(
                connection.0,
                wide("GET").as_ptr(),
                wide(&path).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ),
            "Request",
        )?;
        if WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
        {
            return Err("Server unreachable".to_owned());
        }
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            std::ptr::null_mut(),
        );
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read) == 0 {
                return Err("Download interrupted".to_owned());
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > MAX_DOWNLOAD {
                return Err("File larger than expected".to_owned());
            }
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "tag_name": "build-42",
        "assets": [
            {"name": "memrust.exe.sha256", "browser_download_url": "https://github.com/ademiru/memrust/releases/download/build-42/memrust.exe.sha256"},
            {"name": "memrust.exe", "browser_download_url": "https://github.com/ademiru/memrust/releases/download/build-42/memrust.exe"}
        ]
    }"#;

    #[test]
    fn parses_release_assets() {
        let release = parse_release(SAMPLE).unwrap();
        assert_eq!(release.build, 42);
        assert!(release.exe_url.ends_with("/memrust.exe"));
        assert!(release.sha_url.ends_with("/memrust.exe.sha256"));
    }

    #[test]
    fn rejects_foreign_tags_hosts_and_missing_assets() {
        assert_eq!(parse_release(&SAMPLE.replace("build-42", "v1.0")), None);
        assert_eq!(parse_release(&SAMPLE.replace("https://github.com/", "https://evil.example/")), None);
        assert_eq!(parse_release(r#"{"tag_name":"build-3","assets":[]}"#), None);
        assert_eq!(parse_release("çöp"), None);
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(sha256_hex(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn replace_swaps_files_and_keeps_old_aside() {
        let dir = std::env::temp_dir().join(format!("memrust-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("memrust.exe");
        std::fs::write(&exe, b"eski").unwrap();
        replace_exe(&exe, b"yeni").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"yeni");
        assert_eq!(std::fs::read(dir.join("memrust.exe.old")).unwrap(), b"eski");
        assert!(!dir.join("memrust.exe.new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
