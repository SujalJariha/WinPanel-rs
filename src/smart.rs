use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
pub enum SmartAction {
    OpenExternal { label: &'static str, target: String },
    CopyValue { label: &'static str, value: String },
}

#[derive(Debug, Clone)]
pub struct SmartDetection {
    pub badge: &'static str,
    pub swatch: Option<[u8; 4]>,
    pub actions: Vec<SmartAction>,
}

pub fn detect(text: &str) -> Option<SmartDetection> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(d) = detect_color(trimmed) {
        return Some(d);
    }
    if let Some(d) = detect_url(trimmed) {
        return Some(d);
    }
    if let Some(d) = detect_email(trimmed) {
        return Some(d);
    }
    if let Some(d) = detect_json(trimmed) {
        return Some(d);
    }
    if let Some(d) = detect_local_path(trimmed) {
        return Some(d);
    }
    if let Some(d) = detect_phone(trimmed) {
        return Some(d);
    }

    None
}

pub fn open_external(target: &str) {
    let owned = target.to_owned();
    std::thread::spawn(move || {
        let _ = Command::new("xdg-open").arg(owned).spawn();
    });
}

fn detect_color(s: &str) -> Option<SmartDetection> {
    let rgba = parse_hex_color(s).or_else(|| parse_rgb_color(s))?;
    let [r, g, b, a] = rgba;

    let hex = if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    };
    let rgb = if a == 255 {
        format!("rgb({r}, {g}, {b})")
    } else {
        format!("rgba({r}, {g}, {b}, {:.2})", f32::from(a) / 255.0)
    };

    Some(SmartDetection {
        badge: "Color",
        swatch: Some(rgba),
        actions: vec![
            SmartAction::CopyValue {
                label: "HEX",
                value: hex,
            },
            SmartAction::CopyValue {
                label: "RGB",
                value: rgb,
            },
        ],
    })
}

fn parse_hex_color(s: &str) -> Option<[u8; 4]> {
    let hex = s.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let val = |slice: &str| u8::from_str_radix(slice, 16).ok();
    match hex.len() {
        3 => {
            let r = val(&hex[0..1])? * 17;
            let g = val(&hex[1..2])? * 17;
            let b = val(&hex[2..3])? * 17;
            Some([r, g, b, 255])
        }
        4 => {
            let r = val(&hex[0..1])? * 17;
            let g = val(&hex[1..2])? * 17;
            let b = val(&hex[2..3])? * 17;
            let a = val(&hex[3..4])? * 17;
            Some([r, g, b, a])
        }
        6 => Some([val(&hex[0..2])?, val(&hex[2..4])?, val(&hex[4..6])?, 255]),
        8 => Some([
            val(&hex[0..2])?,
            val(&hex[2..4])?,
            val(&hex[4..6])?,
            val(&hex[6..8])?,
        ]),
        _ => None,
    }
}

fn parse_rgb_color(s: &str) -> Option<[u8; 4]> {
    let lower = s.to_lowercase();
    let inner = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))?
        .strip_suffix(')')?;

    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }

    let r: u8 = parts[0].parse().ok()?;
    let g: u8 = parts[1].parse().ok()?;
    let b: u8 = parts[2].parse().ok()?;
    let a: u8 = if let Some(alpha_str) = parts.get(3) {
        let f: f32 = alpha_str.parse().ok()?;
        if f <= 1.0 {
            (f.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            f.clamp(0.0, 255.0).round() as u8
        }
    } else {
        255
    };

    Some([r, g, b, a])
}

fn detect_url(s: &str) -> Option<SmartDetection> {
    let raw = s.split_whitespace().find_map(|tok| {
        let cleaned = tok
            .trim_start_matches(['(', '<', '[', '{', '"', '\''])
            .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '>', ']', '"', '\'']);
        let lower = cleaned.to_lowercase();
        if (lower.starts_with("https://")
            || lower.starts_with("http://")
            || lower.starts_with("www."))
            && cleaned.contains('.')
            && cleaned.len() > 8
        {
            Some(cleaned.to_owned())
        } else {
            None
        }
    })?;

    let full_url = if raw.to_lowercase().starts_with("www.") {
        format!("https://{raw}")
    } else {
        raw.clone()
    };

    let mut actions = vec![SmartAction::OpenExternal {
        label: "Open",
        target: full_url.clone(),
    }];

    if let Some(cleaned) = strip_tracking_params(&full_url) {
        actions.push(SmartAction::CopyValue {
            label: "Clean URL",
            value: cleaned,
        });
    } else if s.len() > raw.len() + 4 {
        actions.push(SmartAction::CopyValue {
            label: "Copy URL",
            value: full_url,
        });
    }

    Some(SmartDetection {
        badge: "Link",
        swatch: None,
        actions,
    })
}

fn strip_tracking_params(url: &str) -> Option<String> {
    let (base, rest) = url.split_once('?')?;
    let (query, frag) = match rest.split_once('#') {
        Some((q, f)) => (q, Some(f)),
        None => (rest, None),
    };

    let mut kept = Vec::new();
    let mut removed = false;
    for pair in query.split('&') {
        let key = pair.split('=').next().unwrap_or("").to_lowercase();
        if key.starts_with("utm_")
            || matches!(
                key.as_str(),
                "fbclid" | "gclid" | "igsh" | "si" | "mc_cid" | "mc_eid"
            )
        {
            removed = true;
        } else if !pair.is_empty() {
            kept.push(pair);
        }
    }

    if !removed {
        return None;
    }

    let mut out = base.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

fn detect_email(s: &str) -> Option<SmartDetection> {
    let email = s.split_whitespace().find_map(|tok| {
        let cleaned = tok.trim_matches(['<', '>', '(', ')', ',', ';', ':', '"', '\'']);
        if is_valid_email(cleaned) {
            Some(cleaned.to_owned())
        } else {
            None
        }
    })?;

    let mut actions = vec![SmartAction::OpenExternal {
        label: "Mail",
        target: format!("mailto:{email}"),
    }];
    if s.len() > email.len() + 4 {
        actions.push(SmartAction::CopyValue {
            label: "Copy Email",
            value: email,
        });
    }

    Some(SmartDetection {
        badge: "Email",
        swatch: None,
        actions,
    })
}

fn is_valid_email(s: &str) -> bool {
    if s.contains("://") || s.len() > 254 {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains("..")
    {
        return false;
    }
    let valid_local = local
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'));
    let valid_domain = domain
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    let tld_ok = domain
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic()));

    valid_local && valid_domain && tld_ok
}

fn detect_json(s: &str) -> Option<SmartDetection> {
    if s.len() > 200_000 {
        return None;
    }
    if !(s.starts_with('{') && s.ends_with('}') || s.starts_with('[') && s.ends_with(']')) {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(s).ok()?;
    let pretty = serde_json::to_string_pretty(&val).ok()?;
    let compact = serde_json::to_string(&val).ok()?;

    Some(SmartDetection {
        badge: "JSON",
        swatch: None,
        actions: vec![
            SmartAction::CopyValue {
                label: "Pretty",
                value: pretty,
            },
            SmartAction::CopyValue {
                label: "Minify",
                value: compact,
            },
        ],
    })
}

fn detect_local_path(s: &str) -> Option<SmartDetection> {
    if s.contains('\n') || s.len() > 512 {
        return None;
    }
    let path = if let Some(rest) = s.strip_prefix("~/") {
        dirs::home_dir()?.join(rest)
    } else if s.starts_with('/') {
        PathBuf::from(s)
    } else {
        return None;
    };

    if !path.exists() {
        return None;
    }

    let badge = if path.is_dir() { "Folder" } else { "File" };
    Some(SmartDetection {
        badge,
        swatch: None,
        actions: vec![SmartAction::OpenExternal {
            label: "Open",
            target: path.to_string_lossy().into_owned(),
        }],
    })
}

fn detect_phone(s: &str) -> Option<SmartDetection> {
    if s.contains('\n') || !(8..=24).contains(&s.len()) {
        return None;
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b' ' | b'(' | b')' | b'.'))
    {
        return None;
    }
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if !(8..=15).contains(&digits.len()) {
        return None;
    }
    let clean = if s.starts_with('+') {
        format!("+{digits}")
    } else {
        digits
    };

    Some(SmartDetection {
        badge: "Phone",
        swatch: None,
        actions: vec![
            SmartAction::CopyValue {
                label: "Digits",
                value: clean.clone(),
            },
            SmartAction::OpenExternal {
                label: "Call",
                target: format!("tel:{clean}"),
            },
        ],
    })
}