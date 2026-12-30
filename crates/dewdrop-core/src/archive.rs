use std::{
    cell::Cell,
    fs::{self, File, Permissions},
    io::{self, BufReader, Read},
    os::unix::fs::{FileExt, PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
};

use flate2::read::GzDecoder;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use tar::EntryType;
use uuid::Uuid;
use walkdir::WalkDir;
use xz2::{read::XzDecoder, stream::Stream};
use zip::ZipArchive;

use crate::{CoreError, Result};

#[derive(Clone, Copy, Debug)]
pub struct ArchiveLimits {
    pub max_total_bytes: u64,
    pub max_entries: usize,
}

impl ArchiveLimits {
    pub const fn new(max_total_bytes: u64, max_entries: usize) -> Self {
        Self {
            max_total_bytes,
            max_entries,
        }
    }
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self::new(4 * 1024 * 1024 * 1024, 100_000)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    TarXz,
}

impl ArchiveFormat {
    pub fn detect(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .ok_or(CoreError::UnsupportedArchive)?
            .to_string_lossy()
            .to_ascii_lowercase();
        if name.ends_with(".zip") {
            Ok(Self::Zip)
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Ok(Self::TarGz)
        } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
            Ok(Self::TarXz)
        } else if name.ends_with(".tar") {
            Ok(Self::Tar)
        } else {
            Err(CoreError::UnsupportedArchive)
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SymlinkPolicy {
    #[default]
    RejectAll,
    /// Only for runtime TARs. Targets must exist in the finished tree.
    AllowRelativeWithinRoot,
}

pub fn extract_safely(
    archive_path: &Path,
    dest_dir: &Path,
    format: ArchiveFormat,
    limits: ArchiveLimits,
) -> Result<()> {
    extract_with_policy(
        archive_path,
        dest_dir,
        format,
        limits,
        SymlinkPolicy::RejectAll,
    )
}

/// Publish a complete new tree. Never merge with or replace an existing destination.
pub fn extract_with_policy(
    archive_path: &Path,
    dest_dir: &Path,
    format: ArchiveFormat,
    limits: ArchiveLimits,
    policy: SymlinkPolicy,
) -> Result<()> {
    let input = File::open(archive_path)?;
    if dest_dir.file_name().is_none() {
        return Err(CoreError::InvalidPath(dest_dir.into()));
    }
    let parent = dest_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let stage = tempfile::Builder::new()
        .prefix(&format!(".dewdrop-stage-{}", Uuid::new_v4()))
        .rand_bytes(0)
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(parent)?;
    let root = stage.path();
    tracing::debug!(?format, ?policy, "extracting archive");
    match format {
        ArchiveFormat::Zip => extract_zip(input, root, limits)?,
        ArchiveFormat::Tar => extract_tar(BufReader::new(input), root, limits, policy)?,
        ArchiveFormat::TarGz => extract_tar(GzDecoder::new(input), root, limits, policy)?,
        ArchiveFormat::TarXz => {
            let decoder =
                Stream::new_stream_decoder(256 * 1024 * 1024, 0).map_err(io::Error::other)?;
            extract_tar(XzDecoder::new_stream(input, decoder), root, limits, policy)?;
        }
    }
    verify_staged_tree(root, policy)?;
    // RENAME_NOREPLACE also protects an empty destination created concurrently.
    renameat_with(CWD, root, CWD, dest_dir, RenameFlags::NOREPLACE).map_err(io::Error::from)?;
    let _ = stage.keep();
    Ok(())
}

fn checked_path(path: &Path) -> Result<PathBuf> {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => clean.push(name),
            Component::CurDir => (),
            _ => return Err(CoreError::UnsafeArchiveEntry(path.into())),
        }
    }
    Ok(clean)
}

fn write_file(
    root: &Path,
    name: &Path,
    mode: u32,
    declared_size: u64,
    reader: impl Read,
    remaining: &mut u64,
) -> Result<()> {
    let out = root.join(name);
    if name.as_os_str().is_empty() {
        return Err(CoreError::UnsafeArchiveEntry(name.into()));
    }
    fs::create_dir_all(
        out.parent()
            .ok_or_else(|| CoreError::InvalidPath(out.clone()))?,
    )?;
    let mut file = File::create_new(out)?;
    // Read one byte past the budget to distinguish exact fits from oversized streams.
    let n = io::copy(&mut reader.take(remaining.saturating_add(1)), &mut file)?;
    *remaining = remaining
        .checked_sub(n)
        .ok_or(CoreError::ArchiveLimitExceeded("uncompressed bytes"))?;
    if n != declared_size {
        return Err(
            io::Error::new(io::ErrorKind::InvalidData, "archive entry size mismatch").into(),
        );
    }
    if mode & 0o111 != 0 {
        file.set_permissions(Permissions::from_mode(0o700))?;
    }
    Ok(())
}

// zip indexes by raw name, so duplicates can hide earlier records. Require
// contiguous central headers (46 fixed bytes plus name, extra and comment).
pub(crate) fn advance_zip_central_header(
    offset: &mut u64,
    actual: u64,
    invalid: impl FnOnce() -> CoreError,
    read_lengths: impl FnOnce(u64, &mut [u8; 6]) -> Result<()>,
) -> Result<()> {
    if actual != *offset {
        return Err(invalid());
    }
    let mut lengths = [0; 6];
    read_lengths(actual + 28, &mut lengths)?;
    *offset += 46
        + lengths
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u64::from(u16::from_le_bytes(*b)))
            .sum::<u64>();
    Ok(())
}

fn extract_zip(input: File, root: &Path, limits: ArchiveLimits) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(&input))?;
    if zip.len() > limits.max_entries {
        return Err(CoreError::ArchiveLimitExceeded("entry count"));
    }
    let mut remaining = limits.max_total_bytes;
    let mut offset = zip.central_directory_start();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let original = entry.name()?.replace('\\', "/");
        let invalid = || CoreError::UnsafeArchiveEntry(original.clone().into());
        advance_zip_central_header(
            &mut offset,
            entry.central_header_start(),
            invalid,
            |at, lengths| Ok(input.read_exact_at(lengths, at)?),
        )?;

        let name = entry.enclosed_name().ok_or_else(invalid)?;
        // enclosed_name can discard a leading root or normalize internal '..'.
        if original.as_bytes().get(1) == Some(&b':') || checked_path(Path::new(&original))? != name
        {
            return Err(invalid());
        }
        let mode = entry.unix_mode().unwrap_or(0);
        match (mode & 0o170000, entry.is_dir()) {
            (0 | 0o040000, true) if entry.size() == 0 => fs::create_dir_all(root.join(name))?,
            (0 | 0o100000, false) => {
                write_file(root, &name, mode, entry.size(), &mut entry, &mut remaining)?
            }
            _ => return Err(invalid()),
        }
    }
    Ok(())
}

// tar buffers GNU long names and PAX records before returning an entry.
// Bound those reads separately from the streamed file payload.
const TAR_METADATA_LIMIT: u64 = 1024 * 1024;

struct TarReader<'a, R> {
    input: R,
    available: &'a Cell<u64>,
}

impl<R: Read> Read for TarReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let available = self.available.get();
        if available == 0 && !buf.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "excessive tar metadata",
            ));
        }
        let n = self.input.by_ref().take(available).read(buf)?;
        self.available.set(available - n as u64);
        Ok(n)
    }
}

fn extract_tar(
    reader: impl Read,
    root: &Path,
    limits: ArchiveLimits,
    policy: SymlinkPolicy,
) -> Result<()> {
    let available = Cell::new(TAR_METADATA_LIMIT);
    let mut archive = tar::Archive::new(TarReader {
        input: reader,
        available: &available,
    });
    let mut remaining = limits.max_total_bytes;
    let mut links = Vec::new();
    for (i, entry) in archive.entries()?.enumerate() {
        if i >= limits.max_entries {
            return Err(CoreError::ArchiveLimitExceeded("entry count"));
        }
        if available.get() == 0 {
            return Err(CoreError::ArchiveLimitExceeded("tar metadata"));
        }
        let mut entry = entry?;
        available.set(entry.size().saturating_add(TAR_METADATA_LIMIT));
        let name = checked_path(&entry.path()?)?;
        match entry.header().entry_type() {
            EntryType::Regular => write_file(
                root,
                &name,
                entry.header().mode()?,
                entry.size(),
                &mut entry,
                &mut remaining,
            )?,
            EntryType::Directory if entry.size() == 0 => fs::create_dir_all(root.join(name))?,
            EntryType::Symlink
                if policy == SymlinkPolicy::AllowRelativeWithinRoot && entry.size() == 0 =>
            {
                let target = entry
                    .link_name()?
                    .ok_or_else(|| CoreError::UnsafeArchiveEntry(name.clone()))?;
                validate_link(&name, &target)?;
                let path = root.join(&name);
                fs::create_dir_all(path.parent().ok_or(CoreError::UnsafeArchiveEntry(name))?)?;
                links.push((path, target.into_owned()));
            }
            _ => return Err(CoreError::UnsafeArchiveEntry(name)),
        }
    }
    // Finish the decoder so truncated streams and checksum errors cannot be published.
    let mut tail = archive.into_inner().input.take(TAR_METADATA_LIMIT + 1);
    if io::copy(&mut tail, &mut io::sink())? > TAR_METADATA_LIMIT {
        return Err(CoreError::ArchiveLimitExceeded("tar padding"));
    }
    // All file writes and parent creation finish before any link can redirect them.
    for (path, target) in links {
        symlink(target, path)?;
    }
    Ok(())
}

fn validate_link(name: &Path, target: &Path) -> Result<()> {
    let invalid = || CoreError::UnsafeArchiveEntry(name.into());
    let mut parent = name.parent().ok_or_else(invalid)?;
    let mut descended = false;
    for part in target.components() {
        match part {
            // Once a component could itself be a link, '..' is ambiguous.
            Component::ParentDir if !descended => parent = parent.parent().ok_or_else(invalid)?,
            Component::Normal(_) => descended = true,
            Component::CurDir => (),
            _ => return Err(invalid()),
        }
    }
    if target.as_os_str().is_empty() || (!descended && parent.as_os_str().is_empty()) {
        return Err(invalid());
    }
    Ok(())
}

fn verify_staged_tree(root: &Path, policy: SymlinkPolicy) -> Result<()> {
    let canonical = root.canonicalize()?;
    for entry in WalkDir::new(root).follow_links(false).min_depth(1) {
        let entry = entry?;
        let invalid = || CoreError::UnsafeArchiveEntry(entry.path().into());
        if entry.path_is_symlink() && policy == SymlinkPolicy::RejectAll {
            return Err(invalid());
        }
        let path = entry.path().canonicalize().map_err(|_| invalid())?;
        if path == canonical || !path.starts_with(&canonical) {
            return Err(invalid());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tar::{Builder, Header};
    use zip::{ZipWriter, write::SimpleFileOptions};

    const ALLOW: SymlinkPolicy = SymlinkPolicy::AllowRelativeWithinRoot;
    const REJECT: SymlinkPolicy = SymlinkPolicy::RejectAll;
    const LIMITS: ArchiveLimits = ArchiveLimits::new(1_000_000, 10);

    fn zip(path: &Path, files: &[(&str, &[u8])], link: bool) {
        let mut builder = ZipWriter::new(File::create(path).unwrap());
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for &(name, data) in files {
            builder.start_file(name, options).unwrap();
            builder.write_all(data).unwrap();
        }
        if link {
            builder.add_symlink("alias", "file", options).unwrap();
        }
        builder.finish().unwrap();
    }

    fn tar(files: &[(EntryType, &str, &str)]) -> Vec<u8> {
        let mut tar = Builder::new(Vec::new());
        for &(kind, name, value) in files {
            let mut header = Header::new_gnu();
            header.set_entry_type(kind);
            header.set_mode(0o6755);
            // Bypass the builder's own traversal checks for malicious test cases.
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            let body = if kind == EntryType::Regular {
                value
            } else {
                ""
            };
            if kind.is_symlink() || kind.is_hard_link() {
                header.set_link_name(value).unwrap();
            }
            header.set_size(body.len() as u64);
            header.set_cksum();
            tar.append(&header, body.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap()
    }

    fn failed(path: &Path, limits: ArchiveLimits, policy: SymlinkPolicy) -> CoreError {
        let root = path.parent().unwrap();
        let dest = root.join("out");
        let err = extract_with_policy(
            path,
            &dest,
            ArchiveFormat::detect(path).unwrap(),
            limits,
            policy,
        )
        .unwrap_err();
        assert!(!dest.exists());
        assert_eq!(
            fs::read_dir(root).unwrap().count(),
            1,
            "staging leak or escaped file"
        );
        err
    }

    #[test]
    fn zip_slip_and_absolute_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.zip");
        for bad in [
            "../escape",
            "/etc/passwd",
            "a/../file",
            "..\\escape",
            "C:\\escape",
        ] {
            zip(&path, &[("ok", b"data"), (bad, b"bad")], false);
            assert!(
                matches!(
                    failed(&path, LIMITS, REJECT),
                    CoreError::UnsafeArchiveEntry(_)
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn zip_links_rejected_even_with_tar_opt_in() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.zip");
        zip(&path, &[("file", b"ok")], true);
        for policy in [REJECT, ALLOW] {
            assert!(matches!(
                failed(&path, LIMITS, policy),
                CoreError::UnsafeArchiveEntry(_)
            ));
        }
    }

    #[test]
    fn zip_special_modes_and_duplicate_names() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("special.zip");
        zip(&path, &[("one", b"1"), ("two", b"2")], false);
        let mut data = fs::read(&path).unwrap();
        let index = data
            .windows(4)
            .position(|part| part == b"PK\x01\x02")
            .unwrap();
        for mode in [0o010000u16, 0o020000, 0o060000, 0o140000] {
            let mut changed = data.clone();
            changed[index + 40..index + 42].copy_from_slice(&mode.to_le_bytes());
            fs::write(&path, changed).unwrap();
            assert!(matches!(
                failed(&path, LIMITS, REJECT),
                CoreError::UnsafeArchiveEntry(_)
            ));
        }
        for i in 0..data.len() - 2 {
            if &data[i..i + 3] == b"two" {
                data[i..i + 3].copy_from_slice(b"one");
            }
        }
        fs::write(&path, data).unwrap();
        assert!(matches!(
            failed(&path, LIMITS, REJECT),
            CoreError::UnsafeArchiveEntry(_)
        ));
    }

    #[test]
    fn zip_bomb_limits_and_exact_fit() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("file.zip");
        zip(
            &path,
            &[("dir/first", b"x"), ("second", &[0; 100_000])],
            false,
        );
        for limits in [
            ArchiveLimits::new(100_000, 2),
            ArchiveLimits::new(200_000, 1),
        ] {
            assert!(matches!(
                failed(&path, limits, REJECT),
                CoreError::ArchiveLimitExceeded(_)
            ));
        }
        let out = tmp.path().join("out");
        extract_safely(
            &path,
            &out,
            ArchiveFormat::Zip,
            ArchiveLimits::new(100_001, 2),
        )
        .unwrap();
        assert_eq!(fs::read(out.join("dir/first")).unwrap(), b"x");
        assert_eq!(fs::metadata(out.join("second")).unwrap().len(), 100_000);
    }

    #[test]
    fn refuse_existing_destination_and_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("file.zip");
        let out = tmp.path().join("out");
        zip(&path, &[("new", b"new")], false);
        fs::create_dir(&out).unwrap();
        for occupied in [false, true] {
            if occupied {
                fs::write(out.join("keep"), b"keep").unwrap();
            }
            assert!(extract_safely(&path, &out, ArchiveFormat::Zip, LIMITS).is_err());
            assert!(!out.join("new").exists());
            assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
        }
        assert_eq!(fs::read(out.join("keep")).unwrap(), b"keep");
    }

    #[test]
    fn tar_relative_links_are_opt_in_and_may_point_forward() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("file.tar");
        let out = tmp.path().join("out");
        fs::write(
            &path,
            tar(&[
                (EntryType::Symlink, "files/lib/a", "../lib/b"),
                (EntryType::Symlink, "files/lib/b", "real"),
                (EntryType::Regular, "files/lib/real", "abc"),
            ]),
        )
        .unwrap();
        assert!(matches!(
            failed(&path, LIMITS, REJECT),
            CoreError::UnsafeArchiveEntry(_)
        ));
        extract_with_policy(&path, &out, ArchiveFormat::Tar, LIMITS, ALLOW).unwrap();
        let link = out.join("files/lib/a");
        assert!(link.is_symlink());
        assert_eq!(fs::read(&link).unwrap(), b"abc");
        assert_eq!(
            fs::metadata(link).unwrap().permissions().mode() & 0o7777,
            0o700
        );
    }

    #[test]
    fn tar_rejects_escapes_special_files_and_bad_links() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.tar");
        for entry in [
            (EntryType::Regular, "/etc/passwd", "bad"),
            (EntryType::Regular, "a/../b", "bad"),
            (EntryType::Symlink, "lib/a", "../../etc/passwd"),
            (EntryType::Symlink, "lib/a", "/etc/passwd"),
            (EntryType::Symlink, "lib/a", ".."),
            (EntryType::Symlink, "lib/a", "a"),
            (EntryType::Symlink, "lib/a", "missing"),
            (EntryType::Link, "b", "file"),
            (EntryType::Char, "dev", ""),
            (EntryType::Block, "dev", ""),
            (EntryType::Fifo, "pipe", ""),
        ] {
            fs::write(&path, tar(&[(EntryType::Regular, "file", "ok"), entry])).unwrap();
            assert!(
                matches!(
                    failed(&path, LIMITS, ALLOW),
                    CoreError::UnsafeArchiveEntry(_)
                ),
                "{entry:?}"
            );
        }
    }

    #[test]
    fn tar_link_cannot_redirect_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.tar");
        fs::write(
            &path,
            tar(&[
                (EntryType::Directory, "target", ""),
                (EntryType::Symlink, "alias", "target"),
                (EntryType::Regular, "alias/file", "data"),
            ]),
        )
        .unwrap();
        failed(&path, LIMITS, ALLOW);
    }

    #[test]
    fn reject_truncated_payload_and_oversized_tar_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.tar");
        let bytes = tar(&[(EntryType::Regular, "data", "abc")]);
        fs::write(&path, &bytes[..513]).unwrap();
        failed(&path, LIMITS, REJECT);

        let mut header = Header::new_gnu();
        header.set_entry_type(EntryType::GNULongName);
        header.set_size(TAR_METADATA_LIMIT);
        header.set_cksum();
        let mut data = header.as_bytes().to_vec();
        data.resize(data.len() + TAR_METADATA_LIMIT as usize, b'x');
        fs::write(&path, data).unwrap();
        assert!(matches!(
            failed(&path, LIMITS, REJECT),
            CoreError::ArchiveLimitExceeded("tar metadata")
        ));
    }

    #[test]
    fn staged_tree_rechecks_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("stage");
        fs::create_dir(&root).unwrap();
        fs::write(tmp.path().join("outside"), b"").unwrap();
        symlink("../outside", root.join("alias")).unwrap();
        for policy in [REJECT, ALLOW] {
            assert!(matches!(
                verify_staged_tree(&root, policy),
                Err(CoreError::UnsafeArchiveEntry(_))
            ));
        }
    }

    #[test]
    fn all_tar_formats_enforce_limits() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tar(&[
            (EntryType::Directory, "dir", ""),
            (EntryType::Regular, "dir/file", "abc"),
        ]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&data).unwrap();
        let mut xz = xz2::write::XzEncoder::new(Vec::new(), 1);
        xz.write_all(&data).unwrap();
        for (name, bytes) in [
            ("f.tar", data),
            ("f.tar.gz", gz.finish().unwrap()),
            ("f.tar.xz", xz.finish().unwrap()),
        ] {
            let root = tmp.path().join(name);
            fs::create_dir(&root).unwrap();
            let path = root.join(name);
            fs::write(&path, bytes).unwrap();
            for limits in [ArchiveLimits::new(2, 2), ArchiveLimits::new(3, 1)] {
                assert!(matches!(
                    failed(&path, limits, REJECT),
                    CoreError::ArchiveLimitExceeded(_)
                ));
            }
            let out = root.join("out");
            extract_safely(
                &path,
                &out,
                ArchiveFormat::detect(&path).unwrap(),
                ArchiveLimits::new(3, 2),
            )
            .unwrap();
            assert_eq!(fs::read(out.join("dir/file")).unwrap(), b"abc");
        }
    }
}
