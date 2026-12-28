//! The safety copies in a data folder: listing and deleting them. Neither needs
//! the lock: a server never changes a finished copy.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use crate::advice;
use crate::storage::{BESIDE, SAFETY_COPIES};

const END: &str = ".sqlite";

/// The end of the name of a copy of damaged data, which has files beside it.
const DAMAGED: &str = "-damaged.sqlite";

pub struct Copy {
    pub name: String,
    /// In bytes, with the files that belong to the copy.
    pub size: u64,
}

/// The copies in the data folder, newest first.
pub fn list(folder: &Path) -> Result<Vec<Copy>> {
    let cannot = || {
        format!(
            "Could not read the data folder {}. Check its path and permissions.",
            folder.display()
        )
    };
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => bail!(
            "There is no data folder at {}. Check --data or RITOURNELLE_DATA.",
            folder.display()
        ),
        entries => entries.with_context(cannot)?,
    };
    let mut sizes = BTreeMap::new();
    for entry in entries {
        let entry = entry.with_context(cannot)?;
        // The type of a link is not that of what it leads to.
        if !entry.file_type().with_context(cannot)?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(copy) = name.to_str().and_then(copy_of) else {
            continue;
        };
        // A link or a folder with the name of a copy, beside which there are
        // files, is not one.
        let path = folder.join(copy);
        if path.symlink_metadata().is_ok_and(|found| !found.is_file()) {
            continue;
        }
        *sizes.entry(copy.to_owned()).or_insert(0) += entry.metadata().with_context(cannot)?.len();
    }
    let mut copies: Vec<Copy> = sizes
        .into_iter()
        .map(|(name, size)| Copy { name, size })
        .collect();
    copies.sort_by_key(|copy| std::cmp::Reverse(date(&copy.name)));
    Ok(copies)
}

/// The name of the copy that a file is, or belongs to. A damaged database that
/// was gone left only files beside it, which still count as a copy.
fn copy_of(file: &str) -> Option<&str> {
    let name = BESIDE
        .iter()
        .find_map(|end| file.strip_suffix(end))
        .filter(|name| name.ends_with(DAMAGED))
        .unwrap_or(file);
    let ours = SAFETY_COPIES.iter().any(|start| name.starts_with(start))
        && name.ends_with(END)
        // A separator of another system would make it a path there.
        && !name.contains(['/', '\\']);
    ours.then_some(name)
}

/// Deletes the named copies, or nothing when one name is not that of a copy.
pub fn delete(folder: &Path, names: &[String]) -> Result<()> {
    delete_with(folder, names, |file| fs::remove_file(file))
}

/// The way to remove is a parameter so that tests can make it fail.
fn delete_with(folder: &Path, names: &[String], remove: fn(&Path) -> io::Result<()>) -> Result<()> {
    let copies: BTreeSet<String> = list(folder)?.into_iter().map(|copy| copy.name).collect();
    // All names first. Only what the folder lists can pass, so no name leads
    // anywhere else.
    if let Some(wrong) = names.iter().find(|name| !copies.contains(*name)) {
        return Err(anyhow!(
            "Nothing was deleted: \"{wrong}\" is not a safety copy in {}. Only copies can be \
             deleted, by their whole names, which start with {} and end with {END}. List them \
             with `{}`.",
            folder.display(),
            SAFETY_COPIES.join(" or "),
            advice::copies(advice::installation())
        ));
    }
    let mut deleted: Vec<&str> = Vec::new();
    for name in names {
        if deleted.contains(&name.as_str()) {
            continue;
        }
        remove_copy(folder, name, remove).with_context(|| {
            let before = if deleted.is_empty() {
                String::new()
            } else {
                format!(" Already deleted: {}.", deleted.join(", "))
            };
            format!(
                "Could not delete {name}. Check the permissions of {}, then try again.{before}",
                folder.display()
            )
        })?;
        eprintln!("Deleted {name}.");
        deleted.push(name);
    }
    Ok(())
}

/// The copy itself last, so that it stays listed when a file cannot be removed.
fn remove_copy(folder: &Path, name: &str, remove: fn(&Path) -> io::Result<()>) -> io::Result<()> {
    let beside: &[&str] = if name.ends_with(DAMAGED) {
        &BESIDE
    } else {
        &[]
    };
    for end in beside.iter().chain(&[""]) {
        let file = folder.join(format!("{name}{end}"));
        if file.symlink_metadata().is_ok_and(|found| found.is_file()) {
            remove(&file)?;
        }
    }
    Ok(())
}

/// A size in the unit that keeps it short.
pub fn readable(size: u64) -> String {
    // Each unit ends where its number would be written as 1000.
    match size {
        0..1_000 => format!("{size} bytes"),
        1_000..999_500 => format!("{} KB", (size + 500) / 1_000),
        999_500..999_950_000 => format!("{:.1} MB", size as f64 / 1e6),
        _ => format!("{:.1} GB", size as f64 / 1e9),
    }
}

/// When a copy was made, from its name, such as `2026-12-28 06:23 UTC`.
pub fn date(name: &str) -> Option<String> {
    let stem = name
        .strip_suffix(DAMAGED)
        .or_else(|| name.strip_suffix(END))?;
    // As `safety_copy_path` writes it: 20261228T062351.297Z.
    let (_, time) = stem.rsplit_once('-')?;
    let digits = |from, to| {
        time.get(from..to)
            .filter(|part: &&str| part.bytes().all(|byte| byte.is_ascii_digit()))
    };
    if time.len() != 20 || time.get(8..9) != Some("T") || time.get(19..) != Some("Z") {
        return None;
    }
    Some(format!(
        "{}-{}-{} {}:{} UTC",
        digits(0, 4)?,
        digits(4, 6)?,
        digits(6, 8)?,
        digits(9, 11)?,
        digits(11, 13)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_deletion_says_what_is_already_gone_and_keeps_the_copy_listed() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let first = "before-upgrade-1-20261227T101500.000Z.sqlite";
        let second = "before-restore-20261226T080000.000Z-damaged.sqlite";
        let wal = format!("{second}-wal");
        for name in [first, second, &wal] {
            fs::write(folder.join(name), "data").unwrap();
        }

        let error = delete_with(folder, &[first.into(), second.into()], |file| {
            if file.to_string_lossy().ends_with("-wal") {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                fs::remove_file(file)
            }
        })
        .unwrap_err();

        let message = format!("{error:#}");
        assert!(
            message.contains(&format!("Could not delete {second}")),
            "{message}"
        );
        assert!(
            message.contains(&format!("Already deleted: {first}.")),
            "{message}"
        );
        // The file beside it goes first, so the copy is still there to see.
        assert!(folder.join(second).exists());
        assert!(!folder.join(first).exists());
    }

    #[test]
    fn dates_and_sizes_are_written_for_people() {
        for (size, written) in [
            (0, "0 bytes"),
            (999, "999 bytes"),
            (8192, "8 KB"),
            (999_999, "1.0 MB"),
            (2_500_000, "2.5 MB"),
            (3_200_000_000, "3.2 GB"),
        ] {
            assert_eq!(readable(size), written);
        }
        assert_eq!(
            date("before-restore-20261228T062351.297Z-damaged.sqlite").as_deref(),
            Some("2026-12-28 06:23 UTC")
        );
        // A copy that someone renamed.
        assert_eq!(date("before-restore-mine.sqlite"), None);
    }
}
