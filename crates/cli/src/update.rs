use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::Duration;

pub const REPO: &str = "RealTask/Task-Code";

fn target_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        ("windows", "aarch64") => Some("aarch64-pc-windows-msvc"),
        _ => None,
    }
}

/// Target triple used in release asset names for the running platform.
pub fn target_triple() -> Option<&'static str> {
    target_for(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn normalize_version(version: &str) -> String {
    version.trim().trim_start_matches('v').to_string()
}

/// Release asset name, matching `.github/workflows/release.yml`.
pub fn asset_name(version: &str, target: &str) -> String {
    let version = normalize_version(version);
    let extension = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("taskcode-v{version}-{target}.{extension}")
}

/// Parse a `SHA256SUMS` file (`<hex>  <file>` or `<hex> *<file>`) and return the
/// checksum for `asset`.
pub fn parse_checksums(text: &str, asset: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        let name = name.trim_start_matches('*');
        let name = name.rsplit('/').next().unwrap_or(name);
        if name == asset && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Extract the `taskcode` (or `taskcode.exe`) binary from a release archive.
pub fn extract_binary(archive: &[u8], target: &str) -> Result<Vec<u8>> {
    let wanted = if target.contains("windows") {
        "taskcode.exe"
    } else {
        "taskcode"
    };
    if target.contains("windows") {
        let mut zip = zip::ZipArchive::new(Cursor::new(archive))
            .map_err(|e| anyhow!("invalid zip archive: {e}"))?;
        for index in 0..zip.len() {
            let mut entry = zip
                .by_index(index)
                .map_err(|e| anyhow!("read zip entry: {e}"))?;
            let name = entry.name().rsplit('/').next().unwrap_or(entry.name());
            if name == wanted {
                let mut data = Vec::new();
                entry
                    .read_to_end(&mut data)
                    .map_err(|e| anyhow!("extract {wanted}: {e}"))?;
                return Ok(data);
            }
        }
        bail!("archive does not contain {wanted}");
    }
    let decoder = flate2::read::GzDecoder::new(Cursor::new(archive));
    let mut tar = tar::Archive::new(decoder);
    for entry in tar
        .entries()
        .map_err(|e| anyhow!("invalid tar archive: {e}"))?
    {
        let mut entry = entry.map_err(|e| anyhow!("read tar entry: {e}"))?;
        let path = entry.path().map_err(|e| anyhow!("tar entry path: {e}"))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if name == wanted {
            let mut data = Vec::new();
            entry
                .read_to_end(&mut data)
                .map_err(|e| anyhow!("extract {wanted}: {e}"))?;
            return Ok(data);
        }
    }
    bail!("archive does not contain {wanted}");
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(format!("taskcode/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()
        .context("build HTTP client")
}

async fn latest_version(client: &reqwest::Client) -> Result<String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("check GitHub releases")?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("no GitHub release has been published yet for {REPO}");
    }
    if !response.status().is_success() {
        bail!(
            "GitHub API returned HTTP {} while checking the latest release",
            response.status().as_u16()
        );
    }
    let value: serde_json::Value = response.json().await.context("parse GitHub release")?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("GitHub release response has no tag_name"))?;
    Ok(normalize_version(tag))
}

async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("download {url}"))?;
    if !response.status().is_success() {
        bail!(
            "download failed with HTTP {} for {url}",
            response.status().as_u16()
        );
    }
    let bytes = response.bytes().await.context("read download body")?;
    Ok(bytes.to_vec())
}

fn replace_current_binary(new_binary: &[u8], exe: &Path) -> Result<()> {
    let parent = exe
        .parent()
        .ok_or_else(|| anyhow!("cannot find directory of {}", exe.display()))?;
    let file_name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("invalid executable path {}", exe.display()))?;
    let staged = parent.join(format!(".{file_name}.new"));
    fs::write(&staged, new_binary).with_context(|| format!("write {}", staged.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
            .with_context(|| format!("chmod {}", staged.display()))?;
    }
    #[cfg(windows)]
    {
        let old = exe.with_extension("old");
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old).with_context(|| {
            format!(
                "move the running binary aside ({}). Close other taskcode processes and retry, or reinstall with install.ps1",
                old.display()
            )
        })?;
        if let Err(e) = fs::rename(&staged, exe) {
            let _ = fs::rename(&old, exe);
            let _ = fs::remove_file(&staged);
            return Err(e).with_context(|| format!("replace {}", exe.display()));
        }
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        if let Err(e) = fs::rename(&staged, exe) {
            let _ = fs::remove_file(&staged);
            return Err(e).with_context(|| {
                format!(
                    "replace {} (check write permissions, or reinstall with install.sh)",
                    exe.display()
                )
            });
        }
        Ok(())
    }
}

/// Run `taskcode update [--version <v>] [--check] [--force]`.
pub async fn run(version: Option<String>, check: bool, force: bool) -> Result<i32> {
    let current = env!("CARGO_PKG_VERSION");
    let Some(target) = target_triple() else {
        bail!(
            "unsupported platform {}/{} for self-update; build from source with `cargo install --path crates/cli`",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    };
    let client = http_client()?;
    let latest = match &version {
        Some(v) => normalize_version(v),
        None => latest_version(&client).await?,
    };
    if latest.is_empty() {
        bail!("could not determine the latest version");
    }
    if check {
        println!("current: v{current}");
        println!("latest:  v{latest}");
        if latest == current {
            println!("taskcode is up to date.");
        } else {
            println!("update available: run `taskcode update` to install v{latest}.");
        }
        return Ok(0);
    }
    if latest == current && !force {
        println!("taskcode v{current} is already up to date (use --force to reinstall).");
        return Ok(0);
    }
    let asset = asset_name(&latest, target);
    let base = format!("https://github.com/{REPO}/releases/download/v{latest}");
    println!("Downloading {asset} ...");
    let checksums = download(&client, &format!("{base}/SHA256SUMS"))
        .await
        .context("download SHA256SUMS (release is missing its checksum file)")?;
    let checksums_text = String::from_utf8_lossy(&checksums);
    let expected = parse_checksums(&checksums_text, &asset)
        .ok_or_else(|| anyhow!("SHA256SUMS has no entry for {asset}"))?;
    let archive = download(&client, &format!("{base}/{asset}")).await?;
    let actual = sha256_hex(&archive);
    if actual != expected {
        bail!(
            "checksum mismatch for {asset}: expected {expected}, got {actual}; refusing to install"
        );
    }
    let binary = extract_binary(&archive, target)?;
    let exe = std::env::current_exe().context("locate current executable")?;
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    replace_current_binary(&binary, &exe)?;
    println!(
        "Updated taskcode v{current} -> v{latest} ({})",
        exe.display()
    );
    Ok(0)
}

/// Remove a leftover `taskcode.old` binary from a previous Windows update.
pub fn cleanup_old_binary() {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            let old = exe.with_extension("old");
            let _ = fs::remove_file(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn maps_platforms_to_release_targets() {
        assert_eq!(
            target_for("linux", "x86_64"),
            Some("x86_64-unknown-linux-gnu")
        );
        assert_eq!(target_for("macos", "aarch64"), Some("aarch64-apple-darwin"));
        assert_eq!(
            target_for("windows", "x86_64"),
            Some("x86_64-pc-windows-msvc")
        );
        assert_eq!(target_for("plan9", "mips"), None);
    }

    #[test]
    fn asset_names_follow_release_convention() {
        assert_eq!(
            asset_name("v0.2.0", "x86_64-unknown-linux-gnu"),
            "taskcode-v0.2.0-x86_64-unknown-linux-gnu.tar.gz"
        );
        assert_eq!(
            asset_name("0.2.0", "x86_64-pc-windows-msvc"),
            "taskcode-v0.2.0-x86_64-pc-windows-msvc.zip"
        );
    }

    #[test]
    fn parses_checksum_files() {
        let text = "\
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  taskcode-v0.2.0-x86_64-unknown-linux-gnu.tar.gz
ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff *taskcode-v0.2.0-x86_64-pc-windows-msvc.zip
";
        assert_eq!(
            parse_checksums(text, "taskcode-v0.2.0-x86_64-unknown-linux-gnu.tar.gz").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            parse_checksums(text, "taskcode-v0.2.0-x86_64-pc-windows-msvc.zip").as_deref(),
            Some("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff")
        );
        assert!(parse_checksums(text, "other.tar.gz").is_none());
        assert!(parse_checksums("nothex  file", "file").is_none());
    }

    #[test]
    fn hashes_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn extracts_binary_from_tar_gz() {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            let data = b"#!/bin/sh\necho hi\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(
                    &mut header,
                    "taskcode-v0.2.0-x86_64-unknown-linux-gnu/taskcode",
                    &data[..],
                )
                .unwrap();
            builder.finish().unwrap();
        }
        let archive = encoder.finish().unwrap();
        let binary = extract_binary(&archive, "x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(binary, b"#!/bin/sh\necho hi\n");
    }

    #[test]
    fn extracts_binary_from_zip() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer
                .start_file(
                    "taskcode-v0.2.0-x86_64-pc-windows-msvc/taskcode.exe",
                    options,
                )
                .unwrap();
            writer.write_all(b"MZ fake exe").unwrap();
            writer.finish().unwrap();
        }
        let archive = cursor.into_inner();
        let binary = extract_binary(&archive, "x86_64-pc-windows-msvc").unwrap();
        assert_eq!(binary, b"MZ fake exe");
    }
}
