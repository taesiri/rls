use crate::cli::{FollowMode, TimeField, TimeStyle};
use crate::util::{format_mode, is_executable};
use anyhow::Result;
use chrono::{DateTime, Local, TimeZone};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirEntry, Metadata};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFileType {
    File,
    Dir,
    Symlink,
    BlockDevice,
    CharDevice,
    Fifo,
    Socket,
    Other,
}

#[derive(Debug, Clone)]
pub struct Entry {
    path: PathBuf,
    file_name: OsString,
    file_type: Option<std::fs::FileType>,
    meta: Option<EntryMeta>,
}

#[derive(Debug, Clone)]
pub struct EntryMeta {
    pub mode: u32,
    pub nlink: u64,
    pub uid: u32,
    pub gid: u32,
    pub user: Option<String>,
    pub group: Option<String>,
    pub size: u64,
    pub blocks: u64,
    pub inode: u64,
    pub dev: u64,
    pub rdev: u64,
    pub dev_major: u64,
    pub dev_minor: u64,
    pub atime: DateTime<Local>,
    pub mtime: DateTime<Local>,
    pub ctime: DateTime<Local>,
    pub birth: Option<DateTime<Local>>,
    pub link_target: Option<PathBuf>,
    pub is_symlink: bool,
    pub file_type: EntryFileType,
    pub perm_string: String,
    pub has_acl: bool,
    pub has_xattr: bool,
    pub is_exec: bool,
}

impl Entry {
    pub fn from_dir_entry(entry: DirEntry) -> Result<Self> {
        let path = entry.path();
        let file_name = entry.file_name();
        let file_type = entry.file_type().ok();
        Ok(Self {
            path,
            file_name,
            file_type,
            meta: None,
        })
    }

    pub fn from_path(path: PathBuf) -> Result<Self> {
        let file_name = path
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_else(|| path.as_os_str().to_os_string());
        let file_type = fs::symlink_metadata(&path).ok().map(|m| m.file_type());
        Ok(Self {
            path,
            file_name,
            file_type,
            meta: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn file_name(&self) -> &OsStr {
        &self.file_name
    }

    pub fn file_type_hint(&self) -> Option<std::fs::FileType> {
        self.file_type
    }

    pub fn meta(&mut self, follow: bool) -> Result<&EntryMeta> {
        if self.meta.is_none() {
            let meta = load_meta(&self.path, follow)?;
            self.meta = Some(meta);
        }
        Ok(self.meta.as_ref().unwrap())
    }

    pub fn meta_cached(&self) -> Option<&EntryMeta> {
        self.meta.as_ref()
    }
}

pub fn load_meta(path: &Path, follow: bool) -> Result<EntryMeta> {
    let metadata = if follow {
        fs::metadata(path)?
    } else {
        fs::symlink_metadata(path)?
    };
    Ok(build_meta(path, &metadata))
}

pub fn build_meta(path: &Path, metadata: &Metadata) -> EntryMeta {
    #[cfg(unix)]
    let (mode, nlink, uid, gid, size, blocks, inode, dev, rdev) = {
        use std::os::unix::fs::MetadataExt;
        (
            metadata.mode(),
            metadata.nlink(),
            metadata.uid(),
            metadata.gid(),
            metadata.size(),
            metadata.blocks(),
            metadata.ino(),
            metadata.dev(),
            metadata.rdev(),
        )
    };
    #[cfg(not(unix))]
    let (mode, nlink, uid, gid, size, blocks, inode, dev, rdev) =
        (0, 0, 0, 0, metadata.len(), 0, 0, 0, 0);

    let (dev_major, dev_minor) = if rdev != 0 {
        major_minor(rdev)
    } else {
        (0, 0)
    };

    let file_type = EntryFileType::from_metadata(metadata);
    let perm_string = format_mode(mode, file_type);
    let is_exec = is_executable(mode, file_type);
    let is_symlink = metadata.file_type().is_symlink();

    #[cfg(unix)]
    let (atime, mtime, ctime) = {
        use std::os::unix::fs::MetadataExt;
        let atime = Local
            .timestamp_opt(metadata.atime(), metadata.atime_nsec() as u32)
            .single()
            .unwrap_or_else(|| Local.timestamp_opt(0, 0).single().unwrap());
        let mtime = Local
            .timestamp_opt(metadata.mtime(), metadata.mtime_nsec() as u32)
            .single()
            .unwrap_or_else(|| Local.timestamp_opt(0, 0).single().unwrap());
        let ctime = Local
            .timestamp_opt(metadata.ctime(), metadata.ctime_nsec() as u32)
            .single()
            .unwrap_or_else(|| Local.timestamp_opt(0, 0).single().unwrap());
        (atime, mtime, ctime)
    };
    #[cfg(not(unix))]
    let (atime, mtime, ctime) = (
        to_local_time(metadata.accessed().ok()),
        to_local_time(metadata.modified().ok()),
        to_local_time(metadata.created().ok()),
    );
    let birth = metadata.created().ok().map(DateTime::<Local>::from);
    let link_target = if is_symlink { fs::read_link(path).ok() } else { None };

    let (has_acl, has_xattr) = detect_acl_xattr(path);

    EntryMeta {
        mode,
        nlink,
        uid,
        gid,
        user: users::get_user_by_uid(uid).map(|u| u.name().to_string_lossy().to_string()),
        group: users::get_group_by_gid(gid).map(|g| g.name().to_string_lossy().to_string()),
        size,
        blocks,
        inode,
        dev,
        rdev,
        dev_major,
        dev_minor,
        atime,
        mtime,
        ctime,
        birth,
        link_target,
        is_symlink,
        file_type,
        perm_string,
        has_acl,
        has_xattr,
        is_exec,
    }
}

fn to_local_time(time: Option<std::time::SystemTime>) -> DateTime<Local> {
    match time {
        Some(t) => DateTime::<Local>::from(t),
        None => Local.timestamp_opt(0, 0).single().unwrap(),
    }
}

impl EntryFileType {
    pub fn from_metadata(metadata: &Metadata) -> Self {
        let ft = metadata.file_type();
        EntryFileType::from_file_type(ft)
    }

    pub fn from_file_type(ft: std::fs::FileType) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileTypeExt;
            if ft.is_dir() {
                return EntryFileType::Dir;
            }
            if ft.is_symlink() {
                return EntryFileType::Symlink;
            }
            if ft.is_file() {
                return EntryFileType::File;
            }
            if ft.is_block_device() {
                return EntryFileType::BlockDevice;
            }
            if ft.is_char_device() {
                return EntryFileType::CharDevice;
            }
            if ft.is_fifo() {
                return EntryFileType::Fifo;
            }
            if ft.is_socket() {
                return EntryFileType::Socket;
            }
        }
        if ft.is_dir() {
            return EntryFileType::Dir;
        }
        if ft.is_file() {
            return EntryFileType::File;
        }
        if ft.is_symlink() {
            return EntryFileType::Symlink;
        }
        EntryFileType::Other
    }
}

#[cfg(unix)]
fn major_minor(dev: u64) -> (u64, u64) {
    let major = (dev >> 24) & 0xff;
    let minor = dev & 0xffffff;
    (major, minor)
}

#[cfg(not(unix))]
fn major_minor(_dev: u64) -> (u64, u64) {
    (0, 0)
}

fn detect_acl_xattr(path: &Path) -> (bool, bool) {
    #[cfg(unix)]
    {
        if let Ok(list) = xattr::list(path) {
            let mut has_xattr = false;
            let mut has_acl = false;
            for attr in list {
                let name = attr.to_string_lossy();
                has_xattr = true;
                if name == "system.posix_acl_access" || name == "system.posix_acl_default" {
                    has_acl = true;
                }
            }
            return (has_acl, has_xattr);
        }
    }
    (false, false)
}

pub fn format_time(meta: &EntryMeta, field: TimeField, style: &TimeStyle) -> String {
    let time = match field {
        TimeField::Atime => meta.atime,
        TimeField::Ctime => meta.ctime,
        TimeField::Mtime => meta.mtime,
        TimeField::Birth => meta.birth.unwrap_or(meta.mtime),
    };
    match style {
        TimeStyle::FullIso => time.format("%Y-%m-%d %H:%M:%S%.f %z").to_string(),
        TimeStyle::LongIso => time.format("%Y-%m-%d %H:%M").to_string(),
        TimeStyle::Iso => time.format("%Y-%m-%d").to_string(),
        TimeStyle::Custom(fmt) => time.format(fmt).to_string(),
        TimeStyle::Default => default_time_format(time),
    }
}

fn default_time_format(time: DateTime<Local>) -> String {
    let now = Local::now();
    let six_months = chrono::Duration::days(180);
    if (now - time).num_seconds().abs() > six_months.num_seconds() {
        time.format("%b %e  %Y").to_string()
    } else {
        time.format("%b %e %H:%M").to_string()
    }
}

pub fn follow_for_path(path: &Path, follow: FollowMode, is_command_line: bool) -> bool {
    match follow {
        FollowMode::Always => true,
        FollowMode::Never => false,
        FollowMode::CommandLine => is_command_line && is_symlink(path),
    }
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

pub fn resolve_time_field(meta: &EntryMeta, field: TimeField) -> DateTime<Local> {
    match field {
        TimeField::Atime => meta.atime,
        TimeField::Ctime => meta.ctime,
        TimeField::Mtime => meta.mtime,
        TimeField::Birth => meta.birth.unwrap_or(meta.mtime),
    }
}

pub fn resolve_time_value(meta: &EntryMeta, field: TimeField) -> i64 {
    resolve_time_field(meta, field).timestamp()
}

pub fn to_entry_file_type(entry: &Entry, meta: Option<&EntryMeta>) -> EntryFileType {
    if let Some(meta) = meta {
        return meta.file_type;
    }
    if let Some(ft) = entry.file_type_hint() {
        return EntryFileType::from_file_type(ft);
    }
    EntryFileType::Other
}
