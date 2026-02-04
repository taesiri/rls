use crate::config::{load_config, Config};
use crate::filter::{FilterSpec, Filters};
use crate::timeparse::parse_block_size;
use anyhow::{anyhow, Result};
use clap::{ArgAction, Parser, ValueEnum};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    name = "rls",
    version,
    about = "Rust ls with GNU-compatible classic mode and modern modes",
    disable_help_flag = true
)]
pub struct CliArgs {
    #[arg(long = "help", action = ArgAction::Help)]
    pub help: Option<bool>,

    #[arg(value_name = "PATH")]
    pub paths: Vec<PathBuf>,

    #[arg(short = '1', action = ArgAction::SetTrue)]
    pub one_per_line: bool,
    #[arg(short = 'C', action = ArgAction::SetTrue)]
    pub columns: bool,
    #[arg(short = 'x', action = ArgAction::SetTrue)]
    pub across: bool,
    #[arg(short = 'm', action = ArgAction::SetTrue)]
    pub comma: bool,

    #[arg(short = 'l', action = ArgAction::SetTrue)]
    pub long: bool,
    #[arg(short = 'g', action = ArgAction::SetTrue)]
    pub long_no_owner: bool,
    #[arg(short = 'o', action = ArgAction::SetTrue)]
    pub long_no_group: bool,
    #[arg(short = 'n', action = ArgAction::SetTrue)]
    pub numeric_ids: bool,

    #[arg(short = 'h', action = ArgAction::SetTrue)]
    pub human_readable: bool,
    #[arg(long = "block-size")]
    pub block_size: Option<String>,

    #[arg(short = 'i', action = ArgAction::SetTrue)]
    pub inode: bool,
    #[arg(short = 's', action = ArgAction::SetTrue)]
    pub blocks: bool,

    #[arg(short = 'F', action = ArgAction::SetTrue)]
    pub classify: bool,
    #[arg(short = 'p', action = ArgAction::SetTrue)]
    pub slash_dirs: bool,
    #[arg(long = "indicator-style")]
    pub indicator_style: Option<IndicatorStyle>,
    #[arg(long = "file-type", action = ArgAction::SetTrue)]
    pub file_type_indicator: bool,

    #[arg(short = 'a', action = ArgAction::SetTrue)]
    pub all: bool,
    #[arg(short = 'A', action = ArgAction::SetTrue)]
    pub almost_all: bool,
    #[arg(short = 'd', action = ArgAction::SetTrue)]
    pub list_dirs: bool,

    #[arg(short = 'R', action = ArgAction::SetTrue)]
    pub recursive: bool,
    #[arg(short = 'L', action = ArgAction::SetTrue)]
    pub follow_all: bool,
    #[arg(short = 'P', action = ArgAction::SetTrue)]
    pub follow_none: bool,
    #[arg(short = 'H', action = ArgAction::SetTrue)]
    pub follow_command_line: bool,
    #[arg(long = "follow-symlinks", action = ArgAction::SetTrue)]
    pub follow_symlinks: bool,
    #[arg(long = "max-depth")]
    pub max_depth: Option<usize>,
    #[arg(long = "prune")]
    pub prune: Option<String>,

    #[arg(short = 't', action = ArgAction::SetTrue)]
    pub sort_time: bool,
    #[arg(short = 'S', action = ArgAction::SetTrue)]
    pub sort_size: bool,
    #[arg(short = 'X', action = ArgAction::SetTrue)]
    pub sort_extension: bool,
    #[arg(short = 'v', action = ArgAction::SetTrue)]
    pub sort_version: bool,
    #[arg(short = 'r', action = ArgAction::SetTrue)]
    pub reverse: bool,
    #[arg(short = 'U', action = ArgAction::SetTrue)]
    pub unsorted: bool,
    #[arg(long = "sort")]
    pub sort: Option<SortKey>,
    #[arg(long = "group-directories-first", action = ArgAction::SetTrue)]
    pub group_directories_first: bool,

    #[arg(long = "time")]
    pub time_field: Option<TimeField>,
    #[arg(long = "time-style")]
    pub time_style: Option<String>,
    #[arg(long = "full-time", action = ArgAction::SetTrue)]
    pub full_time: bool,

    #[arg(long = "color")]
    pub color: Option<ColorMode>,
    #[arg(long = "hyperlink")]
    pub hyperlink: Option<HyperlinkMode>,

    #[arg(long = "quoting-style")]
    pub quoting_style: Option<QuotingStyle>,
    #[arg(long = "escape", action = ArgAction::SetTrue)]
    pub escape: bool,

    #[arg(long = "mode")]
    pub mode: Option<Mode>,
    #[arg(long = "compat", action = ArgAction::SetTrue)]
    pub compat: bool,
    #[arg(long = "compat-mode")]
    pub compat_mode: Option<CompatMode>,
    #[arg(long = "inspect", action = ArgAction::SetTrue)]
    pub inspect: bool,
    #[arg(long = "tree", action = ArgAction::SetTrue)]
    pub tree: bool,

    #[arg(long = "json", action = ArgAction::SetTrue)]
    pub json: bool,
    #[arg(long = "jsonl", action = ArgAction::SetTrue)]
    pub jsonl: bool,
    #[arg(long = "null", action = ArgAction::SetTrue)]
    pub null: bool,
    #[arg(long = "format")]
    pub format: Option<String>,

    #[arg(long = "stream", action = ArgAction::SetTrue)]
    pub stream: bool,
    #[arg(long = "watch", action = ArgAction::SetTrue)]
    pub watch: bool,
    #[arg(long = "interval")]
    pub interval_ms: Option<u64>,
    #[arg(long = "budget")]
    pub budget_ms: Option<u64>,
    #[arg(long = "max-stat")]
    pub max_stat: Option<usize>,

    #[arg(long = "name")]
    pub name: Vec<String>,
    #[arg(long = "regex", action = ArgAction::SetTrue)]
    pub regex: bool,
    #[arg(long = "type")]
    pub type_filter: Vec<FileTypeFilter>,
    #[arg(long = "ext")]
    pub ext: Option<String>,
    #[arg(long = "ext-exclude")]
    pub ext_exclude: Option<String>,
    #[arg(long = "size")]
    pub size: Vec<String>,
    #[arg(long = "mtime")]
    pub mtime: Vec<String>,
    #[arg(long = "owner")]
    pub owner: Vec<String>,
    #[arg(long = "group")]
    pub group: Vec<String>,
    #[arg(long = "perm")]
    pub perm: Vec<String>,
    #[arg(long = "hidden", action = ArgAction::SetTrue)]
    pub hidden: bool,
    #[arg(long = "no-hidden", action = ArgAction::SetTrue)]
    pub no_hidden: bool,

    #[arg(long = "summary", action = ArgAction::SetTrue)]
    pub summary: bool,

    #[arg(long = "cache")]
    pub cache: Option<CacheMode>,

    #[arg(long = "preview")]
    pub preview: Option<PreviewMode>,
    #[arg(long = "max-preview-bytes")]
    pub max_preview_bytes: Option<u64>,
    #[arg(long = "max-preview-lines")]
    pub max_preview_lines: Option<usize>,
    #[arg(long = "max-preview-entries")]
    pub max_preview_entries: Option<usize>,

    #[arg(long = "diagnostics")]
    pub diagnostics: Option<DiagnosticsMode>,
    #[arg(long = "pager")]
    pub pager: Option<PagerMode>,
    #[arg(long = "threads")]
    pub threads: Option<String>,
    #[arg(long = "io-queue")]
    pub io_queue: Option<usize>,

    #[arg(long = "locale")]
    pub locale: Option<String>,
    #[arg(long = "dump-config", action = ArgAction::SetTrue)]
    pub dump_config: bool,
    #[arg(long = "explain", action = ArgAction::SetTrue)]
    pub explain: bool,

    #[arg(long = "generate-completions")]
    pub generate_completions: Option<clap_complete::Shell>,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Classic,
    Modern,
    Inspect,
    Tree,
    Data,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompatMode {
    Gnu,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    OneLine,
    Columns,
    Across,
    Comma,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndicatorStyle {
    None,
    Slash,
    FileType,
    Classify,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKey {
    Name,
    Time,
    Size,
    Version,
    Extension,
    None,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeField {
    Atime,
    Ctime,
    Mtime,
    Birth,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HyperlinkMode {
    Auto,
    Always,
    Never,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuotingStyle {
    Literal,
    Shell,
    ShellEscape,
    C,
    Escape,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum FileTypeFilter {
    F,
    D,
    L,
    B,
    C,
    P,
    S,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputMode {
    Classic,
    Tree,
    Json,
    Jsonl,
    Null,
    Template,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheMode {
    Off,
    Memory,
    Disk,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewMode {
    Off,
    Auto,
    Text,
    Media,
    All,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticsMode {
    Short,
    Full,
    Json,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PagerMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LongMode {
    None,
    Long,
    LongNoOwner,
    LongNoGroup,
    LongNoOwnerNoGroup,
    LongNumeric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiddenMode {
    Default,
    All,
    AlmostAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowMode {
    Never,
    CommandLine,
    Always,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub mode: Mode,
    pub compat: Option<CompatMode>,
    pub paths: Vec<PathBuf>,
    pub layout: Option<Layout>,
    pub long: LongMode,
    pub numeric_ids: bool,
    pub human_readable: bool,
    pub block_size: Option<u64>,
    pub inode: bool,
    pub blocks: bool,
    pub indicator_style: IndicatorStyle,
    pub show_hidden: HiddenMode,
    pub list_dirs: bool,
    pub recursive: bool,
    pub follow: FollowMode,
    pub follow_symlinks: bool,
    pub max_depth: Option<usize>,
    pub prune: Vec<String>,
    pub sort: SortKey,
    pub reverse: bool,
    pub group_directories_first: bool,
    pub time_field: TimeField,
    pub time_style: TimeStyle,
    pub color: ColorMode,
    pub hyperlink: HyperlinkMode,
    pub quoting: QuotingStyle,
    pub output: OutputMode,
    pub format: Option<String>,
    pub stream: bool,
    pub budget: Duration,
    pub max_stat: usize,
    pub filters: Filters,
    pub summary: bool,
    pub cache: CacheMode,
    pub preview: PreviewMode,
    pub max_preview_bytes: u64,
    pub max_preview_lines: usize,
    pub max_preview_entries: usize,
    pub diagnostics: DiagnosticsMode,
    pub pager: PagerMode,
    pub threads: Option<usize>,
    pub io_queue: usize,
    pub locale: Option<String>,
    pub dump_config: bool,
    pub explain: bool,
    pub modern_max_details_entries: usize,
    pub generate_completions: Option<clap_complete::Shell>,
    pub watch: bool,
    pub interval: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeStyle {
    Default,
    FullIso,
    LongIso,
    Iso,
    Custom(String),
}

pub fn resolve_options(args: CliArgs) -> Result<Options> {
    let config = load_config().unwrap_or_default();
    if args.dump_config {
        let config = load_config().unwrap_or_default();
        let value = toml::to_string_pretty(&config).unwrap_or_default();
        print!("{value}");
        return Ok(Options::default_for_exit());
    }

    let mode = resolve_mode(&args, &config);
    let compat = if args.compat || args.compat_mode.is_some() {
        Some(args.compat_mode.unwrap_or(CompatMode::Gnu))
    } else {
        None
    };

    let layout = if args.one_per_line {
        Some(Layout::OneLine)
    } else if args.columns {
        Some(Layout::Columns)
    } else if args.across {
        Some(Layout::Across)
    } else if args.comma {
        Some(Layout::Comma)
    } else {
        None
    };

    let mut long = resolve_long_mode(&args);
    let numeric_ids = args.numeric_ids;

    let block_size = if let Some(bs) = args.block_size.as_deref() {
        Some(parse_block_size(bs)?)
    } else {
        None
    };

    let indicator_style = resolve_indicator_style(&args);

    let show_hidden = if args.hidden {
        HiddenMode::All
    } else if args.no_hidden {
        HiddenMode::Default
    } else if args.all {
        HiddenMode::All
    } else if args.almost_all {
        HiddenMode::AlmostAll
    } else {
        HiddenMode::Default
    };

    let follow = if args.follow_all {
        FollowMode::Always
    } else if args.follow_command_line {
        FollowMode::CommandLine
    } else if args.follow_none {
        FollowMode::Never
    } else {
        FollowMode::Never
    };

    let sort = resolve_sort(&args);
    let time_field = args.time_field.unwrap_or(TimeField::Mtime);
    let time_style = if args.full_time {
        TimeStyle::FullIso
    } else if let Some(style) = args.time_style.clone() {
        if let Some(stripped) = style.strip_prefix('+') {
            TimeStyle::Custom(stripped.to_string())
        } else {
            match style.as_str() {
                "full-iso" => TimeStyle::FullIso,
                "long-iso" => TimeStyle::LongIso,
                "iso" => TimeStyle::Iso,
                _ => TimeStyle::Custom(style),
            }
        }
    } else {
        TimeStyle::Default
    };

    let color = args.color.or(config.color).unwrap_or(ColorMode::Auto);
    let hyperlink = args.hyperlink.or(config.hyperlink).unwrap_or(HyperlinkMode::Auto);

    let quoting = if args.escape {
        QuotingStyle::Escape
    } else {
        args.quoting_style.unwrap_or(QuotingStyle::Literal)
    };

    if mode == Mode::Inspect && matches!(long, LongMode::None) {
        long = LongMode::Long;
    }

    let output = resolve_output_mode(&args, mode);
    validate_output_combo(&args, output)?;

    let filters = Filters::from_spec(FilterSpec {
        name: args.name.clone(),
        regex: args.regex,
        type_filter: args.type_filter.clone(),
        ext: args.ext.clone(),
        ext_exclude: args.ext_exclude.clone(),
        size: args.size.clone(),
        mtime: args.mtime.clone(),
        owner: args.owner.clone(),
        group: args.group.clone(),
        perm: args.perm.clone(),
    })?;

    let cache = args.cache.or(config.cache).unwrap_or_else(|| {
        if mode == Mode::Classic {
            CacheMode::Off
        } else {
            CacheMode::Memory
        }
    });

    let preview = args.preview.unwrap_or(PreviewMode::Off);
    let max_preview_bytes = args.max_preview_bytes.unwrap_or(4096);
    let max_preview_lines = args.max_preview_lines.unwrap_or(5);
    let max_preview_entries = args.max_preview_entries.unwrap_or(200);

    let diagnostics = args.diagnostics.unwrap_or_else(|| {
        if mode == Mode::Classic {
            DiagnosticsMode::Full
        } else {
            DiagnosticsMode::Short
        }
    });

    let pager = args.pager.or(config.pager).unwrap_or_else(|| {
        if mode == Mode::Classic {
            PagerMode::Never
        } else {
            PagerMode::Auto
        }
    });

    let threads = match args.threads.as_deref() {
        Some("auto") | None => None,
        Some(v) => Some(v.parse::<usize>().map_err(|_| anyhow!("invalid --threads"))?),
    };

    let io_queue = args.io_queue.unwrap_or(256);

    let modern_max_details_entries = config
        .modern
        .as_ref()
        .and_then(|m| m.max_details_entries)
        .unwrap_or(2000);

    Ok(Options {
        mode,
        compat,
        paths: if args.paths.is_empty() {
            vec![PathBuf::from(".")]
        } else {
            args.paths.clone()
        },
        layout,
        long,
        numeric_ids,
        human_readable: args.human_readable,
        block_size,
        inode: args.inode,
        blocks: args.blocks,
        indicator_style,
        show_hidden,
        list_dirs: args.list_dirs,
        recursive: args.recursive || mode == Mode::Tree,
        follow,
        follow_symlinks: args.follow_symlinks,
        max_depth: args.max_depth,
        prune: parse_prune(args.prune.as_deref()),
        sort,
        reverse: args.reverse,
        group_directories_first: if args.group_directories_first {
            true
        } else {
            config.group_directories_first.unwrap_or(mode != Mode::Classic)
        },
        time_field,
        time_style,
        color,
        hyperlink,
        quoting,
        output,
        format: args.format.clone(),
        stream: args.stream,
        watch: args.watch,
        interval: Duration::from_millis(args.interval_ms.unwrap_or(500)),
        budget: Duration::from_millis(args.budget_ms.unwrap_or(16)),
        max_stat: args.max_stat.unwrap_or(2048),
        filters,
        summary: args.summary,
        cache,
        preview,
        max_preview_bytes,
        max_preview_lines,
        max_preview_entries,
        diagnostics,
        pager,
        threads,
        io_queue,
        locale: args.locale.or(config.locale),
        dump_config: args.dump_config,
        explain: args.explain,
        modern_max_details_entries,
        generate_completions: args.generate_completions,
    })
}

fn resolve_mode(args: &CliArgs, config: &Config) -> Mode {
    if let Some(mode) = args.mode {
        return mode;
    }
    if args.compat || args.compat_mode.is_some() {
        return Mode::Classic;
    }
    if args.inspect {
        return Mode::Inspect;
    }
    if args.tree {
        return Mode::Tree;
    }
    if args.json || args.jsonl || args.null || args.format.is_some() {
        return Mode::Data;
    }
    config.mode.unwrap_or(Mode::Modern)
}

fn resolve_long_mode(args: &CliArgs) -> LongMode {
    if args.long_no_owner && args.long_no_group {
        return LongMode::LongNoOwnerNoGroup;
    }
    if args.long_no_owner {
        return LongMode::LongNoOwner;
    }
    if args.long_no_group {
        return LongMode::LongNoGroup;
    }
    if args.numeric_ids {
        return LongMode::LongNumeric;
    }
    if args.long {
        return LongMode::Long;
    }
    LongMode::None
}

fn resolve_indicator_style(args: &CliArgs) -> IndicatorStyle {
    if let Some(style) = args.indicator_style {
        return style;
    }
    if args.file_type_indicator {
        return IndicatorStyle::FileType;
    }
    if args.slash_dirs {
        return IndicatorStyle::Slash;
    }
    if args.classify {
        return IndicatorStyle::Classify;
    }
    IndicatorStyle::None
}

fn resolve_sort(args: &CliArgs) -> SortKey {
    if args.unsorted {
        return SortKey::None;
    }
    if args.sort_time {
        return SortKey::Time;
    }
    if args.sort_size {
        return SortKey::Size;
    }
    if args.sort_extension {
        return SortKey::Extension;
    }
    if args.sort_version {
        return SortKey::Version;
    }
    if let Some(sort) = args.sort {
        return sort;
    }
    SortKey::Name
}

fn resolve_output_mode(args: &CliArgs, mode: Mode) -> OutputMode {
    if args.json {
        return OutputMode::Json;
    }
    if args.jsonl {
        return OutputMode::Jsonl;
    }
    if args.null {
        return OutputMode::Null;
    }
    if args.format.is_some() {
        return OutputMode::Template;
    }
    if args.tree || mode == Mode::Tree {
        return OutputMode::Tree;
    }
    OutputMode::Classic
}

fn validate_output_combo(args: &CliArgs, output: OutputMode) -> Result<()> {
    if output == OutputMode::Null {
        if args.long || args.long_no_owner || args.long_no_group || args.numeric_ids {
            return Err(anyhow!("--null cannot be combined with -l/-g/-o/-n"));
        }
        if args.json || args.jsonl || args.format.is_some() || args.tree {
            return Err(anyhow!("--null cannot be combined with data/tree output"));
        }
    }
    Ok(())
}

fn parse_prune(value: Option<&str>) -> Vec<String> {
    value
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

impl Options {
    pub fn default_for_exit() -> Self {
        Options {
            mode: Mode::Classic,
            compat: None,
            paths: vec![],
            layout: None,
            long: LongMode::None,
            numeric_ids: false,
            human_readable: false,
            block_size: None,
            inode: false,
            blocks: false,
            indicator_style: IndicatorStyle::None,
            show_hidden: HiddenMode::Default,
            list_dirs: false,
            recursive: false,
            follow: FollowMode::Never,
            follow_symlinks: false,
            max_depth: None,
            prune: vec![],
            sort: SortKey::Name,
            reverse: false,
            group_directories_first: false,
            time_field: TimeField::Mtime,
            time_style: TimeStyle::Default,
            color: ColorMode::Never,
            hyperlink: HyperlinkMode::Never,
            quoting: QuotingStyle::Literal,
            output: OutputMode::Classic,
            format: None,
            stream: false,
            budget: Duration::from_millis(16),
            max_stat: 2048,
            filters: Filters::default(),
            summary: false,
            cache: CacheMode::Off,
            preview: PreviewMode::Off,
            max_preview_bytes: 4096,
            max_preview_lines: 5,
            max_preview_entries: 200,
            diagnostics: DiagnosticsMode::Full,
            pager: PagerMode::Never,
            threads: None,
            io_queue: 256,
            locale: None,
            dump_config: false,
            explain: false,
            modern_max_details_entries: 2000,
            generate_completions: None,
            watch: false,
            interval: Duration::from_millis(500),
        }
    }
}
