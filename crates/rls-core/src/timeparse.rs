use anyhow::{anyhow, Result};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeSpec {
    Above(u64),
    Below(u64),
    Range(u64, u64),
}

#[derive(Debug, Clone)]
pub enum TimeSpec {
    Since(chrono::Duration),
    Range(DateTime<Local>, DateTime<Local>),
}

pub fn parse_block_size(value: &str) -> Result<u64> {
    parse_size_value(value).ok_or_else(|| anyhow!("invalid block size: {value}"))
}

pub fn parse_size_spec(value: &str) -> Result<SizeSpec> {
    if let Some(rest) = value.strip_prefix('+') {
        let size = parse_size_value(rest).ok_or_else(|| anyhow!("invalid size: {value}"))?;
        return Ok(SizeSpec::Above(size));
    }
    if let Some(rest) = value.strip_prefix('-') {
        let size = parse_size_value(rest).ok_or_else(|| anyhow!("invalid size: {value}"))?;
        return Ok(SizeSpec::Below(size));
    }
    if let Some((start, end)) = value.split_once("..") {
        let a = parse_size_value(start.trim()).ok_or_else(|| anyhow!("invalid size: {value}"))?;
        let b = parse_size_value(end.trim()).ok_or_else(|| anyhow!("invalid size: {value}"))?;
        return Ok(SizeSpec::Range(a, b));
    }
    let size = parse_size_value(value).ok_or_else(|| anyhow!("invalid size: {value}"))?;
    Ok(SizeSpec::Range(size, size))
}

pub fn parse_mtime_spec(value: &str) -> Result<TimeSpec> {
    let trimmed = value.trim();
    if let Some(duration) = parse_duration(trimmed) {
        return Ok(TimeSpec::Since(duration));
    }
    if let Some((start, end)) = trimmed.split_once("..") {
        let start = parse_datetime(start.trim())?;
        let end = parse_datetime(end.trim())?;
        return Ok(TimeSpec::Range(start, end));
    }
    Err(anyhow!("invalid mtime: {value}"))
}

fn parse_datetime(value: &str) -> Result<DateTime<Local>> {
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let dt = date.and_hms_opt(0, 0, 0).ok_or_else(|| anyhow!("invalid date"))?;
        return Ok(Local.from_local_datetime(&dt).single().ok_or_else(|| anyhow!("invalid date"))?);
    }
    let formats = ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"];
    for fmt in formats {
        if let Ok(dt) = NaiveDateTime::parse_from_str(value, fmt) {
            return Ok(Local.from_local_datetime(&dt).single().ok_or_else(|| anyhow!("invalid date"))?);
        }
    }
    Err(anyhow!("invalid date"))
}

fn parse_duration(value: &str) -> Option<chrono::Duration> {
    let mut chars = value.chars().peekable();
    let mut number = String::new();
    while let Some(c) = chars.peek() {
        if c.is_ascii_digit() {
            number.push(*c);
            chars.next();
        } else {
            break;
        }
    }
    if number.is_empty() {
        return None;
    }
    let unit: String = chars.collect();
    let n: i64 = number.parse().ok()?;
    match unit.as_str() {
        "d" => Some(chrono::Duration::days(n)),
        "h" => Some(chrono::Duration::hours(n)),
        "m" => Some(chrono::Duration::minutes(n)),
        _ => None,
    }
}

fn parse_size_value(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let mut chars = value.chars().peekable();
    let mut number = String::new();
    while let Some(c) = chars.peek() {
        if c.is_ascii_digit() || *c == '.' {
            number.push(*c);
            chars.next();
        } else {
            break;
        }
    }
    if number.is_empty() {
        return None;
    }
    let suffix: String = chars.collect::<String>().trim().to_string();
    let base: f64 = number.parse().ok()?;
    let multiplier = match suffix.to_lowercase().as_str() {
        "" => 1_f64,
        "b" => 1_f64,
        "k" | "kb" | "kib" => 1024_f64,
        "m" | "mb" | "mib" => 1024_f64.powi(2),
        "g" | "gb" | "gib" => 1024_f64.powi(3),
        "t" | "tb" | "tib" => 1024_f64.powi(4),
        "p" | "pb" | "pib" => 1024_f64.powi(5),
        "e" | "eb" | "eib" => 1024_f64.powi(6),
        _ => return None,
    };
    Some((base * multiplier).round() as u64)
}

