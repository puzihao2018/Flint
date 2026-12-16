//! Downloading and unpacking the pinned archives of binary recipes.
use super::Artifact;
use crate::engine::{err, Config, Engine, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

fn mb(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / 1_000_000.0)
}

/// Download `a` to `to`, showing progress, and refuse it unless its SHA-256
/// matches the pin. A file already there with the right hash is kept, and an
/// interrupted download (`<to>.part`) continues where it stopped.
pub(super) fn download(
    engine: &Engine,
    c: &Config,
    cancel: &AtomicBool,
    a: &Artifact,
    to: &Path,
) -> Result<()> {
    if sha256_file(to).is_ok_and(|h| h.eq_ignore_ascii_case(&a.sha256)) {
        return Ok(());
    }
    let stage = |done: u64, total: u64| {
        msg!(
            "stage_download",
            name = &a.name,
            done = mb(done),
            total = mb(total)
        )
    };
    engine.log(&c.id, stage(0, a.size));
    let http = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .timeout(None)
        .user_agent("Flint")
        .build()
        .map_err(err)?;
    // Continue an interrupted download where it stopped.
    let part = to.with_extension("part");
    let have = fs::metadata(&part).map_or(0, |m| m.len());
    let mut request = http.get(&a.url);
    if have > 0 && have < a.size {
        request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let mut response = request
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| msg!("download_failed", name = &a.name, error = e.to_string()))?;
    let resumed = have > 0 && response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let mut hash = Sha256::new();
    let mut done = 0u64;
    let mut file = if resumed {
        io::copy(&mut fs::File::open(&part).map_err(err)?, &mut hash).map_err(err)?;
        done = have;
        engine.log(
            &c.id,
            msg!("download_resumed", name = &a.name, done = mb(have)),
        );
        fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(err)?
    } else {
        fs::File::create(&part).map_err(err)?
    };
    let total = response.content_length().map_or(a.size, |n| n + done);
    let mut buf = vec![0u8; 256 * 1024];
    let mut shown = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            // The part stays, so the next attempt continues from here.
            return Err(msg!("task_cancelled"));
        }
        let n = response
            .read(&mut buf)
            .map_err(|e| msg!("download_failed", name = &a.name, error = e.to_string()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(err)?;
        done += n as u64;
        if shown.elapsed() > Duration::from_millis(500) {
            shown = Instant::now();
            engine.update(&c.id, |e| e.view.stage = Some(stage(done, total)));
        }
    }
    file.sync_all().map_err(err)?;
    drop(file);
    let got = format!("{:x}", hash.finalize());
    if !got.eq_ignore_ascii_case(&a.sha256) {
        let _ = fs::remove_file(&part);
        return Err(msg!("download_hash_mismatch", name = &a.name));
    }
    fs::rename(&part, to).map_err(err)
}

pub(super) fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Unpack a `.zip` or `.tar.gz` into `dir`, refusing entries that would land
/// outside it.
pub(super) fn unpack(archive: &Path, dir: &Path) -> io::Result<()> {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    if name.ends_with(".tar.gz") {
        let gz = flate2::read::GzDecoder::new(fs::File::open(archive)?);
        let mut tar = tar::Archive::new(gz);
        tar.set_preserve_permissions(true);
        for entry in tar.entries()? {
            // unpack_in skips entries that escape `dir`.
            entry?.unpack_in(dir)?;
        }
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?).map_err(io::Error::other)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(io::Error::other)?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(io::Error::other(format!("unsafe path {}", entry.name())));
        };
        let path = dir.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&path)?;
        io::copy(&mut entry, &mut out)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(mode & 0o755))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_and_tar_unpack_and_refuse_escapes() {
        let dir = tempfile::tempdir().unwrap();
        // zip with a nested executable and an escaping entry
        let zip_path = dir.path().join("a.zip");
        {
            let mut z = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            z.start_file("bin/tool", opts).unwrap();
            z.write_all(b"hi").unwrap();
            z.finish().unwrap();
        }
        let out = dir.path().join("out");
        unpack(&zip_path, &out).unwrap();
        assert_eq!(fs::read(out.join("bin/tool")).unwrap(), b"hi");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(out.join("bin/tool"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111);
        }
        let bad = dir.path().join("bad.zip");
        {
            let mut z = zip::ZipWriter::new(fs::File::create(&bad).unwrap());
            z.start_file("../evil", zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        assert!(unpack(&bad, &dir.path().join("out2")).is_err());
        assert!(!dir.path().join("evil").exists());

        let tgz = dir.path().join("b.tar.gz");
        {
            let gz = flate2::write::GzEncoder::new(
                fs::File::create(&tgz).unwrap(),
                flate2::Compression::fast(),
            );
            let mut t = tar::Builder::new(gz);
            let mut header = tar::Header::new_gnu();
            header.set_size(2);
            header.set_mode(0o755);
            header.set_cksum();
            t.append_data(&mut header, "llama-b1/llama-server", &b"ok"[..])
                .unwrap();
            t.into_inner().unwrap().finish().unwrap();
        }
        unpack(&tgz, &out).unwrap();
        assert_eq!(fs::read(out.join("llama-b1/llama-server")).unwrap(), b"ok");
        assert_eq!(
            super::super::DataRecipe::find_binary(&out, "llama-server"),
            cfg!(not(windows)).then(|| out.join("llama-b1/llama-server"))
        );
    }
}
