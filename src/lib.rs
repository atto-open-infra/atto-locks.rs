//! Linux local-filesystem reference authority for one protected u64.
//! Trusted, stable, absolute directory. Offload blocking I/O from actor workers.
#![forbid(unsafe_code)]
use io::ErrorKind::{InvalidData, InvalidInput, WouldBlock};
use std::{
    fs::{self, File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    resource: (u64, u64),
    epoch: u64,
    revision: u64,
    value: u64,
}

impl Snapshot {
    pub fn epoch(self) -> u64 {
        self.epoch
    }
    pub fn revision(self) -> u64 {
        self.revision
    }
    pub fn value(self) -> u64 {
        self.value
    }
}
pub struct Guard {
    dir: PathBuf,
    lock: File,
    current: Option<Snapshot>,
}

fn scope(file: &File) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata()?;
    Ok((m.dev(), m.ino()))
}
fn save(dir: &Path, lock: &File, s: Snapshot) -> io::Result<()> {
    let temp = dir.join("pending");
    let mut f = File::create(&temp)?;
    for n in [s.epoch, s.revision, s.value] {
        f.write_all(&n.to_le_bytes())?
    }
    f.sync_all()?;
    fs::rename(temp, dir.join("state"))?;
    lock.sync_all()
}

fn check(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() || dir.parent().is_none() {
        return Err(InvalidInput.into());
    }
    Ok(())
}

/// Provision once, before exposing the directory to contenders.
pub fn create(dir: &Path, initial: u64) -> io::Result<()> {
    check(dir)?;
    fs::create_dir(dir)?;
    let lock = File::open(dir)?;
    lock.lock()?;
    save(
        dir,
        &lock,
        Snapshot {
            resource: scope(&lock)?,
            epoch: 0,
            revision: 0,
            value: initial,
        },
    )?;
    File::open(dir.parent().ok_or(InvalidInput)?)?.sync_all()
}

/// Contention returns WouldBlock. Disk operations themselves may block.
pub fn try_acquire(dir: &Path) -> io::Result<Guard> {
    check(dir)?;
    let lock = File::open(dir)?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => io::Error::from(WouldBlock),
        TryLockError::Error(err) => err,
    })?;
    let state = File::open(dir.join("state"))?;
    if state.metadata()?.len() != 24 {
        return Err(InvalidData.into());
    }
    use io::Read;
    let mut state = state;
    let mut read = || -> io::Result<u64> {
        let mut b = [0; 8];
        state.read_exact(&mut b)?;
        Ok(u64::from_le_bytes(b))
    };
    let s = Snapshot {
        resource: scope(&lock)?,
        epoch: read()?.checked_add(1).ok_or(InvalidData)?,
        revision: read()?,
        value: read()?,
    };
    save(dir, &lock, s)?;
    Ok(Guard {
        dir: dir.into(),
        lock,
        current: Some(s),
    })
}

impl Guard {
    pub fn snapshot(&self) -> io::Result<Snapshot> {
        self.current
            .ok_or_else(|| io::Error::other("ambiguous write: reopen"))
    }

    /// Expected snapshot must originate from this resource. Check and publish
    /// under one lock. Poison the guard on any ambiguous storage failure.
    pub fn publish(&mut self, expected: Snapshot, value: u64) -> io::Result<Snapshot> {
        let mut next = self.snapshot()?;
        if expected != next {
            return Err(InvalidInput.into());
        }
        next.revision = next.revision.checked_add(1).ok_or(InvalidData)?;
        next.value = value;
        self.current = None;
        save(&self.dir, &self.lock, next)?;
        self.current = Some(next);
        Ok(next)
    }

    pub fn release(self) -> io::Result<()> {
        self.lock.unlock()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    #[test]
    #[ignore = "child process only"]
    fn holder() {
        let Some(path) = std::env::var_os("ATTO_TEST_LOCK_DIR") else {
            return;
        };
        let mut g = try_acquire(Path::new(&path)).unwrap();
        g.publish(g.snapshot().unwrap(), 77).unwrap();
        println!("HELD");
        io::stdout().flush().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    #[test]
    fn process_death() {
        let dir = std::env::temp_dir().join(format!("atto-lock-{}", std::process::id()));
        create(&dir, 0).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "tests::holder", "--nocapture"])
            .env("ATTO_TEST_LOCK_DIR", &dir)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        assert!(
            BufReader::new(child.stdout.take().unwrap())
                .lines()
                .any(|l| l.unwrap().contains("HELD"))
        );
        assert!(matches!(try_acquire(&dir),Err(e) if e.kind()==WouldBlock));
        child.kill().unwrap();
        child.wait().unwrap();
        let mut g = try_acquire(&dir).unwrap();
        let s = g.snapshot().unwrap();
        assert_eq!(
            s,
            Snapshot {
                resource: s.resource,
                epoch: 2,
                revision: 1,
                value: 77
            }
        );
        assert!(g.publish(Snapshot { epoch: 1, ..s }, 9).is_err());
        g.publish(s, 8).unwrap();
        assert!(g.publish(s, 9).is_err());
        g.release().unwrap();
        let next = try_acquire(&dir).unwrap();
        assert_eq!(next.snapshot().unwrap().value, 8);
        drop(next);
        fs::write(dir.join("state"), [0; 2]).unwrap();
        assert!(try_acquire(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn cross_resource_and_failed_publication() {
        let root = std::env::temp_dir().join(format!("atto-scope-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let a = root.join("a");
        let b = root.join("b");
        create(&a, 1).unwrap();
        create(&b, 1).unwrap();
        let mut first = try_acquire(&a).unwrap();
        let second = try_acquire(&b).unwrap();
        assert!(first.publish(second.snapshot().unwrap(), 99).is_err());
        fs::create_dir(a.join("pending")).unwrap();
        assert!(first.publish(first.snapshot().unwrap(), 99).is_err());
        assert!(first.snapshot().is_err());
        drop((first, second));
        fs::remove_dir(a.join("pending")).unwrap();
        assert_eq!(try_acquire(&a).unwrap().snapshot().unwrap().value(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
