use crate::entry::EntryFileType;
use strip_ansi_escapes::strip;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn format_mode(mode: u32, file_type: EntryFileType) -> String {
    let mut s = String::with_capacity(10);
    s.push(match file_type {
        EntryFileType::Dir => 'd',
        EntryFileType::Symlink => 'l',
        EntryFileType::BlockDevice => 'b',
        EntryFileType::CharDevice => 'c',
        EntryFileType::Fifo => 'p',
        EntryFileType::Socket => 's',
        _ => '-',
    });
    let ur = mode & 0o400 != 0;
    let uw = mode & 0o200 != 0;
    let ux = mode & 0o100 != 0;
    let gr = mode & 0o040 != 0;
    let gw = mode & 0o020 != 0;
    let gx = mode & 0o010 != 0;
    let or = mode & 0o004 != 0;
    let ow = mode & 0o002 != 0;
    let ox = mode & 0o001 != 0;
    let suid = mode & 0o4000 != 0;
    let sgid = mode & 0o2000 != 0;
    let sticky = mode & 0o1000 != 0;

    s.push(if ur { 'r' } else { '-' });
    s.push(if uw { 'w' } else { '-' });
    s.push(exec_char(ux, suid, 's', 'S'));
    s.push(if gr { 'r' } else { '-' });
    s.push(if gw { 'w' } else { '-' });
    s.push(exec_char(gx, sgid, 's', 'S'));
    s.push(if or { 'r' } else { '-' });
    s.push(if ow { 'w' } else { '-' });
    s.push(exec_char(ox, sticky, 't', 'T'));
    s
}

fn exec_char(exec: bool, special: bool, on: char, off: char) -> char {
    match (exec, special) {
        (true, true) => on,
        (false, true) => off,
        (true, false) => 'x',
        (false, false) => '-',
    }
}

pub fn is_executable(mode: u32, file_type: EntryFileType) -> bool {
    file_type == EntryFileType::File && (mode & 0o111) != 0
}

pub fn display_width(value: &str) -> usize {
    let bytes = strip(value.as_bytes());
    let stripped = String::from_utf8_lossy(&bytes);
    stripped.graphemes(true).map(UnicodeWidthStr::width).sum()
}

pub fn human_size(value: u64) -> String {
    let units = ["B", "K", "M", "G", "T", "P", "E"];
    let mut size = value as f64;
    let mut idx = 0;
    while size >= 1024.0 && idx < units.len() - 1 {
        size /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{value}")
    } else {
        format!("{:.1}{}", size, units[idx])
    }
}
