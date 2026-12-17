use anyhow::{Context, Result, bail, ensure};
use git2::{BranchType, DiffOptions, Repository, RepositoryOpenFlags};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

pub const MAX: u64 = 1_048_576;

pub fn project(home: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.is_empty()
            && name.len() <= 100
            && !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "-_. ".contains(c)),
        "Invalid project name"
    );
    Ok(home.join("projects").join(name))
}

pub fn resolve(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(!name.is_empty() && name.len() < 2048, "Invalid path");
    let mut dest = root.to_owned();
    for component in Path::new(name).components() {
        let Component::Normal(s) = component else {
            bail!("Outside project")
        };
        ensure!(
            s != ".git" && !s.to_string_lossy().contains(['\\', '\0']),
            "Reserved path"
        );
        dest.push(s);
        match dest.symlink_metadata() {
            Ok(m) => ensure!(!m.is_symlink(), "Symbolic link blocked"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(dest)
}

pub fn read(root: &Path, name: &str) -> Result<String> {
    let path = resolve(root, name)?;
    ensure!(path.is_file(), "File not found");
    let mut data = String::new();
    fs::File::open(path)?
        .take(MAX + 1)
        .read_to_string(&mut data)?;
    ensure!(data.len() <= MAX as usize, "File exceeds 1 MiB");
    Ok(data)
}

pub fn write(root: &Path, name: &str, data: &str) -> Result<()> {
    ensure!(data.len() <= MAX as usize, "File exceeds 1 MiB");
    let path = resolve(root, name)?;
    let dir = path.parent().context("No parent")?;
    fs::create_dir_all(dir)?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(data.as_bytes())?;
    if let Ok(meta) = path.metadata() {
        f.as_file().set_permissions(meta.permissions())?;
    }
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}

pub fn list(root: &Path, query: &str) -> Result<Vec<Value>> {
    let mut hits = vec![];
    let walk = ignore::WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .git_global(false)
        .require_git(false)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some(".git" | "node_modules" | "target" | ".gradle")
            )
        })
        .build();
    for entry in walk
        .flatten()
        .take(30000)
        .filter(|e| e.file_type().is_some_and(|f| f.is_file()))
    {
        let name = entry.path().strip_prefix(root)?.to_string_lossy();
        if query.is_empty() {
            hits.push(json!({"path":name}));
        } else if let Ok(data) = read(root, &name) {
            for (line, text) in data
                .lines()
                .enumerate()
                .filter(|(_, s)| s.contains(query))
                .take(25)
            {
                hits.push(json!({"path":name,"line":line+1,"text":text.chars().take(200).collect::<String>()}));
            }
        }
        if hits.len() >= if query.is_empty() { 4000 } else { 200 } {
            break;
        }
    }
    hits.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(hits)
}

fn repo(root: &Path) -> Result<Repository> {
    Repository::open_ext(
        root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .context("No Git repository")
}

pub fn clone_repo(url: &str, root: &Path) -> Result<()> {
    let u = reqwest::Url::parse(url)?;
    ensure!(
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        "Use a public HTTPS Git URL"
    );
    ensure!(!root.exists(), "Already exists");
    let dir = tempfile::tempdir_in(root.parent().context("No parent")?)?;
    git2::build::RepoBuilder::new()
        .clone(url, dir.path())
        .map_err(|_| anyhow::anyhow!("Git clone failed"))?;
    fs::rename(dir.path(), root)?;
    Ok(())
}

pub fn branch(root: &Path, name: &str, new: bool) -> Result<()> {
    let r = repo(root)?;
    ensure!(
        r.statuses(None)?.is_empty(),
        "Save or commit changes before switching"
    );
    let branch = if new {
        r.branch(name, &r.head()?.peel_to_commit()?, false)?
    } else {
        r.find_branch(name, BranchType::Local)?
    };
    let reference = branch.get();
    r.checkout_tree(
        reference.peel_to_commit()?.as_object(),
        Some(git2::build::CheckoutBuilder::new().safe()),
    )?;
    r.set_head(reference.name().context("Invalid branch")?)?;
    Ok(())
}

pub fn commit(root: &Path, msg: &str, author: &str, email: &str) -> Result<()> {
    ensure!(!msg.trim().is_empty(), "Missing commit message");
    let r = repo(root)?;
    let sig = git2::Signature::now(author, email)?;
    let mut index = r.index()?;
    index.add_all(["*"], git2::IndexAddOption::DEFAULT, None)?;
    index.update_all(["*"], None)?;
    index.write()?;
    let tree = r.find_tree(index.write_tree()?)?;
    let parent = r.head().ok().and_then(|h| h.peel_to_commit().ok());
    r.commit(
        Some("HEAD"),
        &sig,
        &sig,
        msg,
        &tree,
        &parent.iter().collect::<Vec<_>>(),
    )?;
    Ok(())
}

pub fn git(root: &Path) -> Result<Value> {
    let r = repo(root)?;
    let head = r.head().ok();
    let tree = head.as_ref().and_then(|h| h.peel_to_tree().ok());
    let mut options = DiffOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true)
        .max_size(MAX as i64);
    let diff = r.diff_tree_to_workdir_with_index(tree.as_ref(), Some(&mut options))?;
    let mut patch = String::new();
    let result = diff.print(git2::DiffFormat::Patch, |_, _, line| {
        if patch.len() > 512 * 1024 {
            return false;
        }
        if matches!(line.origin(), '+' | '-' | ' ') {
            patch.push(line.origin())
        }
        patch.push_str(&String::from_utf8_lossy(line.content()));
        true
    });
    if patch.len() > 512 * 1024 {
        patch.push_str("\n… [truncated]")
    } else {
        result?
    }
    let branches: Vec<_> = r
        .branches(Some(BranchType::Local))?
        .flatten()
        .filter_map(|(b, _)| b.name().ok().flatten().map(String::from))
        .collect();
    Ok(json!({"branch":head.as_ref().and_then(|h|h.shorthand()),"branches":branches,"diff":patch}))
}

// No interpreter, environment expansion, subprocesses or shell redirections.
pub fn terminal(root: &Path, cmd: &str) -> Result<String> {
    let cmd = cmd.trim();
    if let Some(path) = cmd.strip_prefix("cat ") {
        return read(root, path);
    }
    if let Some(query) = cmd.strip_prefix("grep ") {
        return Ok(serde_json::to_string_pretty(&list(root, query)?)?);
    }
    match cmd {
        "pwd" => Ok("/".into()),
        "ls" | "find" => Ok(list(root, "")?
            .iter()
            .filter_map(|e| e["path"].as_str())
            .collect::<Vec<_>>()
            .join("\n")),
        "git diff" => Ok(git(root)?["diff"].as_str().unwrap_or_default().to_owned()),
        "git branch" => Ok(git(root)?["branches"].to_string()),
        "git status" => Ok(repo(root)?
            .statuses(None)?
            .iter()
            .map(|s| format!("{:?} {}", s.status(), s.path().unwrap_or("?")))
            .collect::<Vec<_>>()
            .join("\n")),
        "help" => Ok(
            "pwd · ls · find · cat <path> · grep <text> · git status · git branch · git diff"
                .into(),
        ),
        _ => bail!("Command blocked. Try help."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confinement() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        std::os::unix::fs::symlink("/etc", root.join("link"))?;
        for path in ["../a", "/a", "a/../b", ".git/config", "link/passwd"] {
            assert!(resolve(root, path).is_err())
        }
        assert!(terminal(root, "ls; id").is_err());
        write(root, "src/test.rs", "hello")?;
        assert_eq!(list(root, "hello")?[0]["line"], 1);
        Ok(())
    }
    #[test]
    fn local_git() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let p = temp.path();
        Repository::init(p)?;
        write(p, "a", "first")?;
        commit(p, "start", "Dev", "a@b.test")?;
        branch(p, "change", true)?;
        write(p, "a", "second")?;
        assert!(git(p)?["diff"].as_str().unwrap().contains("+second"));
        assert!(branch(p, "another", true).is_err());
        Ok(())
    }
}
