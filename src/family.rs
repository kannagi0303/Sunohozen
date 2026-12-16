//! Rebuild only the chosen relationships, retaining unselected descendants.
use crate::library::{Group, Library, Member};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::Path,
};
use uuid::Uuid;

#[derive(Default)]
pub struct Editor {
    pub primary: String,
    pub entries: Vec<Entry>,
    pub choosing: Option<usize>,
    original: Vec<Group>,
}
pub struct Entry {
    pub key: String,
    uid: String,
    pub label: String,
    pub language: bool,
    pub parent: usize,
}
fn valid(groups: &[Group]) -> bool {
    let mut edges = HashMap::new();
    for group in groups {
        for m in &group.members {
            if edges
                .insert(m.uid.as_str(), group.primary_uid.as_str())
                .is_some()
            {
                return false;
            }
        }
    }
    for &start in edges.keys() {
        let mut seen = HashSet::new();
        let mut node = start;
        while let Some(&next) = edges.get(node) {
            if !seen.insert(node) {
                return false;
            }
            node = next;
        }
    }
    true
}
impl Editor {
    pub fn new(lib: &Library, selected: &HashSet<String>) -> Result<Self, String> {
        let mut entries = vec![];
        for &(i, _) in lib.families.iter().flatten() {
            let song = &lib.songs[i];
            let key = song.key();
            if !selected.contains(&key) {
                continue;
            }
            if !song.local() {
                return Err("請先備份雲端作品再編輯版本關係".into());
            }
            entries.push(Entry {
                key,
                uid: song.uid.clone(),
                label: String::new(),
                language: true,
                parent: 0,
            });
        }
        if entries.len() < 2 || entries.len() != selected.len() {
            return Err("請選取至少兩首本機作品".into());
        }
        let index: HashMap<_, _> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.uid.clone(), i))
            .collect();
        for group in &lib.groups {
            for member in &group.members {
                if let Some(&child) = index.get(&member.uid) {
                    let e = &mut entries[child];
                    e.label = member.label.clone();
                    e.language = member.kind == "language";
                    e.parent = index.get(&group.primary_uid).copied().unwrap_or(0);
                }
            }
        }
        Ok(Self {
            primary: entries[0].key.clone(),
            entries,
            original: lib.groups.clone(),
            choosing: None,
        })
    }
    pub fn root(&self) -> usize {
        self.entries
            .iter()
            .position(|e| e.key == self.primary)
            .unwrap_or(0)
    }
    pub fn reroot(&mut self, i: usize) {
        let old = self.root();
        if i == old {
            return;
        }
        self.entries[old].parent = i;
        self.entries[i].parent = i;
        self.primary = self.entries[i].key.clone();
        self.choosing = None;
    }
    pub fn tree(&self) -> Result<Vec<(usize, usize)>, String> {
        let mut tree = vec![];
        let mut stack = vec![(self.root(), 0)];
        while let Some((node, depth)) = stack.pop() {
            tree.push((node, depth));
            for (n, e) in self.entries.iter().enumerate().rev() {
                if n != self.root() && e.parent == node {
                    stack.push((n, depth + 1))
                }
            }
        }
        if tree.len() != self.entries.len() {
            return Err("版本關係形成循環或未連回根作品".into());
        }
        Ok(tree)
    }
    pub fn save(&self, root: &Path) -> Result<(), String> {
        self.tree()?;
        let _lock = crate::paths::write_lock(root)?;
        let lib = Library::load(root).map_err(|_| "無法核對作品庫")?;
        if lib.groups != self.original || lib.warnings != 0 {
            return Err("版本資料有異動或讀取警告，請重新開啟編輯".into());
        }
        let mut groups = lib.groups.clone();
        let selected: HashSet<_> = self.entries.iter().map(|e| e.uid.as_str()).collect();
        if selected.len() != self.entries.len()
            || selected.len() < 2
            || self
                .entries
                .iter()
                .any(|e| !lib.songs.iter().any(|s| s.uid == e.uid && s.key() == e.key))
        {
            return Err("部分作品已異動".into());
        }
        for g in &mut groups {
            g.members.retain(|m| !selected.contains(m.uid.as_str()))
        }
        for (i, e) in self.entries.iter().enumerate() {
            if i == self.root() {
                continue;
            }
            let label = e.label.trim();
            if !(1..=80).contains(&label.chars().count()) {
                return Err("每個版本名稱請填寫 1 至 80 個字".into());
            }
            let parent = &self.entries[e.parent].uid;
            let idx = groups
                .iter()
                .position(|g| &g.primary_uid == parent)
                .unwrap_or_else(|| {
                    groups.push(Group {
                        uid: Uuid::now_v7().to_string(),
                        primary_uid: parent.clone(),
                        ..Default::default()
                    });
                    groups.len() - 1
                });
            let old = self
                .original
                .iter()
                .flat_map(|g| &g.members)
                .find(|m| m.uid == e.uid)
                .cloned()
                .unwrap_or_default();
            groups[idx].members.push(Member {
                uid: e.uid.clone(),
                kind: if e.language { "language" } else { "style" }.into(),
                label: label.into(),
                ..old
            });
        }
        if !valid(&groups) {
            return Err("版本關係形成循環，請重新選擇直接上層".into());
        }
        publish(&root.join(crate::paths::GROUPS), &self.original, &groups)
            .map_err(|_| "家族保存失敗，請檢查 Data/Families 與 .history 內的原始快照".into())
    }
}
fn publish(dir: &Path, old: &[Group], groups: &[Group]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let history = dir.join(".history").join(Uuid::now_v7().to_string());
    let mut pending = vec![];
    for (n, g) in groups.iter().enumerate() {
        if old.get(n) == Some(g) {
            continue;
        }
        let folder = dir.join(&g.uid);
        let file = folder.join("group.yaml");
        if folder.is_symlink() || file.is_symlink() {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let previous = if let Some(expected) = old.get(n) {
            let bytes = fs::read(&file)?;
            if serde_saphyr::from_slice::<Group>(&bytes).ok().as_ref() != Some(expected) {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            Some(bytes)
        } else {
            None
        };
        let mut staged = tempfile::NamedTempFile::new_in(dir)?;
        staged.write_all(
            serde_saphyr::to_string(g)
                .map_err(std::io::Error::other)?
                .as_bytes(),
        )?;
        staged.as_file().sync_all()?;
        pending.push((folder, file, previous, staged));
    }
    if pending.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&history)?;
    let mut done = Vec::new();
    for (folder, file, previous, stage) in pending {
        let backup = history.join(folder.file_name().unwrap());
        let write = || -> std::io::Result<()> {
            if let Some(original) = previous {
                if fs::read(&file)? != original {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                fs::write(&backup, original)?;
                stage.persist(&file)?;
            } else {
                fs::create_dir(&folder)?;
                if let Err(e) = stage.persist_noclobber(&file) {
                    let _ = fs::rename(&folder, &backup);
                    return Err(e.error);
                }
            }
            Ok(())
        };
        if let Err(e) = write() {
            for (prior, path, archive) in done.into_iter().rev() {
                if prior {
                    let _ = fs::copy(archive, path);
                } else if let Some(parent) = Path::new(&path).parent() {
                    let _ = fs::rename(parent, archive);
                }
            }
            return Err(e);
        }
        done.push((backup.exists(), file, backup));
    }
    Ok(())
}
