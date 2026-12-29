//! Charts sourced from a Git repository subdirectory.
//!
//! `git` names the clone URL, `path` names the chart directory inside the
//! repository, and `version` selects the Git tag (an optional leading `v` is
//! ignored). Tags are listed with `git ls-remote` so `list --check` and
//! `update` work the same way as for Helm repos and OCI registries.

use std::path::{Component, Path};
use std::process::Command;

use crate::resolver::Latest;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("git command failed ({command}): {stderr}")]
    Command { command: String, stderr: String },
    #[error("git tag not found in {repo}: {version}")]
    TagNotFound { repo: String, version: String },
    #[error("invalid chart path in git repository: {0}")]
    BadPath(String),
    #[error("chart path '{path}' not found in {repo} at {tag}")]
    PathNotFound {
        repo: String,
        path: String,
        tag: String,
    },
    #[error("chart path '{path}' in {repo} at {tag} has no Chart.yaml")]
    NotAChart {
        repo: String,
        path: String,
        tag: String,
    },
}

fn git_output(command: &str, args: &[&std::ffi::OsStr]) -> Result<std::process::Output, Error> {
    let output = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(Error::Command {
            command: command.to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        })
    }
}

pub fn list_tags(repo: &str) -> Result<Vec<String>, Error> {
    let output = git_output(
        &format!("git ls-remote --tags --refs -- {repo}"),
        &[
            std::ffi::OsStr::new("ls-remote"),
            std::ffi::OsStr::new("--tags"),
            std::ffi::OsStr::new("--refs"),
            std::ffi::OsStr::new("--"),
            std::ffi::OsStr::new(repo),
        ],
    )?;
    Ok(parse_ls_remote_tags(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn parse_ls_remote_tags(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let (_, refname) = line.split_once('\t')?;
            let tag = refname.strip_prefix("refs/tags/")?;
            (!tag.ends_with("^{}")).then(|| tag.to_string())
        })
        .collect()
}

pub fn latest_version(repo: &str) -> Result<Latest, Error> {
    let tags = list_tags(repo)?;
    Ok(crate::resolver::pick_latest(
        tags.iter().map(String::as_str),
    ))
}

fn resolve_tag(repo: &str, version: &str) -> Result<String, Error> {
    let tags = list_tags(repo)?;
    let bare = version.trim_start_matches('v');
    tags.iter()
        .find(|tag| tag.as_str() == version)
        .or_else(|| tags.iter().find(|tag| tag.trim_start_matches('v') == bare))
        .cloned()
        .ok_or_else(|| Error::TagNotFound {
            repo: repo.to_string(),
            version: version.to_string(),
        })
}

pub fn copy_chart(
    repo: &str,
    chart_path: &str,
    version: &str,
    dest_parent: &Path,
    dir_name: &str,
) -> Result<(), Error> {
    if chart_path.trim().is_empty()
        || Path::new(chart_path).is_absolute()
        || Path::new(chart_path)
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(Error::BadPath(chart_path.to_string()));
    }

    let tag = resolve_tag(repo, version)?;
    let tmp = tempfile::tempdir()?;
    let repo_dir = tmp.path().join("repo");

    let clone_args = [
        String::from("clone"),
        String::from("--quiet"),
        String::from("--depth"),
        String::from("1"),
        String::from("--branch"),
        tag.clone(),
        String::from("--single-branch"),
        String::from("--"),
        repo.to_string(),
        repo_dir.to_string_lossy().into_owned(),
    ];
    let os_args: Vec<&std::ffi::OsStr> = clone_args.iter().map(std::ffi::OsStr::new).collect();
    git_output(
        &format!("git clone --depth 1 --branch {tag} {repo}"),
        &os_args,
    )?;

    let src = repo_dir.join(chart_path);
    if !src.is_dir() {
        return Err(Error::PathNotFound {
            repo: repo.to_string(),
            path: chart_path.to_string(),
            tag,
        });
    }
    if !src.join("Chart.yaml").is_file() {
        return Err(Error::NotAChart {
            repo: repo.to_string(),
            path: chart_path.to_string(),
            tag,
        });
    }

    copy_dir(&src, &dest_parent.join(dir_name))?;
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), Error> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let metadata = std::fs::metadata(entry.path())?;
        let target = dst.join(&name);
        if metadata.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ls_remote_tags() {
        let output = "\
f4615844617c7dd60233e5f867457dce206487af\trefs/tags/v0.1.23
3fcd7ce93d1c191db4d636bb11a7deb834e403e2\trefs/tags/v0.1.44
3fcd7ce93d1c191db4d636bb11a7deb834e403e2\trefs/tags/v0.1.44^{}
";
        assert_eq!(parse_ls_remote_tags(output), vec!["v0.1.23", "v0.1.44"]);
    }

    #[test]
    fn rejects_paths_that_escape_the_repository() {
        let tmp = tempfile::tempdir().unwrap();
        for bad in ["/abs", "../outside", "charts/../../outside", ""] {
            assert!(matches!(
                copy_chart("unused", bad, "v0.1.44", tmp.path(), "x"),
                Err(Error::BadPath(_))
            ));
        }
    }
}
