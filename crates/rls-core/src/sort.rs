use crate::cli::{Options, SortKey};
use crate::entry::{resolve_time_value, Entry, EntryFileType};
use anyhow::Result;
use natord::compare;

pub fn sort_entries(entries: &mut [Entry], options: &Options, follow: bool) -> Result<()> {
    if options.sort == SortKey::None {
        if options.group_directories_first {
            entries.sort_by(|a, b| dir_first_cmp(a, b, follow, options.group_directories_first));
        }
        return Ok(());
    }
    entries.sort_by(|a, b| {
        let mut ordering = dir_first_cmp(a, b, follow, options.group_directories_first);
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
        ordering = match options.sort {
            SortKey::Name => compare_name(a, b),
            SortKey::Extension => compare_ext(a, b),
            SortKey::Version => compare_version(a, b),
            SortKey::Size => compare_size(a, b, follow),
            SortKey::Time => compare_time(a, b, options, follow),
            SortKey::None => compare_name(a, b),
        };
        if options.reverse {
            ordering.reverse()
        } else {
            ordering
        }
    });
    Ok(())
}

fn dir_first_cmp(
    a: &Entry,
    b: &Entry,
    follow: bool,
    group_dirs: bool,
) -> std::cmp::Ordering {
    if !group_dirs {
        return std::cmp::Ordering::Equal;
    }
    let a_is_dir = is_dir(a, follow);
    let b_is_dir = is_dir(b, follow);
    match (a_is_dir, b_is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    }
}

fn is_dir(entry: &Entry, follow: bool) -> bool {
    if let Some(meta) = entry.meta_cached() {
        return meta.file_type == EntryFileType::Dir;
    }
    if let Ok(meta) = entry.clone().meta(follow) {
        return meta.file_type == EntryFileType::Dir;
    }
    false
}

fn compare_name(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    let a_name = a.file_name().to_string_lossy();
    let b_name = b.file_name().to_string_lossy();
    a_name.cmp(&b_name)
}

fn compare_ext(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    let a_ext = a.path().extension().and_then(|e| e.to_str()).unwrap_or("");
    let b_ext = b.path().extension().and_then(|e| e.to_str()).unwrap_or("");
    a_ext.cmp(b_ext).then_with(|| compare_name(a, b))
}

fn compare_version(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    let a_name = a.file_name().to_string_lossy();
    let b_name = b.file_name().to_string_lossy();
    compare(&a_name, &b_name)
}

fn compare_size(a: &Entry, b: &Entry, follow: bool) -> std::cmp::Ordering {
    let a_size = a.clone().meta(follow).map(|m| m.size).unwrap_or(0);
    let b_size = b.clone().meta(follow).map(|m| m.size).unwrap_or(0);
    a_size.cmp(&b_size).then_with(|| compare_name(a, b))
}

fn compare_time(a: &Entry, b: &Entry, options: &Options, follow: bool) -> std::cmp::Ordering {
    let a_time = a
        .clone()
        .meta(follow)
        .map(|m| resolve_time_value(m, options.time_field))
        .unwrap_or(0);
    let b_time = b
        .clone()
        .meta(follow)
        .map(|m| resolve_time_value(m, options.time_field))
        .unwrap_or(0);
    a_time.cmp(&b_time).then_with(|| compare_name(a, b))
}
