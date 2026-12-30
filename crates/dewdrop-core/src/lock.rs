use crate::{CoreError, Result};
use std::{
    fs::{File, TryLockError},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

pub const PREFIX_LOCK_FILE: &str = ".dewdrop.lock";

/// Closing this file releases the lock. Keep the inode in place for other contenders.
#[derive(Debug)]
#[must_use]
pub struct PrefixLock {
    _file: File,
}

impl PrefixLock {
    pub fn acquire(prefix_dir: &Path) -> Result<Self> {
        crate::paths::create_private_dir_all(prefix_dir)?;
        let path = prefix_dir.join(PREFIX_LOCK_FILE);
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&path)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(TryLockError::WouldBlock) => Err(CoreError::PrefixLocked { path }),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }
}

impl Drop for PrefixLock {
    fn drop(&mut self) {
        // Explicitly unlock so a concurrently forked child awaiting exec cannot hold the flock.
        let _ = self._file.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn exclusive_across_processes() {
        const CHILD_PREFIX: &str = "DEWDROP_TEST_LOCK_PREFIX";
        if let Some(path) = std::env::var_os(CHILD_PREFIX) {
            assert!(matches!(
                PrefixLock::acquire(Path::new(&path)),
                Err(CoreError::PrefixLocked { .. })
            ));
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let _lock = PrefixLock::acquire(tmp.path()).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "lock::tests::exclusive_across_processes"])
            .env(CHILD_PREFIX, tmp.path())
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
    }

    #[test]
    fn exclusive_until_drop() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path().join("prefix");
        let lock = PrefixLock::acquire(&prefix).unwrap();
        assert_eq!(
            prefix.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(
            matches!(PrefixLock::acquire(&prefix), Err(CoreError::PrefixLocked{path}) if path == prefix.join(PREFIX_LOCK_FILE))
        );
        let _other = PrefixLock::acquire(&tmp.path().join("other")).unwrap();
        drop(lock);
        let _again = PrefixLock::acquire(&prefix).unwrap();
    }
}
