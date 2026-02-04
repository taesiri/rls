use crate::cli::{ColorMode, HyperlinkMode, IndicatorStyle, LongMode, Options, QuotingStyle};
use crate::entry::{format_time, Entry, EntryFileType, EntryMeta};
use crate::util::{display_width, human_size};
use lscolors::LsColors;
use std::io::IsTerminal;
use std::path::Path;

pub struct LongWidths {
    pub inode: usize,
    pub blocks: usize,
    pub nlink: usize,
    pub owner: usize,
    pub group: usize,
    pub size: usize,
    pub major: usize,
    pub minor: usize,
}

impl LongWidths {
    pub fn new() -> Self {
        Self {
            inode: 0,
            blocks: 0,
            nlink: 0,
            owner: 0,
            group: 0,
            size: 0,
            major: 0,
            minor: 0,
        }
    }
}

pub fn compute_long_widths(entries: &mut [Entry], options: &Options, follow: bool) -> LongWidths {
    let mut widths = LongWidths::new();
    for entry in entries.iter_mut() {
        if let Ok(meta) = entry.meta(follow) {
            if options.inode {
                widths.inode = widths.inode.max(meta.inode.to_string().len());
            }
            if options.blocks {
                widths.blocks = widths.blocks.max(meta.blocks.to_string().len());
            }
            widths.nlink = widths.nlink.max(meta.nlink.to_string().len());
            if matches!(options.long, LongMode::Long | LongMode::LongNumeric) || matches!(options.long, LongMode::LongNoGroup | LongMode::LongNoOwner | LongMode::LongNoOwnerNoGroup) {
                if !matches!(options.long, LongMode::LongNoOwner | LongMode::LongNoOwnerNoGroup) {
                    let owner = owner_display(meta, options);
                    widths.owner = widths.owner.max(owner.len());
                }
                if !matches!(options.long, LongMode::LongNoGroup | LongMode::LongNoOwnerNoGroup) {
                    let group = group_display(meta, options);
                    widths.group = widths.group.max(group.len());
                }
            }
            if is_device(meta) {
                widths.major = widths.major.max(meta.dev_major.to_string().len());
                widths.minor = widths.minor.max(meta.dev_minor.to_string().len());
            } else {
                let size = size_display(meta, options);
                widths.size = widths.size.max(size.len());
            }
        }
    }
    widths
}

pub fn format_long_line(
    _entry: &Entry,
    meta: &EntryMeta,
    widths: &LongWidths,
    options: &Options,
    name: &str,
) -> String {
    let mut parts = Vec::new();
    if options.inode {
        parts.push(pad_left(meta.inode.to_string(), widths.inode));
    }
    if options.blocks {
        parts.push(pad_left(meta.blocks.to_string(), widths.blocks));
    }
    let mut perm = meta.perm_string.clone();
    if meta.has_acl {
        perm.push('+');
    } else if meta.has_xattr {
        perm.push('@');
    } else {
        perm.push(' ');
    }
    parts.push(perm);
    parts.push(pad_left(meta.nlink.to_string(), widths.nlink));
    if !matches!(options.long, LongMode::LongNoOwner | LongMode::LongNoOwnerNoGroup) {
        let owner = owner_display(meta, options);
        parts.push(pad_right(owner, widths.owner));
    }
    if !matches!(options.long, LongMode::LongNoGroup | LongMode::LongNoOwnerNoGroup) {
        let group = group_display(meta, options);
        parts.push(pad_right(group, widths.group));
    }
    if is_device(meta) {
        parts.push(pad_left(meta.dev_major.to_string(), widths.major));
        parts.push(pad_left(meta.dev_minor.to_string(), widths.minor));
    } else {
        let size = size_display(meta, options);
        parts.push(pad_left(size, widths.size));
    }
    let time = format_time(meta, options.time_field, &options.time_style);
    parts.push(time);
    parts.push(name.to_string());
    if let Some(target) = &meta.link_target {
        parts.push("->".to_string());
        parts.push(target.to_string_lossy().to_string());
    }
    parts.join(" ")
}

pub fn format_name(entry: &Entry, meta: Option<&EntryMeta>, options: &Options) -> String {
    let mut name = quote_name(entry.file_name(), options.quoting);
    if let Some(ind) = indicator(entry, meta, options.indicator_style) {
        name.push(ind);
    }
    let name = apply_color(entry.path(), meta, options.color, &name);
    apply_hyperlink(entry.path(), options.hyperlink, &name)
}

pub fn format_short(entry: &Entry, meta: Option<&EntryMeta>, options: &Options) -> String {
    let mut parts = Vec::new();
    if options.inode {
        if let Some(meta) = meta {
            parts.push(meta.inode.to_string());
        }
    }
    if options.blocks {
        if let Some(meta) = meta {
            parts.push(meta.blocks.to_string());
        }
    }
    parts.push(format_name(entry, meta, options));
    parts.join(" ")
}

pub fn quote_name(name: &std::ffi::OsStr, style: QuotingStyle) -> String {
    let value = name.to_string_lossy().to_string();
    match style {
        QuotingStyle::Literal => value,
        QuotingStyle::Shell | QuotingStyle::ShellEscape => {
            let escaped = value.replace('\'', "'\\''");
            format!("'{}'", escaped)
        }
        QuotingStyle::C => {
            let mut out = String::new();
            out.push('"');
            for ch in value.chars() {
                match ch {
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    '\\' => out.push_str("\\\\"),
                    '"' => out.push_str("\\\""),
                    c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
            out
        }
        QuotingStyle::Escape => {
            let mut out = String::new();
            for ch in value.chars() {
                match ch {
                    ' ' => out.push_str("\\ "),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    '\\' => out.push_str("\\\\"),
                    c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c => out.push(c),
                }
            }
            out
        }
    }
}

fn indicator(entry: &Entry, meta: Option<&EntryMeta>, style: IndicatorStyle) -> Option<char> {
    if matches!(style, IndicatorStyle::None) {
        return None;
    }
    let file_type = meta
        .map(|m| m.file_type)
        .unwrap_or_else(|| {
            entry
                .file_type_hint()
                .map(EntryFileType::from_file_type)
                .unwrap_or(EntryFileType::Other)
        });
    match style {
        IndicatorStyle::Slash => {
            if file_type == EntryFileType::Dir {
                Some('/')
            } else {
                None
            }
        }
        IndicatorStyle::FileType | IndicatorStyle::Classify => match file_type {
            EntryFileType::Dir => Some('/'),
            EntryFileType::Symlink => Some('@'),
            EntryFileType::Fifo => Some('|'),
            EntryFileType::Socket => Some('='),
            EntryFileType::BlockDevice => Some('b'),
            EntryFileType::CharDevice => Some('c'),
            EntryFileType::File => {
                if matches!(style, IndicatorStyle::Classify) {
                    if meta.map(|m| m.is_exec).unwrap_or(false) {
                        Some('*')
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        },
        IndicatorStyle::None => None,
    }
}

fn apply_color(path: &Path, meta: Option<&EntryMeta>, mode: ColorMode, value: &str) -> String {
    if matches!(mode, ColorMode::Never) {
        return value.to_string();
    }
    if matches!(mode, ColorMode::Auto) {
        if std::env::var("NO_COLOR").is_ok() {
            return value.to_string();
        }
        if !std::io::stdout().is_terminal() {
            return value.to_string();
        }
        if supports_color::on(supports_color::Stream::Stdout).is_none() {
            return value.to_string();
        }
    }
    let colors = LsColors::from_env().unwrap_or_default();
    let style = match meta {
        Some(_) => colors.style_for_path(path),
        None => colors.style_for_path(path),
    };
    if let Some(style) = style {
        style.to_nu_ansi_term_style().paint(value).to_string()
    } else {
        value.to_string()
    }
}

fn apply_hyperlink(path: &Path, mode: HyperlinkMode, value: &str) -> String {
    if matches!(mode, HyperlinkMode::Never) {
        return value.to_string();
    }
    if matches!(mode, HyperlinkMode::Auto) {
        if !std::io::stdout().is_terminal() {
            return value.to_string();
        }
        if !supports_hyperlinks::on(supports_hyperlinks::Stream::Stdout) {
            return value.to_string();
        }
    }
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let url = format!("file://{}", abs.to_string_lossy());
    format!("\u{1b}]8;;{}\u{1b}\\{}\u{1b}]8;;\u{1b}\\", url, value)
}

fn size_display(meta: &EntryMeta, options: &Options) -> String {
    if options.human_readable {
        human_size(meta.size)
    } else if let Some(block) = options.block_size {
        let blocks = (meta.size + block - 1) / block;
        blocks.to_string()
    } else {
        meta.size.to_string()
    }
}

fn owner_display(meta: &EntryMeta, options: &Options) -> String {
    if options.numeric_ids {
        meta.uid.to_string()
    } else {
        meta.user.clone().unwrap_or_else(|| meta.uid.to_string())
    }
}

fn group_display(meta: &EntryMeta, options: &Options) -> String {
    if options.numeric_ids {
        meta.gid.to_string()
    } else {
        meta.group.clone().unwrap_or_else(|| meta.gid.to_string())
    }
}

fn is_device(meta: &EntryMeta) -> bool {
    matches!(
        meta.file_type,
        EntryFileType::BlockDevice | EntryFileType::CharDevice
    )
}

fn pad_left(value: String, width: usize) -> String {
    if width <= value.len() {
        value
    } else {
        format!("{:>width$}", value, width = width)
    }
}

fn pad_right(value: String, width: usize) -> String {
    if width <= value.len() {
        value
    } else {
        format!("{:<width$}", value, width = width)
    }
}

pub fn column_widths(values: &[String]) -> usize {
    values.iter().map(|v| display_width(v)).max().unwrap_or(0)
}
