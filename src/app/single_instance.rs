use anyhow::{Context, Result};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

pub struct InstanceGuard {
    #[allow(dead_code)]
    lock: fs2::FileExtGuard,
}

mod fs2 {
    use std::fs::File;

    pub struct FileExtGuard {
        file: File,
    }

    impl FileExtGuard {
        pub fn try_lock(file: File) -> std::io::Result<Self> {
            use std::os::fd::AsRawFd;
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self { file })
        }
    }

    impl Drop for FileExtGuard {
        fn drop(&mut self) {
            use std::os::fd::AsRawFd;
            unsafe {
                libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }
}

pub fn acquire(lock_path: &Path) -> Result<InstanceGuard> {
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(lock_path)
        .with_context(|| format!("open lock file {}", lock_path.display()))?;

    let lock = fs2::FileExtGuard::try_lock(file.try_clone()?)
        .with_context(|| format!("lock already held: {}", lock_path.display()))?;

    writeln!(file, "{}", std::process::id()).context("write pid")?;
    Ok(InstanceGuard { lock })
}
