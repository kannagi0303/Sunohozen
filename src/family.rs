//! Rebuild only the chosen relationships, retaining unselected descendants.
use crate::library::{Group, Library, Member};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::Path,
};
use uuid::Uuid;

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
// One transaction for all pending rows. Only incoming links change.
pub(crate) enum Change<'a> {
    Add {
        parent: &'a str,
        members: Vec<(&'a str, bool, String)>,
    },
    Edit {
        uid: &'a str,
        language: bool,
        label: String,
    },
    Detach(&'a str),
}
pub(crate) fn save(root: &Path, snapshot: &Library, change: Change<'_>) -> Result<(), String> {
    let _lock = crate::paths::write_lock(root)?;
    let lib = Library::load(root).map_err(|_| "無法核對作品庫")?;
    if lib.groups != snapshot.groups || lib.warnings != 0 || snapshot.warnings != 0 {
        return Err("版本資料有異動或讀取警告，請重新開啟編輯".into());
    }
    let check = |id: &str| -> Result<(), String> {
        let key = |l: &Library| {
            l.songs
                .iter()
                .find(|s| s.uid == id && s.local())
                .map(|s| s.key())
        };
        if key(snapshot).is_none() || key(snapshot) != key(&lib) {
            return Err("部分作品已異動".into());
        }
        Ok(())
    };
    let mut groups = snapshot.groups.clone();
    match change {
        Change::Add { parent, members } => {
            check(parent)?;
            let mut used: HashSet<_> = snapshot
                .groups
                .iter()
                .flat_map(|g| g.members.iter().map(|m| m.uid.as_str()))
                .collect();
            if members.is_empty() {
                return Err("部分作品已異動".into());
            }
            for (uid, language, label) in members {
                check(uid)?;
                if !used.insert(uid) {
                    return Err("部分作品已異動".into());
                }
                attach(&mut groups, uid, parent, language, &label)?;
            }
        }
        Change::Edit {
            uid,
            language,
            label,
        } => {
            check(uid)?;
            let edge = groups
                .iter_mut()
                .flat_map(|g| &mut g.members)
                .find(|m| m.uid == uid)
                .ok_or("部分作品已異動")?;
            edge.label = checked_label(&label)?.to_owned();
            edge.kind = if language { "language" } else { "style" }.into();
        }
        Change::Detach(uid) => {
            check(uid)?;
            for group in &mut groups {
                group.members.retain(|m| m.uid != uid);
            }
        }
    }

    commit(root, &snapshot.groups, groups)
}

fn checked_label(label: &str) -> Result<&str, String> {
    let label = label.trim();
    if !(1..=80).contains(&label.chars().count()) {
        return Err("每個版本名稱請填寫 1 至 80 個字".into());
    }
    Ok(label)
}
fn attach(
    groups: &mut Vec<Group>,
    uid: &str,
    parent: &str,
    language: bool,
    label: &str,
) -> Result<(), String> {
    let label = checked_label(label)?;

    let idx = groups
        .iter()
        .position(|g| g.primary_uid == parent)
        .unwrap_or_else(|| {
            groups.push(Group {
                uid: Uuid::now_v7().to_string(),
                primary_uid: parent.to_owned(),
                ..Default::default()
            });
            groups.len() - 1
        });
    groups[idx].members.push(Member {
        uid: uid.to_owned(),
        kind: if language { "language" } else { "style" }.into(),
        label: label.into(),
        ..Default::default()
    });

    Ok(())
}
fn commit(root: &Path, original: &[Group], groups: Vec<Group>) -> Result<(), String> {
    if !valid(&groups) {
        return Err("版本關係形成循環，請重新選擇直接上層".into());
    }
    publish(&root.join(crate::paths::GROUPS), original, &groups)
        .map_err(|_| "家族保存失敗，請檢查 Data/Families 與 .history 內的原始快照".into())
}

fn publish(dir: &Path, old: &[Group], groups: &[Group]) -> std::io::Result<()> {
    use std::io::ErrorKind;
    // Add, Edit and Detach each touch just one direct parent, even for a subtree.
    let mut changes = groups
        .iter()
        .enumerate()
        .filter(|(n, g)| old.get(*n) != Some(*g));
    if groups.len() < old.len() {
        return Err(ErrorKind::InvalidData.into());
    }
    let Some((n, g)) = changes.next() else {
        return Ok(());
    };
    if changes.next().is_some() || Uuid::parse_str(&g.uid).is_err() {
        return Err(ErrorKind::InvalidData.into());
    }
    fs::create_dir_all(dir)?;
    let folder = dir.join(&g.uid);
    let bytes = serde_saphyr::to_string(g).map_err(std::io::Error::other)?;
    let Some(expected) = old.get(n) else {
        // Non-UUID staging folders remain invisible to the scanner after a crash.
        let staged = tempfile::tempdir_in(dir)?;
        let mut output = fs::File::create_new(staged.path().join("group.yaml"))?;
        output.write_all(bytes.as_bytes())?;
        output.sync_all()?;
        drop(output);
        if folder.try_exists()? {
            return Err(ErrorKind::AlreadyExists.into());
        }
        return fs::rename(staged.path(), folder);
    };
    let file = folder.join("group.yaml");
    if expected.uid != g.uid || folder.is_symlink() || file.is_symlink() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let original = fs::read(&file)?;
    if serde_saphyr::from_slice::<Group>(&original).ok().as_ref() != Some(expected) {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    staged.write_all(bytes.as_bytes())?;
    staged.as_file().sync_all()?;
    let history = dir.join(".history").join(Uuid::now_v7().to_string());
    fs::create_dir_all(&history)?;
    let mut snapshot = fs::File::create_new(history.join(&g.uid))?;
    snapshot.write_all(&original)?;
    snapshot.sync_all()?;
    if fs::read(&file)? != original {
        return Err(ErrorKind::InvalidData.into());
    }
    staged.persist(file)?;
    Ok(())
}
