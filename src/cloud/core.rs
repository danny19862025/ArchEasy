use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;
// Config files are small; anything larger is an app bundle, VM image or database.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
// Regenerable caches and Chromium/Electron session stores (cookies, tokens).
// Matched by exact folder/file name anywhere below a selection.
const SKIPPED_NAMES: &[&str] = &[
    "Cache",
    "cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GrShaderCache",
    "GraphiteDawnCache",
    "ShaderCache",
    "CachedData",
    "CachedExtensions",
    "CachedExtensionVSIXs",
    "CachedProfilesData",
    "Crashpad",
    "Service Worker",
    "blob_storage",
    "Shared Dictionary",
    "logs",
    "Cookies",
    "Cookies-journal",
    "Local Storage",
    "Session Storage",
    "IndexedDB",
    "Login Data",
    "Login Data-journal",
    "Web Data",
    "Web Data-journal",
    "Trust Tokens",
    "Trust Tokens-journal",
    "Network Persistent State",
    "SingletonLock",
    "SingletonSocket",
    "SingletonCookie",
];
// Bundled executables and native modules are reinstallable, never config.
fn is_elf(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok_and(|()| &magic == b"\x7fELF")
}
fn skipped_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| SKIPPED_NAMES.contains(&n))
}
#[derive(Clone, Debug)]
pub struct Remote {
    pub name: String,
    pub kind: String,
}
impl Remote {
    pub fn label(&self) -> String {
        let provider = match self.kind.as_str() {
            "drive" => "Google Drive",
            "dropbox" => "Dropbox",
            "crypt" => "Encrypted remote",
            other => other,
        };
        format!("{} · {provider}", self.name)
    }
}
#[derive(Clone)]
pub struct Client {
    pub config: Option<PathBuf>,
}
impl Client {
    pub fn system() -> Self {
        Self { config: None }
    }
    fn run(&self, args: &[String]) -> Result<String, String> {
        let mut command = Command::new("rclone");
        command.args(args).args([
            "--ask-password=false",
            "--contimeout=15s",
            "--timeout=60s",
            "--retries=1",
            "--low-level-retries=2",
            "--max-duration=10m",
        ]);
        if let Some(config) = &self.config {
            command.arg("--config").arg(config);
        }
        let out = command.output().map_err(|e| {
            format!("Could not run rclone: {e}. Install it with your package manager.")
        })?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
    pub fn remotes(&self) -> Result<Vec<Remote>, String> {
        parse_remotes(&self.run(&["listremotes".into(), "--json".into()])?)
    }
    pub fn list(&self, remote: &str, folder: &str) -> Result<Vec<String>, String> {
        let dest = destination(remote, folder)?;
        let result = self.run(&[
            "lsjson".into(),
            dest,
            "--dirs-only".into(),
            "--no-modtime".into(),
            "--no-mimetype".into(),
        ])?;
        let entries: Vec<Value> = serde_json::from_str(&result).map_err(|e| e.to_string())?;
        let mut names: Vec<_> = entries
            .iter()
            .filter_map(|v| v["Name"].as_str())
            .filter(|s| valid_backup_name(s))
            .map(str::to_owned)
            .collect();
        names.sort();
        names.reverse();
        Ok(names)
    }
    pub fn upload(
        &self,
        snapshot: &Snapshot,
        remote: &str,
        folder: &str,
    ) -> Result<String, String> {
        let target = format!("{}/{}", destination(remote, folder)?, snapshot.name);
        self.run(&[
            "copy".into(),
            snapshot.path.to_string_lossy().into_owned(),
            target.clone(),
            "--immutable".into(),
            "--create-empty-src-dirs".into(),
        ])
        .map_err(|e| {
            format!("Upload incomplete at {target}. A partial cloud folder may remain. {e}")
        })?;
        Ok(target)
    }
    pub fn download(
        &self,
        remote: &str,
        folder: &str,
        name: &str,
        output: &Path,
    ) -> Result<PathBuf, String> {
        if !valid_backup_name(name) {
            return Err("Invalid backup name.".into());
        }
        let target = output.join(name);
        private_dir(&target).map_err(|e| {
            format!(
                "Choose a new folder; download destination already exists or cannot be created: {e}"
            )
        })?;
        let source = format!("{}/{}", destination(remote, folder)?, name);
        self.run(&[
            "copy".into(),
            source,
            target.to_string_lossy().into_owned(),
            "--immutable".into(),
            "--create-empty-src-dirs".into(),
        ])
        .map_err(|e| format!("Download incomplete at {}. {e}", target.display()))?;
        Ok(target)
    }
}
// Pack a snapshot (files/ + manifest.json) into a private local ZIP. Written
// beside the target first so a failed save never leaves a half ZIP behind.
pub fn save_zip(snapshot: &Snapshot, output: &Path) -> Result<PathBuf, String> {
    const SCRIPT: &str = r#"
import os, sys, zipfile
source, output = sys.argv[1], sys.argv[2]
part = output + '.part'
fd = os.open(part, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
try:
    with os.fdopen(fd, 'wb') as stream, zipfile.ZipFile(stream, 'w', zipfile.ZIP_DEFLATED) as archive:
        for directory, folders, files in os.walk(source):
            folders.sort()
            rel = os.path.relpath(directory, source)
            if rel != '.' and not files and not folders:
                archive.writestr(rel + '/', '')
            for name in sorted(files):
                path = os.path.join(directory, name)
                archive.write(path, os.path.relpath(path, source))
    os.replace(part, output)
except BaseException:
    try: os.unlink(part)
    except FileNotFoundError: pass
    raise
"#;
    let output = if output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        output.to_path_buf()
    } else {
        output.with_extension("zip")
    };
    let out = Command::new("python3")
        .args(["-I", "-c", SCRIPT])
        .arg(&snapshot.path)
        .arg(&output)
        .output()
        .map_err(|e| format!("Python 3 is required for local ZIP backups: {e}"))?;
    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr);
        return Err(error
            .trim()
            .lines()
            .last()
            .unwrap_or("ZIP failed")
            .to_owned());
    }
    Ok(output)
}
pub fn parse_remotes(text: &str) -> Result<Vec<Remote>, String> {
    let values: Vec<Value> =
        serde_json::from_str(text).map_err(|e| format!("Could not read connections: {e}"))?;
    Ok(values
        .iter()
        .filter_map(|v| {
            Some(Remote {
                name: v["name"].as_str()?.into(),
                kind: v["type"].as_str()?.into(),
            })
        })
        .collect())
}
fn destination(remote: &str, folder: &str) -> Result<String, String> {
    if remote.is_empty() || remote.starts_with('-') || remote.contains([':', '/', '\\', '\n', '\r'])
    {
        return Err("Choose a configured cloud account.".into());
    }
    let path = Path::new(folder);
    if folder.is_empty()
        || folder.contains([':', '\\', '\n', '\r'])
        || !path.components().all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(
            "Cloud folder must be a relative folder, such as ArchEasy/ConfigBackups.".into(),
        );
    }
    Ok(format!("{remote}:{folder}"))
}
fn valid_backup_name(name: &str) -> bool {
    name.starts_with("config-")
        && name.len() < 120
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
pub fn unique_name() -> String {
    let date = gtk::glib::DateTime::now_local()
        .ok()
        .and_then(|d| d.format("%Y%m%d-%H%M%S").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "backup".into());
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("config-{date}-{nonce}")
}
fn private_dir(path: &Path) -> std::io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(path)
}
#[derive(Debug)]
pub struct Snapshot {
    pub name: String,
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
    pub skipped: usize,
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
pub fn validate_source(home: &Path, path: &Path) -> Result<PathBuf, String> {
    let relative = path
        .strip_prefix(home)
        .map_err(|_| "Choose configuration files inside your home folder.".to_owned())?;
    if relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Choose a file or config folder, rather than your entire home folder.".into());
    }
    let mut current = home.to_path_buf();
    for part in relative.components() {
        current.push(part);
        if fs::symlink_metadata(&current)
            .map_err(|e| format!("{}: {e}", current.display()))?
            .file_type()
            .is_symlink()
        {
            return Err(format!(
                "Linked paths are excluded: {}. Choose the original file instead.",
                path.display()
            ));
        }
    }
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() && !meta.is_dir() {
        return Err("Only regular config files and folders can be saved.".into());
    }
    Ok(relative.to_path_buf())
}
// Resolve existing ancestors too, so a symlinked cache parent cannot hide an
// overlap when the staging directory has not been created yet.
fn resolved_staging(path: &Path) -> Result<PathBuf, String> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let absolute = if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .map_err(|e| e.to_string())?
                    .join(path)
            };
            let parent = absolute.parent().ok_or("Invalid staging directory")?;
            let name = absolute.file_name().ok_or("Invalid staging directory")?;
            Ok(resolved_staging(parent)?.join(name))
        }
        Err(error) => Err(error.to_string()),
    }
}
pub fn snapshot(home: &Path, sources: &[PathBuf], staging: &Path) -> Result<Snapshot, String> {
    if sources.is_empty() {
        return Err("Choose at least one config file or folder.".into());
    }
    let resolved_stage = resolved_staging(staging)?;
    let mut selections = vec![];
    for source in sources {
        let relative = validate_source(home, source)?;
        if crate::backup_privacy::excluded(&relative) {
            return Err("SSH/GPG keys, credentials and browser profiles are excluded from unencrypted backups.".into());
        }
        selections.push(relative.to_string_lossy().into_owned());
        let resolved_source = fs::canonicalize(source).map_err(|e| e.to_string())?;
        if resolved_stage.starts_with(&resolved_source)
            || resolved_source.starts_with(&resolved_stage)
        {
            return Err("Selected files and folders must not overlap the cloud staging folder. Choose a smaller config folder or a different staging location.".into());
        }
    }
    fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    fs::set_permissions(staging, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    let name = unique_name();
    let path = staging.join(&name);
    private_dir(&path).map_err(|e| e.to_string())?;
    let mut snapshot = Snapshot {
        name,
        path,
        files: 0,
        bytes: 0,
        skipped: 0,
    };
    let mut pending = vec![];
    for source in sources {
        pending.push(source.clone());
    }
    let mut seen = BTreeSet::new();
    let mut entries = 0;
    while let Some(source) = pending.pop() {
        if !seen.insert(source.clone()) {
            continue;
        }
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err("Selection exceeds 100,000 entries. Choose smaller config folders.".into());
        }
        let meta =
            fs::symlink_metadata(&source).map_err(|e| format!("{}: {e}", source.display()))?;
        if meta.file_type().is_symlink() || (!meta.is_dir() && !meta.is_file()) {
            snapshot.skipped += 1;
            continue;
        }
        let relative = validate_source(home, &source)?;
        let explicit = sources.contains(&source);
        if crate::backup_privacy::excluded(&relative)
            || (!explicit
                && (skipped_name(&source)
                    || meta.is_file() && (meta.len() > MAX_FILE_BYTES || is_elf(&source))))
        {
            snapshot.skipped += 1;
            continue;
        }
        let target = snapshot.path.join("files").join(relative);
        if meta.is_dir() {
            let children = match fs::read_dir(&source) {
                Ok(children) => children,
                Err(e) if explicit => return Err(format!("{}: {e}", source.display())),
                Err(_) => {
                    snapshot.skipped += 1;
                    continue;
                }
            };
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            for entry in children.flatten() {
                pending.push(entry.path());
            }
        } else {
            if snapshot.bytes.saturating_add(meta.len()) > MAX_BYTES {
                return Err("Selection exceeds 512 MiB. Choose smaller config folders.".into());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            match copy_file(&source, &target, &meta) {
                Ok(()) => {}
                // A file chosen directly must be saved; inside a folder, live app
                // state (locks, databases being written) is skipped, not fatal.
                Err(e) if explicit => return Err(e),
                Err(_) => {
                    let _ = fs::remove_file(&target);
                    snapshot.skipped += 1;
                    continue;
                }
            }
            snapshot.bytes += meta.len();
            snapshot.files += 1;
        }
    }
    let manifest = json!({"format_version":1,"created_unix":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),"sources_relative_to_home":selections,"files":snapshot.files,"bytes":snapshot.bytes,"skipped_links_or_special_files":snapshot.skipped,"restore":"Copy desired files from files/ into your home directory after reviewing them. Downloading never changes live configs."});
    fs::write(
        snapshot.path.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(snapshot)
}
fn copy_file(source: &Path, target: &Path, meta: &fs::Metadata) -> Result<(), String> {
    let mut input = fs::File::open(source)
        .map_err(|e| format!("{}: {e}", source.display()))?
        .take(meta.len().saturating_add(1));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|e| e.to_string())?;
    fs::set_permissions(
        target,
        fs::Permissions::from_mode(meta.permissions().mode() & 0o700),
    )
    .map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
    output.flush().map_err(|e| e.to_string())?;
    let after = fs::metadata(source).map_err(|e| e.to_string())?;
    if copied != meta.len() || after.modified().ok() != meta.modified().ok() {
        return Err(format!(
            "{} changed during the backup. Close the app and try again.",
            source.display()
        ));
    }
    Ok(())
}
// Hand-edited configs people expect on a new laptop: shells, git, terminals,
// editors, desktop/WM and theme settings. Everything else is app state.
const IMPORTANT: &[&str] = &[
    ".bashrc",
    ".bash_profile",
    ".zshrc",
    ".profile",
    ".gitconfig",
    ".tmux.conf",
    ".config/fish",
    ".config/zsh",
    ".config/bash",
    ".config/nushell",
    ".config/starship.toml",
    ".config/git",
    ".config/tmux",
    ".config/nvim",
    ".config/vim",
    ".config/helix",
    ".config/zed",
    ".config/kitty",
    ".config/alacritty",
    ".config/ghostty",
    ".config/foot",
    ".config/wezterm",
    ".config/konsolerc",
    ".config/fastfetch",
    ".config/neofetch",
    ".config/hyfetch.json",
    ".config/btop",
    ".config/htop",
    ".config/mpv",
    ".config/hypr",
    ".config/sway",
    ".config/i3",
    ".config/niri",
    ".config/river",
    ".config/waybar",
    ".config/eww",
    ".config/ags",
    ".config/polybar",
    ".config/picom",
    ".config/wofi",
    ".config/rofi",
    ".config/fuzzel",
    ".config/walker",
    ".config/swaync",
    ".config/mako",
    ".config/dunst",
    ".config/swaylock",
    ".config/hyprpanel",
    ".config/gtk-3.0",
    ".config/gtk-4.0",
    ".config/qt5ct",
    ".config/qt6ct",
    ".config/Kvantum",
    ".config/kdeglobals",
    ".config/kwinrc",
    ".config/kwinrulesrc",
    ".config/kglobalshortcutsrc",
    ".config/plasma-org.kde.plasma.desktop-appletsrc",
    ".config/plasmarc",
    ".config/plasmashellrc",
    ".config/dolphinrc",
    ".config/autostart",
    ".config/mimeapps.list",
    ".config/user-dirs.dirs",
    ".config/fontconfig",
    ".config/environment.d",
];
pub fn is_important(home: &Path, path: &Path) -> bool {
    path.strip_prefix(home)
        .is_ok_and(|relative| IMPORTANT.iter().any(|name| relative == Path::new(name)))
}
pub fn suggestions(home: &Path, config: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(config)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            validate_source(home, p)
                .is_ok_and(|relative| !crate::backup_privacy::excluded(&relative))
        })
        .collect();
    for name in [
        ".bashrc",
        ".bash_profile",
        ".zshrc",
        ".profile",
        ".gitconfig",
        ".tmux.conf",
    ] {
        let p = home.join(name);
        if validate_source(home, &p).is_ok() {
            paths.push(p);
        }
    }
    paths.sort();
    paths
}
