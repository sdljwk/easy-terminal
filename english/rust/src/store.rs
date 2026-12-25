//! Embedded JSON packs, user packs, project-local .lx-en.json discovery, custom dict, notebook & history.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::{self, Value};

pub const DEFAULT_HOTKEYS: &[&str] = &["alt+k"];

const EMBEDDED_PACKS: &[(&str, &str)] = &[
    ("core", include_str!("../../packs/core.json")),
    ("cloud", include_str!("../../packs/cloud.json")),
    ("dev", include_str!("../../packs/dev.json")),
    ("data", include_str!("../../packs/data.json")),
    ("media", include_str!("../../packs/media.json")),
    ("shell", include_str!("../../packs/shell.json")),
    ("remote", include_str!("../../packs/remote.json")),
    ("diagnostics", include_str!("../../packs/diagnostics.json")),
    ("monitor", include_str!("../../packs/monitor.json")),
    ("gaming", include_str!("../../packs/gaming.json")),
    ("graphics", include_str!("../../packs/graphics.json")),
    ("files", include_str!("../../packs/files.json")),
];

pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    env::var_os("LX_EN_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local").join("share").join("lx-en"))
}

pub fn cache_file() -> PathBuf {
    data_dir().join("ai_cache.json")
}

pub fn notebook_file() -> PathBuf {
    data_dir().join("notebook.json")
}

pub fn custom_dict_file() -> PathBuf {
    data_dir().join("custom_dict.json")
}

pub fn config_file() -> PathBuf {
    data_dir().join("config.json")
}

pub fn hotkeys_sh_file() -> PathBuf {
    data_dir().join("hotkeys.sh")
}

pub fn user_packs_dir() -> PathBuf {
    data_dir().join("packs")
}

pub fn load_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    json::parse(&text).ok()
}

pub fn save_json(path: &Path, val: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, val.to_json_pretty()).map_err(|e| format!("write tmp: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename tmp: {e}"))?;
    Ok(())
}

pub fn load_config() -> Value {
    match load_json(&config_file()) {
        Some(v) if v.as_object().is_some() => v,
        _ => Value::empty_object(),
    }
}

pub fn get_disabled_packs() -> BTreeSet<String> {
    let cfg = load_config();
    let mut set = BTreeSet::new();
    if let Some(arr) = cfg.get("disabled_packs").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                set.insert(s.to_ascii_lowercase());
            }
        }
    }
    set
}

pub fn set_pack_enabled(name: &str, enabled: bool) {
    let mut cfg = load_config();
    let mut disabled = get_disabled_packs();
    let key = name.trim().to_ascii_lowercase();
    if enabled {
        disabled.remove(&key);
    } else {
        disabled.insert(key);
    }
    let arr: Vec<Value> = disabled.into_iter().map(Value::Str).collect();
    if let Some(obj) = cfg.as_object_mut() {
        obj.insert("disabled_packs".to_string(), Value::Array(arr));
    }
    let _ = save_json(&config_file(), &cfg);
}

#[derive(Debug, Clone)]
pub struct PackSummary {
    pub name: String,
    pub source: &'static str,
    pub enabled: bool,
    pub description: String,
    pub version: String,
    pub commands: usize,
    pub aliases: usize,
    pub danger: usize,
}

fn discover_embedded_packs() -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for &(fallback_name, raw) in EMBEDDED_PACKS {
        if let Ok(data) = json::parse(raw) {
            let name = data
                .get_str("name")
                .unwrap_or(fallback_name)
                .to_ascii_lowercase();
            out.push((name, data));
        }
    }
    out
}

fn discover_user_packs() -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let dir = user_packs_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        paths.sort();
        for pf in paths {
            if let Some(data) = load_json(&pf) {
                if data.as_object().is_some() {
                    let stem = pf.file_stem().and_then(|s| s.to_str()).unwrap_or("custom");
                    let name = data.get_str("name").unwrap_or(stem).to_ascii_lowercase();
                    out.push((name, data));
                }
            }
        }
    }
    out
}

pub fn list_all_packs() -> Vec<PackSummary> {
    let disabled = get_disabled_packs();
    let mut items = Vec::new();
    for (source, list) in [
        ("builtin", discover_embedded_packs()),
        ("user", discover_user_packs()),
    ] {
        for (name, data) in list {
            let enabled = name == "core" || !disabled.contains(&name);
            items.push(PackSummary {
                name,
                source,
                enabled,
                description: data.get_str("description").unwrap_or("").to_string(),
                version: data.get_str("version").unwrap_or("1.0.0").to_string(),
                commands: data
                    .get("commands")
                    .and_then(|v| v.as_object())
                    .map(|m| m.len())
                    .unwrap_or(0),
                aliases: data
                    .get("aliases")
                    .and_then(|v| v.as_object())
                    .map(|m| m.len())
                    .unwrap_or(0),
                danger: data
                    .get("danger_patterns")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0),
            });
        }
    }
    items
}

pub fn find_project_local_dict(start_dir: Option<&Path>) -> Option<PathBuf> {
    let mut cur = match start_dir {
        Some(p) => fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()),
        None => env::current_dir().ok()?,
    };
    loop {
        let candidate = cur.join(".lx-en.json");
        if candidate.is_file() {
            return Some(candidate);
        }
        if cur.join(".git").exists() {
            break;
        }
        match cur.parent() {
            Some(parent) if parent != cur => cur = parent.to_path_buf(),
            _ => break,
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct CmdEntry {
    pub etymology: String,
    pub desc: String,
    pub history: Option<String>,
    pub case_tip: Option<String>,
    pub flags: BTreeMap<String, (String, String)>,
    pub flag_order: Vec<String>,
    pub examples: Vec<(String, String)>,
}

impl CmdEntry {
    pub fn from_json(v: &Value, fallback_name: &str) -> Self {
        let mut flags = BTreeMap::new();
        let mut flag_order = Vec::new();
        if let Some(fobj) = v.get("flags").and_then(|x| x.as_object()) {
            for (fk, fv) in fobj {
                if let Some(arr) = fv.as_array() {
                    if arr.len() >= 2 {
                        let en = arr[0].as_str().unwrap_or("").to_string();
                        let desc = arr[1].as_str().unwrap_or("").to_string();
                        if !flags.contains_key(fk) {
                            flag_order.push(fk.clone());
                        }
                        flags.insert(fk.clone(), (en, desc));
                    }
                }
            }
        }
        let mut examples = Vec::new();
        if let Some(arr) = v.get("examples").and_then(|x| x.as_array()) {
            for item in arr {
                if let Some(pair) = item.as_array() {
                    if pair.len() >= 2 {
                        examples.push((
                            pair[0].as_str().unwrap_or("").to_string(),
                            pair[1].as_str().unwrap_or("").to_string(),
                        ));
                    } else if let Some(s) = pair.first().and_then(|x| x.as_str()) {
                        examples.push((s.to_string(), String::new()));
                    }
                } else if let Some(s) = item.as_str() {
                    examples.push((s.to_string(), String::new()));
                }
            }
        }
        let case_tip = v
            .get_str("case_tip")
            .or_else(|| v.get_str("case_rule"))
            .map(|s| s.to_string());
        Self {
            etymology: v.get_str("etymology").unwrap_or(fallback_name).to_string(),
            desc: v.get_str("desc").unwrap_or("").to_string(),
            history: v.get_str("history").map(|s| s.to_string()),
            case_tip,
            flags,
            flag_order,
            examples,
        }
    }

    pub fn merge_from(&mut self, custom: &Value) {
        if let Some(s) = custom.get_str("etymology") {
            if !s.is_empty() {
                self.etymology = s.to_string();
            }
        }
        if let Some(s) = custom.get_str("desc") {
            if !s.is_empty() {
                self.desc = s.to_string();
            }
        }
        if let Some(s) = custom.get_str("history") {
            if !s.is_empty() {
                self.history = Some(s.to_string());
            }
        }
        if let Some(s) = custom
            .get_str("case_tip")
            .or_else(|| custom.get_str("case_rule"))
        {
            if !s.is_empty() {
                self.case_tip = Some(s.to_string());
            }
        }
        if let Some(fobj) = custom.get("flags").and_then(|x| x.as_object()) {
            for (fk, fv) in fobj {
                if let Some(arr) = fv.as_array() {
                    if arr.len() >= 2 {
                        let en = arr[0].as_str().unwrap_or("").to_string();
                        let desc = arr[1].as_str().unwrap_or("").to_string();
                        if !self.flags.contains_key(fk) {
                            self.flag_order.push(fk.clone());
                        }
                        self.flags.insert(fk.clone(), (en, desc));
                    }
                }
            }
        }
        if let Some(arr) = custom.get("examples").and_then(|x| x.as_array()) {
            if !arr.is_empty() {
                self.examples.clear();
                for item in arr {
                    if let Some(pair) = item.as_array() {
                        if pair.len() >= 2 {
                            self.examples.push((
                                pair[0].as_str().unwrap_or("").to_string(),
                                pair[1].as_str().unwrap_or("").to_string(),
                            ));
                        }
                    } else if let Some(s) = item.as_str() {
                        self.examples.push((s.to_string(), String::new()));
                    }
                }
            }
        }
    }
}

pub struct RuntimeBundle {
    pub common_flags: BTreeMap<String, (String, String)>,
    pub case_rules: BTreeMap<String, String>,
    pub danger_patterns: Vec<(String, String)>,
    pub commands: BTreeMap<String, CmdEntry>,
    pub aliases: BTreeMap<String, String>,
    pub synonyms: BTreeMap<String, Vec<String>>,
    pub custom_keys: BTreeSet<String>,
    pub project_path: Option<PathBuf>,
    pub project_keys: BTreeSet<String>,
    pub cache: Value,
}

pub fn load_custom_dict() -> Value {
    match load_json(&custom_dict_file()) {
        Some(v) if v.as_object().is_some() => v,
        _ => Value::empty_object(),
    }
}

fn apply_pack(bundle: &mut RuntimeBundle, name: &str, data: &Value, disabled: &BTreeSet<String>) {
    if name != "core" && disabled.contains(name) {
        return;
    }
    if let Some(cf) = data.get("common_flags").and_then(|v| v.as_object()) {
        for (fk, fv) in cf {
            if let Some(arr) = fv.as_array() {
                if arr.len() >= 2 {
                    bundle.common_flags.insert(
                        fk.clone(),
                        (
                            arr[0].as_str().unwrap_or("").to_string(),
                            arr[1].as_str().unwrap_or("").to_string(),
                        ),
                    );
                }
            }
        }
    }
    if let Some(cr) = data.get("case_rules").and_then(|v| v.as_object()) {
        for (ck, cv) in cr {
            if let Some(s) = cv.as_str() {
                bundle.case_rules.insert(ck.clone(), s.to_string());
            }
        }
    }
    if let Some(dp) = data.get("danger_patterns").and_then(|v| v.as_array()) {
        for item in dp {
            if let Some(arr) = item.as_array() {
                if arr.len() >= 2 {
                    bundle.danger_patterns.push((
                        arr[0].as_str().unwrap_or("").to_string(),
                        arr[1].as_str().unwrap_or("").to_string(),
                    ));
                }
            }
        }
    }
    if let Some(cmds) = data.get("commands").and_then(|v| v.as_object()) {
        for (ck, cv) in cmds {
            if cv.as_object().is_some() {
                if let Some(existing) = bundle.commands.get_mut(ck) {
                    existing.merge_from(cv);
                } else {
                    bundle
                        .commands
                        .insert(ck.clone(), CmdEntry::from_json(cv, ck));
                }
            }
        }
    }
    if let Some(aliases) = data.get("aliases").and_then(|v| v.as_object()) {
        for (ak, av) in aliases {
            if let Some(s) = av.as_str() {
                bundle.aliases.insert(ak.clone(), s.to_string());
            }
        }
    }
    if let Some(syns) = data.get("synonyms").and_then(|v| v.as_object()) {
        for (zk, zv) in syns {
            let entry = bundle.synonyms.entry(zk.clone()).or_default();
            if let Some(arr) = zv.as_array() {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        if !entry.iter().any(|x| x == s) {
                            entry.push(s.to_string());
                        }
                    }
                }
            } else if let Some(s) = zv.as_str() {
                if !entry.iter().any(|x| x == s) {
                    entry.push(s.to_string());
                }
            }
        }
    }
}

pub fn load_runtime_bundle(include_project: bool) -> RuntimeBundle {
    let disabled = get_disabled_packs();
    let cache = load_json(&cache_file()).unwrap_or_else(|| {
        let mut m = BTreeMap::new();
        m.insert("commands".to_string(), Value::empty_object());
        m.insert("queries".to_string(), Value::empty_object());
        Value::Object(m)
    });

    let mut bundle = RuntimeBundle {
        common_flags: BTreeMap::new(),
        case_rules: BTreeMap::new(),
        danger_patterns: Vec::new(),
        commands: BTreeMap::new(),
        aliases: BTreeMap::new(),
        synonyms: BTreeMap::new(),
        custom_keys: BTreeSet::new(),
        project_path: None,
        project_keys: BTreeSet::new(),
        cache,
    };

    for (name, data) in discover_embedded_packs() {
        apply_pack(&mut bundle, &name, &data, &disabled);
    }
    for (name, data) in discover_user_packs() {
        apply_pack(&mut bundle, &name, &data, &disabled);
    }

    // AI cache (only fills commands not already present)
    if let Some(cached_cmds) = bundle.cache.get("commands").and_then(|v| v.as_object()) {
        for (ck, cv) in cached_cmds {
            if !bundle.commands.contains_key(ck) && cv.as_object().is_some() {
                bundle
                    .commands
                    .insert(ck.clone(), CmdEntry::from_json(cv, ck));
            }
        }
    }

    // Custom dict
    let custom = load_custom_dict();
    if let Some(cmap) = custom.as_object() {
        for (ck, cv) in cmap {
            if cv.as_object().is_some() {
                bundle.custom_keys.insert(ck.clone());
                if let Some(existing) = bundle.commands.get_mut(ck) {
                    existing.merge_from(cv);
                } else {
                    bundle
                        .commands
                        .insert(ck.clone(), CmdEntry::from_json(cv, ck));
                }
            }
        }
    }

    // Project-local .lx-en.json (highest priority)
    if include_project {
        if let Some(proj_path) = find_project_local_dict(None) {
            if let Some(pdata) = load_json(&proj_path) {
                let p_cmds = pdata
                    .get("commands")
                    .filter(|v| v.as_object().is_some())
                    .unwrap_or(&pdata);
                if let Some(cmap) = p_cmds.as_object() {
                    for (ck, cv) in cmap {
                        if !ck.starts_with('$') && cv.as_object().is_some() {
                            bundle.project_keys.insert(ck.clone());
                            if let Some(existing) = bundle.commands.get_mut(ck) {
                                existing.merge_from(cv);
                            } else {
                                bundle
                                    .commands
                                    .insert(ck.clone(), CmdEntry::from_json(cv, ck));
                            }
                        }
                    }
                }
                if let Some(aliases) = pdata.get("aliases").and_then(|v| v.as_object()) {
                    for (ak, av) in aliases {
                        if let Some(s) = av.as_str() {
                            bundle.aliases.insert(ak.clone(), s.to_string());
                        }
                    }
                }
                if let Some(dp) = pdata.get("danger_patterns").and_then(|v| v.as_array()) {
                    for item in dp {
                        if let Some(arr) = item.as_array() {
                            if arr.len() >= 2 {
                                bundle.danger_patterns.push((
                                    arr[0].as_str().unwrap_or("").to_string(),
                                    arr[1].as_str().unwrap_or("").to_string(),
                                ));
                            }
                        }
                    }
                }
            }
            bundle.project_path = Some(proj_path);
        }
    }

    bundle
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn format_timestamp(ts: i64) -> String {
    // Simple UTC-ish / local timestamp using `date` isn't needed for speed; compute clean YYYY-MM-DD HH:MM via civil_from_days
    let secs = ts;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    // Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

pub fn record_to_notebook(cmd_name: &str, raw_query: &str, ety: &str, desc: &str) {
    if cmd_name.is_empty() || cmd_name.starts_with('-') {
        return;
    }
    let mut book = load_json(&notebook_file()).unwrap_or_else(Value::empty_object);
    if book.as_object().is_none() {
        book = Value::empty_object();
    }
    let now_ts = unix_now();
    let now_str = format_timestamp(now_ts);

    let map = book.as_object_mut().unwrap();
    let mut entry = map
        .get(cmd_name)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_else(|| {
            let mut m = BTreeMap::new();
            m.insert("count".to_string(), Value::Number(0.0));
            m.insert("first_seen".to_string(), Value::Str(now_str.clone()));
            m.insert("last_ts".to_string(), Value::Number(0.0));
            m.insert("recent_queries".to_string(), Value::Array(Vec::new()));
            m
        });

    let last_ts = entry.get("last_ts").and_then(|v| v.as_i64()).unwrap_or(0);
    let mut count = entry.get("count").and_then(|v| v.as_i64()).unwrap_or(0);
    if now_ts - last_ts > 45 || count == 0 {
        count += 1;
    }
    entry.insert("count".to_string(), Value::Number(count as f64));
    entry.insert("etymology".to_string(), Value::Str(ety.to_string()));
    entry.insert("desc".to_string(), Value::Str(desc.to_string()));
    entry.insert("last_seen".to_string(), Value::Str(now_str));
    entry.insert("last_ts".to_string(), Value::Number(now_ts as f64));

    let q_clean = raw_query.trim();
    if !q_clean.is_empty() && q_clean != cmd_name {
        let mut rq: Vec<Value> = entry
            .get("recent_queries")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter(|x| x.as_str() != Some(q_clean))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        rq.insert(0, Value::Str(q_clean.to_string()));
        rq.truncate(3);
        entry.insert("recent_queries".to_string(), Value::Array(rq));
    }

    map.insert(cmd_name.to_string(), Value::Object(entry));
    let _ = save_json(&notebook_file(), &book);
}

pub fn read_last_history_command() -> (String, Option<i32>) {
    let env_cmd = env::var("LX_EN_LAST_CMD")
        .unwrap_or_default()
        .trim()
        .to_string();
    let env_rc = env::var("LX_EN_LAST_EXIT")
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok());
    if !env_cmd.is_empty() {
        return (env_cmd, env_rc);
    }
    let home = home_dir();
    for hist_name in [".zsh_history", ".bash_history"] {
        let hp = home.join(hist_name);
        if let Ok(bytes) = fs::read(&hp) {
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            for raw in lines.iter().rev().take(40) {
                let cmd = if let Some(rest) = raw.strip_prefix(": ") {
                    rest.split_once(';').map(|(_, c)| c).unwrap_or(raw).trim()
                } else {
                    raw.trim()
                };
                if cmd.is_empty() || cmd == "lx-en" || cmd.starts_with("lx-en ") {
                    continue;
                }
                return (cmd.to_string(), env_rc);
            }
        }
    }
    (String::new(), env_rc)
}
