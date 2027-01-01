//! The files the server downloaded, kept on its disk by link
//! (`frames/cache/` beside the world), so a restart or a second display
//! of the same link doesn't download them again. The cache stays under a
//! size: past it, the files used longest ago go first.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::SystemTime;

pub struct Cache {
    dir: PathBuf,
    max_bytes: u64,
    /// The links loading now.
    loading: Mutex<HashSet<u64>>,
    loaded: Condvar,
}

/// A link held by one thread ([`Cache::alone`]), until this is dropped.
pub struct Alone<'a> {
    cache: &'a Cache,
    link: u64,
}

impl Drop for Alone<'_> {
    fn drop(&mut self) {
        self.cache.loading.lock().unwrap().remove(&self.link);
        self.cache.loaded.notify_all();
    }
}

/// A 64-bit FNV-1a hash: a stable name for a link.
pub fn hash(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl Cache {
    pub fn new(dir: PathBuf, max_bytes: u64) -> Cache {
        Cache {
            dir,
            max_bytes,
            loading: Mutex::default(),
            loaded: Condvar::new(),
        }
    }

    /// Waits until no other thread loads `url`: two displays given the same
    /// link download it once, the second finds the first's file.
    pub fn alone(&self, url: &str) -> Alone<'_> {
        let link = hash(url);
        let mut loading = self.loading.lock().unwrap();
        while !loading.insert(link) {
            loading = self.loaded.wait(loading).unwrap();
        }
        Alone { cache: self, link }
    }

    fn name(url: &str) -> String {
        format!("{:016x}", hash(url))
    }

    /// The file kept for `url`, if any; it counts as used now.
    pub fn get(&self, url: &str) -> Option<PathBuf> {
        let path = self.dir.join(format!("{}.bin", Cache::name(url)));
        if !path.is_file() {
            return None;
        }
        if let Ok(file) = fs::File::options().append(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        Some(path)
    }

    /// Where to download `url` before keeping it.
    pub fn partial(&self, url: &str) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        Ok(self.dir.join(format!("{}.part", Cache::name(url))))
    }

    /// Keeps the download at `partial` for `url`, then makes room.
    pub fn keep(&self, partial: &Path, url: &str) -> io::Result<PathBuf> {
        let path = self.dir.join(format!("{}.bin", Cache::name(url)));
        fs::rename(partial, &path)?;
        self.trim(Some(&path));
        Ok(path)
    }

    /// Forgets `url`'s file: it is downloaded again next time.
    pub fn forget(&self, url: &str) {
        let _ = fs::remove_file(self.dir.join(format!("{}.bin", Cache::name(url))));
    }

    /// Removes the files used longest ago until the cache is under its
    /// size again, `keep` last of all.
    pub fn trim(&self, keep: Option<&Path>) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "bin"))
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), e.path()))
            })
            .collect();
        files.sort_by_key(|(at, _, path)| (Some(path.as_path()) == keep, *at));
        let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
        for (_, len, path) in files {
            if total <= self.max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn links_have_stable_names() {
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(hash("https://a.example/1"), hash("https://a.example/2"));
    }

    #[test]
    fn two_displays_of_a_link_download_it_once() {
        let dir = std::env::temp_dir().join(format!("frames-once-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = Cache::new(dir.clone(), 1000);
        let load = &|url: &str| {
            let _alone = cache.alone(url);
            if cache.get(url).is_some() {
                return 0;
            }
            let part = cache.partial(url).unwrap();
            fs::write(&part, url).unwrap();
            std::thread::sleep(Duration::from_millis(50));
            cache.keep(&part, url).unwrap();
            1
        };
        let downloads: i32 = std::thread::scope(|s| {
            let all = ["a", "a", "b", "a"].map(|url| s.spawn(move || load(url)));
            all.into_iter().map(|t| t.join().unwrap()).sum()
        });
        assert_eq!(downloads, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_oldest_files_go_past_the_size() {
        let dir = std::env::temp_dir().join(format!("frames-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = Cache::new(dir.clone(), 250);
        let put = |url: &str, age: u64| {
            let part = cache.partial(url).unwrap();
            fs::write(&part, [0u8; 100]).unwrap();
            let path = cache.keep(&part, url).unwrap();
            let file = fs::File::options().append(true).open(&path).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        };
        put("old", 300);
        put("used", 200);
        assert!(cache.get("old").is_some() && cache.get("used").is_some());
        // Both were just used; "old" again, more recently than "used".
        let file = fs::File::options()
            .append(true)
            .open(cache.get("used").unwrap())
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(100))
            .unwrap();
        put("new", 0);
        // 300 bytes for 250: the one used longest ago goes, the new stays.
        assert!(cache.get("new").is_some());
        assert!(cache.get("used").is_none());
        assert!(cache.get("old").is_some());
        cache.forget("old");
        assert!(cache.get("old").is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
