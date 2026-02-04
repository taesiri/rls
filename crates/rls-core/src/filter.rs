use crate::cli::FileTypeFilter;
use crate::entry::{Entry, EntryFileType, EntryMeta};
use crate::timeparse::{parse_mtime_spec, parse_size_spec, SizeSpec, TimeSpec};
use anyhow::{anyhow, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::Regex;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;
use users::{get_group_by_name, get_user_by_name};

#[derive(Debug, Default, Clone)]
pub struct Filters {
    pub name_glob: Option<GlobSet>,
    pub name_regex: Option<Regex>,
    pub type_filter: HashSet<FileTypeFilter>,
    pub ext_include: Option<HashSet<String>>,
    pub ext_exclude: Option<HashSet<String>>,
    pub size_specs: Vec<SizeSpec>,
    pub mtime_specs: Vec<TimeSpec>,
    pub owners: Vec<OwnerSpec>,
    pub groups: Vec<GroupSpec>,
    pub perms: Vec<PermSpec>,
}

#[derive(Debug, Clone)]
pub struct FilterSpec {
    pub name: Vec<String>,
    pub regex: bool,
    pub type_filter: Vec<FileTypeFilter>,
    pub ext: Option<String>,
    pub ext_exclude: Option<String>,
    pub size: Vec<String>,
    pub mtime: Vec<String>,
    pub owner: Vec<String>,
    pub group: Vec<String>,
    pub perm: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum OwnerSpec {
    Uid(u32),
    Name(String),
}

#[derive(Debug, Clone)]
pub enum GroupSpec {
    Gid(u32),
    Name(String),
}

#[derive(Debug, Clone)]
pub enum PermSpec {
    Exact(u32),
    Symbolic { who: PermWho, op: PermOp, bits: u32 },
}

#[derive(Debug, Clone, Copy)]
pub enum PermWho {
    User,
    Group,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub enum PermOp {
    Add,
    Remove,
    Set,
}

impl Filters {
    pub fn from_spec(spec: FilterSpec) -> Result<Self> {
        let name_glob = if !spec.name.is_empty() && !spec.regex {
            let mut builder = GlobSetBuilder::new();
            for pattern in &spec.name {
                builder.add(Glob::new(pattern).map_err(|e| anyhow!("invalid glob: {e}"))?);
            }
            Some(builder.build().map_err(|e| anyhow!("invalid glob set: {e}"))?)
        } else {
            None
        };

        let name_regex = if !spec.name.is_empty() && spec.regex {
            let combined = spec
                .name
                .iter()
                .map(|p| format!("({})", p))
                .collect::<Vec<_>>()
                .join("|");
            Some(Regex::new(&combined).map_err(|e| anyhow!("invalid regex: {e}"))?)
        } else {
            None
        };

        let type_filter = spec.type_filter.into_iter().collect::<HashSet<_>>();

        let ext_include = spec.ext.as_ref().map(parse_exts).filter(|s| !s.is_empty());
        let ext_exclude = spec
            .ext_exclude
            .as_ref()
            .map(parse_exts)
            .filter(|s| !s.is_empty());

        let mut size_specs = Vec::new();
        for value in &spec.size {
            size_specs.push(parse_size_spec(value)?);
        }

        let mut mtime_specs = Vec::new();
        for value in &spec.mtime {
            mtime_specs.push(parse_mtime_spec(value)?);
        }

        let mut owners = Vec::new();
        for value in &spec.owner {
            if let Ok(uid) = value.parse::<u32>() {
                owners.push(OwnerSpec::Uid(uid));
            } else if let Some(user) = get_user_by_name(value) {
                owners.push(OwnerSpec::Uid(user.uid()));
            } else {
                owners.push(OwnerSpec::Name(value.clone()));
            }
        }

        let mut groups = Vec::new();
        for value in &spec.group {
            if let Ok(gid) = value.parse::<u32>() {
                groups.push(GroupSpec::Gid(gid));
            } else if let Some(group) = get_group_by_name(value) {
                groups.push(GroupSpec::Gid(group.gid()));
            } else {
                groups.push(GroupSpec::Name(value.clone()));
            }
        }

        let mut perms = Vec::new();
        for value in &spec.perm {
            perms.push(parse_perm_spec(value)?);
        }

        Ok(Filters {
            name_glob,
            name_regex,
            type_filter,
            ext_include,
            ext_exclude,
            size_specs,
            mtime_specs,
            owners,
            groups,
            perms,
        })
    }

    pub fn matches(&self, entry: &Entry, meta: Option<&EntryMeta>) -> bool {
        if let Some(glob) = &self.name_glob {
            if !glob.is_match(entry.file_name()) {
                return false;
            }
        }
        if let Some(regex) = &self.name_regex {
            let name = entry.file_name().to_string_lossy();
            if !regex.is_match(&name) {
                return false;
            }
        }
        if !self.type_filter.is_empty() && !self.matches_type(entry, meta) {
            return false;
        }
        if let Some(exts) = &self.ext_include {
            let ext = entry.extension();
            if ext.is_empty() || !exts.contains(&ext) {
                return false;
            }
        }
        if let Some(exts) = &self.ext_exclude {
            let ext = entry.extension();
            if !ext.is_empty() && exts.contains(&ext) {
                return false;
            }
        }
        if !self.size_specs.is_empty() {
            let size = match meta {
                Some(m) => m.size,
                None => return false,
            };
            if !self.size_specs.iter().all(|spec| match spec {
                SizeSpec::Above(v) => size > *v,
                SizeSpec::Below(v) => size < *v,
                SizeSpec::Range(a, b) => size >= *a && size <= *b,
            }) {
                return false;
            }
        }
        if !self.mtime_specs.is_empty() {
            let mtime = match meta {
                Some(m) => m.mtime,
                None => return false,
            };
            let now = chrono::Local::now();
            if !self.mtime_specs.iter().all(|spec| match spec {
                TimeSpec::Since(dur) => mtime >= now - *dur,
                TimeSpec::Range(start, end) => mtime >= *start && mtime <= *end,
            }) {
                return false;
            }
        }
        if !self.owners.is_empty() {
            let meta = match meta {
                Some(m) => m,
                None => return false,
            };
            let user_name = meta.user.as_deref().unwrap_or("");
            if !self.owners.iter().any(|spec| match spec {
                OwnerSpec::Uid(uid) => *uid == meta.uid,
                OwnerSpec::Name(name) => name == user_name,
            }) {
                return false;
            }
        }
        if !self.groups.is_empty() {
            let meta = match meta {
                Some(m) => m,
                None => return false,
            };
            let group_name = meta.group.as_deref().unwrap_or("");
            if !self.groups.iter().any(|spec| match spec {
                GroupSpec::Gid(gid) => *gid == meta.gid,
                GroupSpec::Name(name) => name == group_name,
            }) {
                return false;
            }
        }
        if !self.perms.is_empty() {
            let meta = match meta {
                Some(m) => m,
                None => return false,
            };
            let mode = meta.mode & 0o777;
            if !self.perms.iter().all(|spec| perm_matches(mode, spec)) {
                return false;
            }
        }
        true
    }

    pub fn needs_metadata(&self) -> bool {
        !self.size_specs.is_empty()
            || !self.mtime_specs.is_empty()
            || !self.owners.is_empty()
            || !self.groups.is_empty()
            || !self.perms.is_empty()
    }

    fn matches_type(&self, entry: &Entry, meta: Option<&EntryMeta>) -> bool {
        let file_type = entry.file_type(meta);
        self.type_filter.iter().any(|t| match t {
            FileTypeFilter::F => file_type == EntryFileType::File,
            FileTypeFilter::D => file_type == EntryFileType::Dir,
            FileTypeFilter::L => file_type == EntryFileType::Symlink,
            FileTypeFilter::B => file_type == EntryFileType::BlockDevice,
            FileTypeFilter::C => file_type == EntryFileType::CharDevice,
            FileTypeFilter::P => file_type == EntryFileType::Fifo,
            FileTypeFilter::S => file_type == EntryFileType::Socket,
        })
    }
}

impl EntryFileType {
    pub fn from_path(path: &Path, meta: Option<&EntryMeta>) -> Self {
        if let Some(meta) = meta {
            return meta.file_type;
        }
        if let Ok(ft) = std::fs::symlink_metadata(path).map(|m| m.file_type()) {
            return EntryFileType::from_file_type(ft);
        }
        EntryFileType::Other
    }
}

fn parse_exts(value: &String) -> HashSet<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_perm_spec(value: &str) -> Result<PermSpec> {
    let trimmed = value.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        let mode = u32::from_str_radix(trimmed, 8)
            .map_err(|_| anyhow!("invalid perm: {value}"))?;
        return Ok(PermSpec::Exact(mode));
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() < 3 {
        return Err(anyhow!("invalid perm: {value}"));
    }
    let who = match chars[0] {
        'u' => PermWho::User,
        'g' => PermWho::Group,
        'o' => PermWho::Other,
        _ => return Err(anyhow!("invalid perm: {value}")),
    };
    let op = match chars[1] {
        '+' => PermOp::Add,
        '-' => PermOp::Remove,
        '=' => PermOp::Set,
        _ => return Err(anyhow!("invalid perm: {value}")),
    };
    let mut bits = 0u32;
    for c in &chars[2..] {
        match c {
            'r' => bits |= 4,
            'w' => bits |= 2,
            'x' => bits |= 1,
            _ => return Err(anyhow!("invalid perm: {value}")),
        }
    }
    Ok(PermSpec::Symbolic { who, op, bits })
}

fn perm_matches(mode: u32, spec: &PermSpec) -> bool {
    match spec {
        PermSpec::Exact(m) => mode & 0o777 == *m,
        PermSpec::Symbolic { who, op, bits } => {
            let shift = match who {
                PermWho::User => 6,
                PermWho::Group => 3,
                PermWho::Other => 0,
            };
            let mask = (*bits as u32) << shift;
            match op {
                PermOp::Add => mode & mask == mask,
                PermOp::Remove => mode & mask == 0,
                PermOp::Set => {
                    let field = (mode >> shift) & 0b111;
                    field == *bits as u32
                }
            }
        }
    }
}

pub trait EntryExt {
    fn file_name(&self) -> &OsStr;
    fn extension(&self) -> String;
    fn file_type(&self, meta: Option<&EntryMeta>) -> EntryFileType;
}

impl EntryExt for Entry {
    fn file_name(&self) -> &OsStr {
        self.file_name()
    }

    fn extension(&self) -> String {
        self.path()
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string()
    }

    fn file_type(&self, meta: Option<&EntryMeta>) -> EntryFileType {
        EntryFileType::from_path(self.path(), meta)
    }
}
