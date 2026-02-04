use crate::cli::{DiagnosticsMode, HiddenMode, Layout, LongMode, Options, OutputMode};
use crate::entry::{format_time, load_meta, Entry, EntryMeta, EntryFileType};
use crate::format::{column_widths, compute_long_widths, format_long_line, format_name, format_short};
use crate::sort::sort_entries;
use crate::template::{parse_template, render_template};
use crate::util::display_width;
use anyhow::{anyhow, Result};
use chrono::Local;
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Serialize;
use std::cmp::max;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use clap::CommandFactory;

pub fn run(options: Options) -> Result<i32> {
    if let Some(shell) = options.generate_completions {
        let mut cmd = crate::cli::CliArgs::command();
        clap_complete::generate(shell, &mut cmd, "rls", &mut io::stdout());
        return Ok(0);
    }
    if options.dump_config {
        return Ok(0);
    }

    if options.watch {
        if !matches!(options.output, OutputMode::Classic | OutputMode::Tree) {
            return Err(anyhow!("--watch only supports classic or tree output"));
        }
        if !io::stdout().is_terminal() {
            return Err(anyhow!("--watch requires a TTY"));
        }
    }

    loop {
        let mut errors = Vec::new();
        let mut summary = Summary::default();
        let prune_set = build_prune_set(&options)?;
        let mut visited = HashSet::new();
        run_once(&options, prune_set.as_ref(), &mut errors, &mut summary, &mut visited)?;

        if !errors.is_empty() && matches!(options.diagnostics, DiagnosticsMode::Full) {
            for err in &errors {
                eprintln!("rls: {}: {}", err.path.display(), err.message);
            }
        }
        if options.summary && matches!(options.output, OutputMode::Classic | OutputMode::Tree) {
            print_summary(&summary);
        }
        if !errors.is_empty() {
            if !options.watch {
                return Ok(2);
            }
        }
        if options.watch {
            std::thread::sleep(options.interval);
            clear_screen()?;
            continue;
        }
        break;
    }
    Ok(0)
}

fn run_once(
    options: &Options,
    prune_set: Option<&GlobSet>,
    errors: &mut Vec<ListError>,
    summary: &mut Summary,
    visited: &mut HashSet<(u64, u64)>,
) -> Result<()> {
    match options.output {
        OutputMode::Json => {
            let entries = collect_all_entries(options, errors, summary)?;
            let doc = JsonDoc {
                schema: 1,
                generated_at: Local::now().to_rfc3339(),
                entries,
                errors: errors.iter().cloned().map(Into::into).collect(),
                summary: OutputSummary::from(&*summary),
            };
            let text = serde_json::to_string_pretty(&doc)?;
            println!("{text}");
        }
        OutputMode::Jsonl => {
            let entries = collect_all_entries(options, errors, summary)?;
            let mut out = io::stdout();
            for entry in entries {
                let line = serde_json::to_string(&JsonlEvent::Entry { schema: 1, entry })?;
                writeln!(out, "{line}")?;
            }
            for err in errors.iter().cloned() {
                let line = serde_json::to_string(&JsonlEvent::Error { schema: 1, error: err.into() })?;
                writeln!(out, "{line}")?;
            }
            let line = serde_json::to_string(&JsonlEvent::Summary {
                schema: 1,
                summary: OutputSummary::from(&*summary),
            })?;
            writeln!(out, "{line}")?;
            let done = serde_json::to_string(&JsonlEvent::Done { schema: 1 })?;
            writeln!(out, "{done}")?;
        }
        OutputMode::Null => {
            let entries = collect_all_entries(options, errors, summary)?;
            let mut out = io::stdout();
            for entry in entries {
                out.write_all(entry.name.as_bytes())?;
                out.write_all(&[0])?;
            }
        }
        OutputMode::Template => {
            let template = options
                .format
                .clone()
                .ok_or_else(|| anyhow!("--format requires a template"))?;
            let tokens = parse_template(&template)?;
            let entries = collect_all_entries(options, errors, summary)?;
            for entry in entries {
                let line = render_template(&tokens, |name| entry.field_value(name));
                print!("{line}");
            }
        }
        OutputMode::Tree => {
            for (idx, path) in options.paths.iter().enumerate() {
                if idx > 0 {
                    println!();
                }
                render_tree(path, options, errors, summary, prune_set)?;
            }
        }
        OutputMode::Classic => {
            let multiple = options.paths.len() > 1;
            for (idx, path) in options.paths.iter().enumerate() {
                if idx > 0 {
                    println!();
                }
                render_path(
                    path,
                    options,
                    multiple,
                    errors,
                    summary,
                    prune_set,
                    visited,
                    0,
                )?;
            }
        }
    }
    Ok(())
}

fn clear_screen() -> Result<()> {
    use crossterm::terminal::{Clear, ClearType};
    use crossterm::{execute, cursor::MoveTo};
    execute!(io::stdout(), Clear(ClearType::All), MoveTo(0, 0))?;
    Ok(())
}

fn render_path(
    path: &Path,
    options: &Options,
    multiple: bool,
    errors: &mut Vec<ListError>,
    summary: &mut Summary,
    prune_set: Option<&GlobSet>,
    visited: &mut HashSet<(u64, u64)>,
    depth: usize,
) -> Result<()> {
    if let Some(max_depth) = options.max_depth {
        if depth > max_depth {
            return Ok(());
        }
    }
    let follow_top = crate::entry::follow_for_path(path, options.follow, depth == 0);
    let meta = if follow_top {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    };
    if meta.is_err() {
        errors.push(ListError::new(path, meta.err().unwrap().to_string()));
        return Ok(());
    }
    let meta = meta.unwrap();
    if meta.is_file() || options.list_dirs {
        let entry = Entry::from_path(path.to_path_buf())?;
        render_entries(&mut vec![entry], options, summary)?;
        return Ok(());
    }
    if meta.is_dir() {
        if should_track_visited(options) {
            if let Ok(meta) = load_meta_for_visit(path, options) {
                let key = (meta.dev, meta.inode);
                if !visited.insert(key) {
                    errors.push(ListError::new(path, "symlink cycle detected".to_string()));
                    return Ok(());
                }
            }
        }
        if multiple || options.recursive {
            println!("{}:", path.display());
        }
        let mut entries = read_dir_entries(path, options, errors)?;
        render_entries(&mut entries, options, summary)?;
        if options.recursive {
            let mut subdirs = entries
                .iter()
                .filter(|e| is_dir_entry(e, options))
                .filter(|e| !is_pruned(e.path(), prune_set))
                .map(|e| e.path().to_path_buf())
                .collect::<Vec<_>>();
            for dir in subdirs.drain(..) {
                println!();
                render_path(
                    &dir,
                    options,
                    true,
                    errors,
                    summary,
                    prune_set,
                    visited,
                    depth + 1,
                )?;
            }
        }
    }
    Ok(())
}

fn render_entries(entries: &mut Vec<Entry>, options: &Options, summary: &mut Summary) -> Result<()> {
    let follow = options.follow == crate::cli::FollowMode::Always;
    apply_filters(entries, options, follow)?;
    sort_entries(entries, options, follow)?;

    let modern_details = matches!(options.long, LongMode::None)
        && options.mode == crate::cli::Mode::Modern
        && entries.len() <= options.modern_max_details_entries;

    if modern_details {
        let mut size_width = 0usize;
        let mut lines = Vec::new();
        for entry in entries.iter_mut() {
            let meta_owned = {
                let meta = entry.meta(follow)?;
                meta.clone()
            };
            let size = if options.human_readable {
                crate::util::human_size(meta_owned.size)
            } else {
                meta_owned.size.to_string()
            };
            size_width = size_width.max(size.len());
            let time = format_time(&meta_owned, options.time_field, &options.time_style);
            let name = format_name(entry, Some(&meta_owned), options);
            lines.push((size, time, name, meta_owned));
        }
        for (size, time, name, meta) in lines {
            println!("{:>width$} {} {}", size, time, name, width = size_width);
            if options.summary {
                summary.add_entry(&meta);
            }
        }
        return Ok(());
    }

    match options.long {
        LongMode::None => {
            let formatted = entries
                .iter_mut()
                .map(|e| {
                    let meta_owned = if options.inode || options.blocks {
                        e.meta(follow).ok().map(|m| m.clone())
                    } else {
                        e.meta_cached().cloned()
                    };
                    format_short(e, meta_owned.as_ref(), options)
                })
                .collect::<Vec<_>>();
            render_layout(&formatted, options)?;
        }
        _ => {
            let widths = compute_long_widths(entries, options, follow);
            for entry in entries.iter_mut() {
                let meta_owned = {
                    let meta = entry.meta(follow)?;
                    meta.clone()
                };
                let name = format_name(entry, Some(&meta_owned), options);
                let line = format_long_line(entry, &meta_owned, &widths, options, &name);
                println!("{line}");
                if options.summary {
                    summary.add_entry(&meta_owned);
                }
            }
            return Ok(());
        }
    }

    if options.summary {
        for entry in entries.iter_mut() {
            if let Ok(meta) = entry.meta(follow) {
                summary.add_entry(meta);
            }
        }
    }
    Ok(())
}

fn render_layout(formatted: &[String], options: &Options) -> Result<()> {
    let layout = options.layout.unwrap_or_else(|| default_layout());
    match layout {
        Layout::OneLine => {
            for item in formatted {
                println!("{item}");
            }
        }
        Layout::Comma => {
            println!("{}", formatted.join(", "));
        }
        Layout::Columns => render_columns(formatted, false),
        Layout::Across => render_columns(formatted, true),
    }
    Ok(())
}

fn render_columns(formatted: &[String], across: bool) {
    let width = terminal_width().unwrap_or(80) as usize;
    let col_width = column_widths(formatted) + 2;
    if col_width == 0 {
        return;
    }
    let cols = max(1, width / col_width);
    let rows = (formatted.len() + cols - 1) / cols;
    for r in 0..rows {
        let mut line = String::new();
        for c in 0..cols {
            let idx = if across { r * cols + c } else { c * rows + r };
            if idx >= formatted.len() {
                continue;
            }
            let item = &formatted[idx];
            if c + 1 == cols || idx + rows >= formatted.len() {
                line.push_str(item);
            } else {
                let pad = col_width.saturating_sub(display_width(item));
                line.push_str(item);
                line.push_str(&" ".repeat(pad));
            }
        }
        println!("{line}");
    }
}

fn default_layout() -> Layout {
    if io::stdout().is_terminal() {
        Layout::Columns
    } else {
        Layout::OneLine
    }
}

fn read_dir_entries(path: &Path, options: &Options, errors: &mut Vec<ListError>) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    let read_dir = fs::read_dir(path);
    if read_dir.is_err() {
        errors.push(ListError::new(path, read_dir.err().unwrap().to_string()));
        return Ok(entries);
    }
    for entry in read_dir.unwrap() {
        match entry {
            Ok(e) => {
                let entry = Entry::from_dir_entry(e)?;
                if is_hidden_name(entry.file_name()) {
                    if !matches!(options.show_hidden, HiddenMode::All | HiddenMode::AlmostAll) {
                        continue;
                    }
                    if matches!(options.show_hidden, HiddenMode::AlmostAll) {
                        if entry.file_name() == "." || entry.file_name() == ".." {
                            continue;
                        }
                    }
                }
                entries.push(entry);
            }
            Err(err) => errors.push(ListError::new(path, err.to_string())),
        }
    }
    Ok(entries)
}

fn apply_filters(entries: &mut Vec<Entry>, options: &Options, follow: bool) -> Result<()> {
    let mut retained = Vec::with_capacity(entries.len());
    for mut entry in entries.drain(..) {
        let meta_needed = options.filters.needs_metadata() || needs_meta_for_sort(options.sort) || matches!(options.long, LongMode::Long | LongMode::LongNoOwner | LongMode::LongNoGroup | LongMode::LongNoOwnerNoGroup | LongMode::LongNumeric);
        let meta_owned = if meta_needed {
            entry.meta(follow).ok().map(|m| m.clone())
        } else {
            None
        };
        if options.filters.matches(&entry, meta_owned.as_ref()) {
            retained.push(entry);
        }
    }
    *entries = retained;
    Ok(())
}

fn needs_meta_for_sort(sort: crate::cli::SortKey) -> bool {
    matches!(sort, crate::cli::SortKey::Size | crate::cli::SortKey::Time)
}

fn is_hidden_name(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

fn is_dir_entry(entry: &Entry, options: &Options) -> bool {
    let follow = options.follow == crate::cli::FollowMode::Always || options.follow_symlinks;
    if let Ok(meta) = entry.clone().meta(follow) {
        meta.file_type == EntryFileType::Dir
    } else {
        false
    }
}

fn terminal_width() -> Option<u16> {
    crossterm::terminal::size().ok().map(|(w, _)| w)
}

fn render_tree(
    path: &Path,
    options: &Options,
    errors: &mut Vec<ListError>,
    summary: &mut Summary,
    prune_set: Option<&GlobSet>,
) -> Result<()> {
    let mut prefix = String::new();
    render_tree_dir(path, &mut prefix, options, errors, summary, prune_set, 0)
}

fn render_tree_dir(
    path: &Path,
    prefix: &mut String,
    options: &Options,
    errors: &mut Vec<ListError>,
    summary: &mut Summary,
    prune_set: Option<&GlobSet>,
    depth: usize,
) -> Result<()> {
    if let Some(max_depth) = options.max_depth {
        if depth > max_depth {
            return Ok(());
        }
    }
    if depth == 0 {
        println!("{}", path.display());
    }
    let mut entries = read_dir_entries(path, options, errors)?;
    apply_filters(&mut entries, options, options.follow == crate::cli::FollowMode::Always)?;
    sort_entries(&mut entries, options, options.follow == crate::cli::FollowMode::Always)?;
    let count = entries.len();
    for (idx, mut entry) in entries.into_iter().enumerate() {
        let is_last = idx + 1 == count;
        let connector = if is_last { "└── " } else { "├── " };
        let name = format_name(&entry, entry.meta_cached(), options);
        println!("{prefix}{connector}{name}");
        if let Ok(meta) = entry.meta(options.follow == crate::cli::FollowMode::Always) {
            summary.add_entry(meta);
            if meta.file_type == EntryFileType::Dir && options.recursive {
                if !is_pruned(entry.path(), prune_set) {
                    let mut new_prefix = prefix.clone();
                    if is_last {
                        new_prefix.push_str("    ");
                    } else {
                        new_prefix.push_str("│   ");
                    }
                    render_tree_dir(
                        entry.path(),
                        &mut new_prefix,
                        options,
                        errors,
                        summary,
                        prune_set,
                        depth + 1,
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn collect_all_entries(options: &Options, errors: &mut Vec<ListError>, summary: &mut Summary) -> Result<Vec<OutputEntry>> {
    let mut entries_out = Vec::new();
    let prune_set = build_prune_set(options)?;
    for path in &options.paths {
        collect_path_entries(path, options, errors, summary, &mut entries_out, prune_set.as_ref(), 0)?;
    }
    Ok(entries_out)
}

fn collect_path_entries(
    path: &Path,
    options: &Options,
    errors: &mut Vec<ListError>,
    summary: &mut Summary,
    out: &mut Vec<OutputEntry>,
    prune_set: Option<&GlobSet>,
    depth: usize,
) -> Result<()> {
    if let Some(max_depth) = options.max_depth {
        if depth > max_depth {
            return Ok(());
        }
    }
    let follow_top = crate::entry::follow_for_path(path, options.follow, depth == 0);
    let meta = if follow_top {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    };
    if meta.is_err() {
        errors.push(ListError::new(path, meta.err().unwrap().to_string()));
        return Ok(());
    }
    let meta = meta.unwrap();
    if meta.is_file() || options.list_dirs {
        let mut entry = Entry::from_path(path.to_path_buf())?;
        let meta_owned = entry
            .meta(options.follow == crate::cli::FollowMode::Always)
            .ok()
            .map(|m| m.clone());
        if options.filters.matches(&entry, meta_owned.as_ref()) {
            if let Some(meta) = meta_owned.as_ref() {
                summary.add_entry(meta);
            }
            out.push(OutputEntry::from_entry(&entry, meta_owned.as_ref(), options));
        }
        return Ok(());
    }
    if meta.is_dir() {
        let mut entries = read_dir_entries(path, options, errors)?;
        apply_filters(&mut entries, options, options.follow == crate::cli::FollowMode::Always)?;
        sort_entries(&mut entries, options, options.follow == crate::cli::FollowMode::Always)?;
        let follow_meta = options.follow == crate::cli::FollowMode::Always;
        let follow_recurse = options.follow == crate::cli::FollowMode::Always || options.follow_symlinks;
        for mut entry in entries {
            let meta_owned = entry.meta(follow_meta).ok().map(|m| m.clone());
            if let Some(meta) = meta_owned.as_ref() {
                summary.add_entry(meta);
            }
            out.push(OutputEntry::from_entry(&entry, meta_owned.as_ref(), options));
            if options.recursive {
                let is_dir = if follow_recurse {
                    load_meta(entry.path(), true)
                        .ok()
                        .map(|m| m.file_type == EntryFileType::Dir)
                        .unwrap_or(false)
                } else {
                    meta_owned
                        .as_ref()
                        .map(|m| m.file_type == EntryFileType::Dir)
                        .unwrap_or(false)
                };
                if is_dir && !is_pruned(entry.path(), prune_set) {
                    collect_path_entries(entry.path(), options, errors, summary, out, prune_set, depth + 1)?;
                }
            }
        }
    }
    Ok(())
}

fn print_summary(summary: &Summary) {
    println!(
        "Summary: files={}, dirs={}, symlinks={}, other={}, total_size={}",
        summary.files, summary.dirs, summary.symlinks, summary.other, summary.total_size
    );
}

#[derive(Debug, Clone)]
struct ListError {
    path: PathBuf,
    message: String,
}

impl ListError {
    fn new(path: &Path, message: String) -> Self {
        Self {
            path: path.to_path_buf(),
            message,
        }
    }
}

#[derive(Default)]
struct Summary {
    files: u64,
    dirs: u64,
    symlinks: u64,
    other: u64,
    total_size: u64,
}

impl Summary {
    fn add_entry(&mut self, meta: &EntryMeta) {
        match meta.file_type {
            EntryFileType::File => self.files += 1,
            EntryFileType::Dir => self.dirs += 1,
            EntryFileType::Symlink => self.symlinks += 1,
            _ => self.other += 1,
        }
        self.total_size += meta.size;
    }
}

#[derive(Serialize)]
struct JsonDoc {
    schema: u32,
    generated_at: String,
    entries: Vec<OutputEntry>,
    errors: Vec<OutputError>,
    summary: OutputSummary,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum JsonlEvent {
    Entry { schema: u32, entry: OutputEntry },
    Error { schema: u32, error: OutputError },
    Summary { schema: u32, summary: OutputSummary },
    Done { schema: u32 },
}

#[derive(Serialize, Clone)]
struct OutputError {
    path: String,
    message: String,
}

impl From<ListError> for OutputError {
    fn from(value: ListError) -> Self {
        Self {
            path: value.path.to_string_lossy().to_string(),
            message: value.message,
        }
    }
}

#[derive(Serialize, Default)]
struct OutputSummary {
    files: u64,
    dirs: u64,
    symlinks: u64,
    other: u64,
    total_size: u64,
}

impl From<Summary> for OutputSummary {
    fn from(value: Summary) -> Self {
        Self {
            files: value.files,
            dirs: value.dirs,
            symlinks: value.symlinks,
            other: value.other,
            total_size: value.total_size,
        }
    }
}

impl From<&Summary> for OutputSummary {
    fn from(value: &Summary) -> Self {
        Self {
            files: value.files,
            dirs: value.dirs,
            symlinks: value.symlinks,
            other: value.other,
            total_size: value.total_size,
        }
    }
}

#[derive(Serialize, Clone)]
struct OutputEntry {
    name: String,
    path: String,
    abs_path: String,
    #[serde(rename = "type")]
    entry_type: String,
    mode: Option<u32>,
    perm: Option<String>,
    nlink: Option<u64>,
    uid: Option<u32>,
    gid: Option<u32>,
    user: Option<String>,
    group: Option<String>,
    size: Option<u64>,
    size_human: Option<String>,
    inode: Option<u64>,
    blocks: Option<u64>,
    mtime: Option<String>,
    atime: Option<String>,
    ctime: Option<String>,
    birth: Option<String>,
    link_target: Option<String>,
    dev_major: Option<u64>,
    dev_minor: Option<u64>,
    git: Option<String>,
    mime: Option<String>,
    preview: Option<String>,
}

impl OutputEntry {
    fn from_entry(entry: &Entry, meta: Option<&EntryMeta>, options: &Options) -> Self {
        let abs = fs::canonicalize(entry.path()).unwrap_or_else(|_| entry.path().to_path_buf());
        let entry_type = meta
            .map(|m| match m.file_type {
                EntryFileType::File => "file",
                EntryFileType::Dir => "dir",
                EntryFileType::Symlink => "symlink",
                EntryFileType::BlockDevice => "block",
                EntryFileType::CharDevice => "char",
                EntryFileType::Fifo => "fifo",
                EntryFileType::Socket => "socket",
                _ => "other",
            })
            .unwrap_or("unknown");
        let (mode, perm, nlink, uid, gid, user, group, size, size_human, inode, blocks, mtime, atime, ctime, birth, link_target, dev_major, dev_minor) =
            if let Some(meta) = meta {
                (
                    Some(meta.mode),
                    Some(meta.perm_string.clone()),
                    Some(meta.nlink),
                    Some(meta.uid),
                    Some(meta.gid),
                    meta.user.clone(),
                    meta.group.clone(),
                    Some(meta.size),
                    Some(crate::util::human_size(meta.size)),
                    Some(meta.inode),
                    Some(meta.blocks),
                    Some(format_time(meta, options.time_field, &options.time_style)),
                    Some(format_time(meta, crate::cli::TimeField::Atime, &options.time_style)),
                    Some(format_time(meta, crate::cli::TimeField::Ctime, &options.time_style)),
                    meta.birth.map(|b| b.to_rfc3339()),
                    meta.link_target.as_ref().map(|p| p.to_string_lossy().to_string()),
                    if meta.dev_major > 0 { Some(meta.dev_major) } else { None },
                    if meta.dev_minor > 0 { Some(meta.dev_minor) } else { None },
                )
            } else {
                (None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None)
            };
        OutputEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            path: entry.path().to_string_lossy().to_string(),
            abs_path: abs.to_string_lossy().to_string(),
            entry_type: entry_type.to_string(),
            mode,
            perm,
            nlink,
            uid,
            gid,
            user,
            group,
            size,
            size_human,
            inode,
            blocks,
            mtime,
            atime,
            ctime,
            birth,
            link_target,
            dev_major,
            dev_minor,
            git: None,
            mime: None,
            preview: None,
        }
    }

    fn field_value(&self, name: &str) -> Option<String> {
        let mut map = HashMap::new();
        map.insert("name", self.name.clone());
        map.insert("path", self.path.clone());
        map.insert("abs_path", self.abs_path.clone());
        map.insert("type", self.entry_type.clone());
        if let Some(v) = self.mode {
            map.insert("mode", format!("{v:o}"));
        }
        if let Some(v) = &self.perm {
            map.insert("perm", v.clone());
        }
        if let Some(v) = self.nlink {
            map.insert("nlink", v.to_string());
        }
        if let Some(v) = self.uid {
            map.insert("uid", v.to_string());
        }
        if let Some(v) = self.gid {
            map.insert("gid", v.to_string());
        }
        if let Some(v) = &self.user {
            map.insert("user", v.clone());
        }
        if let Some(v) = &self.group {
            map.insert("group", v.clone());
        }
        if let Some(v) = self.size {
            map.insert("size", v.to_string());
        }
        if let Some(v) = &self.size_human {
            map.insert("size_human", v.clone());
        }
        if let Some(v) = self.inode {
            map.insert("inode", v.to_string());
        }
        if let Some(v) = self.blocks {
            map.insert("blocks", v.to_string());
        }
        if let Some(v) = &self.mtime {
            map.insert("mtime", v.clone());
        }
        if let Some(v) = &self.atime {
            map.insert("atime", v.clone());
        }
        if let Some(v) = &self.ctime {
            map.insert("ctime", v.clone());
        }
        if let Some(v) = &self.birth {
            map.insert("birth", v.clone());
        }
        if let Some(v) = &self.link_target {
            map.insert("link_target", v.clone());
        }
        if let Some(v) = self.dev_major {
            map.insert("dev_major", v.to_string());
        }
        if let Some(v) = self.dev_minor {
            map.insert("dev_minor", v.to_string());
        }
        map.get(name).cloned()
    }
}

fn build_prune_set(options: &Options) -> Result<Option<GlobSet>> {
    if options.prune.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pattern in &options.prune {
        builder.add(Glob::new(pattern).map_err(|e| anyhow!("invalid prune glob: {e}"))?);
    }
    Ok(Some(builder.build().map_err(|e| anyhow!("invalid prune glob: {e}"))?))
}

fn is_pruned(path: &Path, prune_set: Option<&GlobSet>) -> bool {
    let Some(set) = prune_set else { return false };
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    set.is_match(name)
}

fn should_track_visited(options: &Options) -> bool {
    options.follow_symlinks || options.follow == crate::cli::FollowMode::Always
}

fn load_meta_for_visit(path: &Path, options: &Options) -> Result<EntryMeta> {
    let follow = options.follow == crate::cli::FollowMode::Always || options.follow_symlinks;
    load_meta(path, follow)
}
