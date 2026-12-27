//! Optional, content-addressed clean results. Never store paths or source text.
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
};

pub struct Cache {
    loaded: HashSet<[u8; 32]>,
    next: HashSet<[u8; 32]>,
    file: PathBuf,
    binary: [u8; 32],
}
impl Cache {
    pub fn open() -> io::Result<Self> {
        let dir = env::var_os("CHARTFMT_CACHE_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("XDG_CACHE_HOME")
                    .or_else(|| env::var_os("LOCALAPPDATA"))
                    .map(|v| PathBuf::from(v).join("chartfmt"))
            })
            .or_else(|| env::var_os("HOME").map(|v| PathBuf::from(v).join(".cache/chartfmt")))
            .ok_or_else(|| {
                io::Error::other("set CHARTFMT_CACHE_DIR to a private cache directory")
            })?;
        fs::create_dir_all(&dir)?;
        let file = dir.join("clean-v1");
        let loaded = match fs::read(&file) {
            Ok(b) if b.len() % 32 == 0 => b.as_chunks::<32>().0.iter().copied().collect(),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => HashSet::new(),
        };
        let mut exe = fs::File::open(env::current_exe()?)?;
        let mut binary = Sha256::new();
        let mut buf = [0; 8192];
        loop {
            let n = exe.read(&mut buf)?;
            if n == 0 {
                break;
            }
            binary.update(&buf[..n]);
        }
        Ok(Self {
            loaded,
            next: HashSet::new(),
            file,
            binary: binary.finalize().into(),
        })
    }
    pub fn lookup(
        &self,
        src: &str,
        settings: &chartfmt::Config,
        mode: (bool, bool),
        context: &[u8; 32],
    ) -> ([u8; 32], bool) {
        let mut hash = Sha256::new();
        hash.update(self.binary);
        hash.update(context);
        hash.update(format!("{settings:?}:{mode:?}:"));
        hash.update(src.as_bytes());
        let key = hash.finalize().into();
        (key, self.loaded.contains(&key))
    }
    pub fn remember(&mut self, key: [u8; 32]) {
        self.next.insert(key);
    }
    pub fn save(mut self) -> io::Result<()> {
        // Keep prior clean entries across disjoint invocations, up to ~3 MiB.
        if self.loaded.len() + self.next.len() <= 100_000 {
            self.next.extend(self.loaded.iter().copied());
        }
        if self.next == self.loaded {
            return Ok(());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(self.file.parent().unwrap())?;
        for key in self.next {
            tmp.write_all(&key)?;
        }
        tmp.persist(self.file)?;
        Ok(())
    }
}
