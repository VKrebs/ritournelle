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
    /// The names of its files. A copy of damaged data can be several, and none
    /// of them need have the copy's own name.
    pub files: Vec<String>,
}

/// The copies in the data folder, newest first.
pub fn list(folder: &Path) -> Result<Vec<Copy>> {
    list_with(folder, |file| fs::symlink_metadata(file))
}

/// The way to look at a file is a parameter so that tests can delete it first.
/// It gets the path: on Windows, `DirEntry::metadata` answers from the listing
/// of the folder, also for a file that is gone since.
fn list_with(folder: &Path, look: fn(&Path) -> io::Result<fs::Metadata>) -> Result<Vec<Copy>> {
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
    let mut found = BTreeMap::new();
    for entry in entries {
        let entry = entry.with_context(cannot)?;
        let name = entry.file_name();
        let Some(file) = name.to_str() else {
            continue;
        };
        let Some(copy) = copy_of(file) else {
            continue;
        };
        // The type of a link is not that of what it leads to.
        let metadata = match look(&entry.path()) {
            // Deleted since the folder was read.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            metadata => metadata.with_context(cannot)?,
        };
        if !metadata.is_file() {
            continue;
        }
        // A link or a folder with the name of a copy, beside which there are
        // files, is not one.
        let path = folder.join(copy);
        if path.symlink_metadata().is_ok_and(|found| !found.is_file()) {
            continue;
        }
        let (size, files) = found.entry(copy.to_owned()).or_insert((0, Vec::new()));
        *size += metadata.len();
        files.push(file.to_owned());
    }
    let mut copies: Vec<Copy> = found
        .into_iter()
        .map(|(name, (size, mut files))| {
            // The copy's own name first, then what is beside it.
            files.sort();
            Copy { name, size, files }
        })
        .collect();
    // By the whole time, which is finer than what is shown.
    copies.sort_by(|one, other| time(&other.name).cmp(&time(&one.name)));
    Ok(copies)
}

/// The name of the copy that a file is, or belongs to. A damaged database that
/// was gone left only files beside it, which still count as a copy.
pub fn copy_of(file: &str) -> Option<&str> {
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
        let mut gone = Vec::new();
        remove_copy(folder, name, remove, &mut gone).with_context(|| {
            let part = if gone.is_empty() {
                String::new()
            } else {
                format!(" Of its files, these are deleted: {}.", gone.join(", "))
            };
            let before = if deleted.is_empty() {
                String::new()
            } else {
                format!(" Already deleted: {}.", deleted.join(", "))
            };
            format!(
                "Could not delete {name}. Check the permissions of {}, then try again.{part}{before}",
                folder.display()
            )
        })?;
        eprintln!("Deleted {name}.");
        deleted.push(name);
    }
    Ok(())
}

/// The copy itself last, so that it stays listed when a file cannot be removed.
/// Adds each file that is removed to `gone`.
fn remove_copy(
    folder: &Path,
    name: &str,
    remove: fn(&Path) -> io::Result<()>,
    gone: &mut Vec<String>,
) -> io::Result<()> {
    let beside: &[&str] = if name.ends_with(DAMAGED) {
        &BESIDE
    } else {
        &[]
    };
    for end in beside.iter().chain(&[""]) {
        let file = format!("{name}{end}");
        let path = folder.join(&file);
        if path.symlink_metadata().is_ok_and(|found| found.is_file()) {
            remove(&path)?;
            gone.push(file);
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

/// Whether a copy is of damaged data.
pub fn is_damaged(name: &str) -> bool {
    name.ends_with(DAMAGED)
}

/// When a copy was made, from its name, as `safety_copy_path` writes it:
/// `20261228T062351.297Z`. Such texts sort by the time.
fn time(name: &str) -> Option<&str> {
    let stem = name
        .strip_suffix(DAMAGED)
        .or_else(|| name.strip_suffix(END))?;
    let (_, time) = stem.rsplit_once('-')?;
    let form = b"00000000T000000.000Z";
    let fits = time.len() == form.len()
        && time.bytes().zip(form).all(|(byte, &expected)| {
            if expected == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == expected
            }
        });
    fits.then_some(time)
}

/// The time of a copy to the minute, such as `2026-12-28 06:23 UTC`.
pub fn date(name: &str) -> Option<String> {
    let time = time(name)?;
    Some(format!(
        "{}-{}-{} {}:{} UTC",
        &time[0..4],
        &time[4..6],
        &time[6..8],
        &time[9..11],
        &time[11..13]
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
    fn a_copy_deleted_while_the_list_is_made_is_left_out() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let gone = "before-restore-20261227T101500.000Z.sqlite";
        let kept = "before-restore-20261226T101500.000Z.sqlite";
        for name in [gone, kept] {
            fs::write(folder.join(name), "data").unwrap();
        }

        let copies = list_with(folder, |file| {
            if file.ends_with("before-restore-20261227T101500.000Z.sqlite") {
                fs::remove_file(file)?;
            }
            fs::symlink_metadata(file)
        })
        .unwrap();

        let names: Vec<&str> = copies.iter().map(|copy| copy.name.as_str()).collect();
        assert_eq!(names, [kept]);
    }

    #[test]
    fn a_half_deleted_damaged_copy_says_which_of_its_files_are_gone() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let name = "before-restore-20261226T080000.000Z-damaged.sqlite";
        for end in ["", "-wal", "-shm"] {
            fs::write(folder.join(format!("{name}{end}")), "data").unwrap();
        }

        let error = delete_with(folder, &[name.into()], |file| {
            if file.to_string_lossy().ends_with(".sqlite") {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                fs::remove_file(file)
            }
        })
        .unwrap_err();

        let message = format!("{error:#}");
        let gone = format!("Of its files, these are deleted: {name}-wal, {name}-shm.");
        assert!(message.contains(&gone), "{message}");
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
