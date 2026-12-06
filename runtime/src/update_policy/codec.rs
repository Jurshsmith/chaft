use std::cmp::Ordering;

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::RuntimeError;

pub(crate) const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn update_err(message: impl Into<String>) -> RuntimeError {
    RuntimeError::UpdatePolicy(message.into())
}

pub(crate) fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(BASE64_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(BASE64_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64_ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64_ALPHABET[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_base64_val(byte: u8) -> Result<u8, RuntimeError> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(update_err("invalid base64 character")),
    }
}

pub(crate) fn decode_base64_strict(input: &str) -> Result<Vec<u8>, RuntimeError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return Err(update_err("invalid base64 length"));
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let num_chunks = bytes.len() / 4;
    for (idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == num_chunks;
        let a = decode_base64_val(chunk[0])?;
        let b = decode_base64_val(chunk[1])?;
        match (chunk[2], chunk[3]) {
            (b'=', b'=') => {
                if !is_last || (b & 0x0f) != 0 {
                    return Err(update_err("non-canonical base64 padding"));
                }
                out.push((a << 2) | (b >> 4));
            }
            (c_byte, b'=') => {
                if !is_last {
                    return Err(update_err("unexpected base64 padding before end"));
                }
                let c = decode_base64_val(c_byte)?;
                if (c & 0x03) != 0 {
                    return Err(update_err("non-canonical base64 padding"));
                }
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
            }
            (b'=', _) => return Err(update_err("malformed base64 padding")),
            (c_byte, d_byte) => {
                let c = decode_base64_val(c_byte)?;
                let d = decode_base64_val(d_byte)?;
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

pub(crate) fn decode_base64_64(input: &str, label: &str) -> Result<[u8; 64], RuntimeError> {
    let bytes = decode_base64_strict(input)
        .map_err(|err| update_err(format!("{label} has invalid base64: {err}")))?;
    bytes
        .try_into()
        .map_err(|_| update_err(format!("{label} must decode to 64 bytes")))
}

pub(crate) fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn decode_hex_32(raw: &str, label: &str) -> Result<[u8; 32], RuntimeError> {
    if raw.len() != 64 {
        return Err(update_err(format!("{label} must be 64 hex characters")));
    }
    let mut out = [0u8; 32];
    for (idx, pair) in raw.as_bytes().chunks_exact(2).enumerate() {
        let hi = decode_hex_nibble(pair[0], label)?;
        let lo = decode_hex_nibble(pair[1], label)?;
        out[idx] = (hi << 4) | lo;
    }
    Ok(out)
}

fn decode_hex_nibble(byte: u8, label: &str) -> Result<u8, RuntimeError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(update_err(format!("{label} contains non-hex character"))),
    }
}

pub(crate) fn parse_rfc3339_unix_secs(raw: &str, label: &str) -> Result<i64, RuntimeError> {
    let parsed = OffsetDateTime::parse(raw.trim(), &Rfc3339)
        .map_err(|err| update_err(format!("{label} must be valid RFC 3339 timestamp: {err}")))?;
    Ok(parsed.unix_timestamp())
}

pub(crate) fn format_rfc3339_unix_secs(secs: i64) -> Result<String, RuntimeError> {
    let dt = OffsetDateTime::from_unix_timestamp(secs)
        .map_err(|err| update_err(format!("invalid unix timestamp {secs}: {err}")))?;
    dt.format(&Rfc3339)
        .map_err(|err| update_err(format!("failed formatting timestamp: {err}")))
}

pub(crate) fn validate_trusted_https_url(raw: &str, label: &str) -> Result<(), RuntimeError> {
    let trimmed = raw.trim();
    if trimmed != raw || trimmed.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return Err(update_err(format!(
            "{label} contains invalid whitespace or control bytes"
        )));
    }
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| update_err(format!("{label} must use https://")))?;
    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(update_err(format!(
            "{label} has missing or unsafe authority"
        )));
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port))
            if !h.is_empty() && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) =>
        {
            h
        }
        _ => authority,
    }
    .to_ascii_lowercase();

    let trusted_host = host == "chaft.ai"
        || (host.len() > ".chaft.ai".len()
            && host.ends_with(".chaft.ai")
            && !host.starts_with('.'))
        || host == "objects.githubusercontent.com"
        || host == "release-assets.githubusercontent.com";

    if trusted_host {
        return Ok(());
    }

    if host == "github.com" {
        let lower_path = path_and_query.to_ascii_lowercase();
        let has_dotdot = lower_path.contains("..") || lower_path.contains("%2e%2e");
        if lower_path.starts_with("/jurshsmith/chaft/") && !has_dotdot {
            return Ok(());
        }
    }

    Err(update_err(format!(
        "{label} host/path is not trusted: {trimmed}"
    )))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreId {
    Numeric(String),
    AlphaNum(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemVer {
    pub(crate) major: u64,
    pub(crate) minor: u64,
    pub(crate) patch: u64,
    pub(crate) pre: Vec<PreId>,
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(lhs), Self::Numeric(rhs)) => {
                if lhs.len() != rhs.len() {
                    lhs.len().cmp(&rhs.len())
                } else {
                    lhs.cmp(rhs)
                }
            }
            (Self::Numeric(_), Self::AlphaNum(_)) => Ordering::Less,
            (Self::AlphaNum(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNum(lhs), Self::AlphaNum(rhs)) => lhs.cmp(rhs),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_decimal_no_leading_zeros(s: &str, label: &str) -> Result<u64, RuntimeError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) || (s.len() > 1 && s.starts_with('0'))
    {
        return Err(update_err(format!(
            "{label} contains invalid numeric segment '{s}'"
        )));
    }
    s.parse::<u64>()
        .map_err(|_| update_err(format!("{label} numeric segment overflow '{s}'")))
}

pub(crate) fn parse_semver(raw: &str, label: &str) -> Result<SemVer, RuntimeError> {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or_else(|| raw.trim());
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre_str) = match without_build.split_once('-') {
        Some((c, p)) => {
            if p.is_empty() {
                return Err(update_err(format!("{label} has empty prerelease segment")));
            }
            (c, Some(p))
        }
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts
        .next()
        .ok_or_else(|| update_err(format!("{label} missing major version")))?;
    let minor = parts
        .next()
        .ok_or_else(|| update_err(format!("{label} missing minor version")))?;
    let patch = parts
        .next()
        .ok_or_else(|| update_err(format!("{label} missing patch version")))?;
    if parts.next().is_some() {
        return Err(update_err(format!(
            "{label} has extra version components: {raw}"
        )));
    }
    let major = parse_decimal_no_leading_zeros(major, label)?;
    let minor = parse_decimal_no_leading_zeros(minor, label)?;
    let patch = parse_decimal_no_leading_zeros(patch, label)?;

    let mut pre = Vec::new();
    if let Some(pre_str) = pre_str {
        for ident in pre_str.split('.') {
            if ident.is_empty()
                || !ident
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(update_err(format!(
                    "{label} has invalid prerelease identifier '{ident}'"
                )));
            }
            if ident.bytes().all(|b| b.is_ascii_digit()) {
                if ident.len() > 1 && ident.starts_with('0') {
                    return Err(update_err(format!(
                        "{label} numeric prerelease has leading zero '{ident}'"
                    )));
                }
                pre.push(PreId::Numeric(ident.to_owned()));
            } else {
                pre.push(PreId::AlphaNum(ident.to_owned()));
            }
        }
    }

    Ok(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub(crate) fn validate_semver_range(range: &str, label: &str) -> Result<(), RuntimeError> {
    let version = SemVer {
        major: 0,
        minor: 0,
        patch: 0,
        pre: Vec::new(),
    };
    let _ = semver_matches_range(&version, range, label)?;
    Ok(())
}

pub(crate) fn semver_matches_range(
    version: &SemVer,
    range: &str,
    label: &str,
) -> Result<bool, RuntimeError> {
    let clauses: Vec<&str> = range
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if clauses.is_empty() {
        return Err(update_err(format!("{label} must not be empty")));
    }
    let mut matched = true;
    for clause in clauses {
        let (op, ver_str) = if let Some(rest) = clause.strip_prefix("<=") {
            ("<=", rest)
        } else if let Some(rest) = clause.strip_prefix(">=") {
            (">=", rest)
        } else if let Some(rest) = clause.strip_prefix('<') {
            ("<", rest)
        } else if let Some(rest) = clause.strip_prefix('>') {
            (">", rest)
        } else if let Some(rest) = clause.strip_prefix('=') {
            ("=", rest)
        } else {
            ("=", clause)
        };
        let bound = parse_semver(ver_str.trim(), label)?;
        let clause_ok = match op {
            "<=" => version <= &bound,
            ">=" => version >= &bound,
            "<" => version < &bound,
            ">" => version > &bound,
            "=" => version == &bound,
            _ => false,
        };
        if !clause_ok {
            matched = false;
        }
    }
    Ok(matched)
}

pub(crate) fn compare_os_versions(current: &str, minimum: &str) -> Result<Ordering, RuntimeError> {
    let lhs = parse_os_version(current, "currentOsVersion")?;
    let rhs = parse_os_version(minimum, "minimumOsVersion")?;
    let len = lhs.len().max(rhs.len());
    for idx in 0..len {
        let a = *lhs.get(idx).unwrap_or(&0);
        let b = *rhs.get(idx).unwrap_or(&0);
        match a.cmp(&b) {
            Ordering::Equal => continue,
            non_eq => return Ok(non_eq),
        }
    }
    Ok(Ordering::Equal)
}

fn parse_os_version(raw: &str, label: &str) -> Result<Vec<u64>, RuntimeError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(update_err(format!("{label} must not be empty")));
    }
    let mut out = Vec::new();
    for part in trimmed.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(update_err(format!(
                "{label} has invalid component '{part}'"
            )));
        }
        out.push(
            part.parse::<u64>()
                .map_err(|_| update_err(format!("{label} component overflow '{part}'")))?,
        );
    }
    Ok(out)
}
