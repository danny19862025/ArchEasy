//! Fastfetch Studio features, ported into ArchEasy's Fastfetch page:
//! - a logo switcher (any of fastfetch's built-in distro logos in your own
//!   colors, the pinned community Logo Bank, or your own image/ASCII file,
//!   with size, padding and image protocol controls),
//! - JSONC cleanup so configs that call tools you don't have still run
//!   (missing logo scripts fall back to the distro logo, missing `command`
//!   modules are skipped),
//! - favorites.
use super::fastfetch_gallery::{
    apply_ready_plan, fastfetch_installed, fetch, preview_view, render_files, show_ansi,
};
use super::*;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, VecDeque},
    rc::Rc,
};

pub(super) const TARGET: &str = "fastfetch/config.jsonc";
const LOGO_DIR: &str = "fastfetch/archeasy-logo";
const PROTOCOLS: [&str; 6] = ["auto", "kitty", "kitty-direct", "sixel", "chafa", "iterm"];
const IMAGE_TYPES: [&str; 8] = [
    "auto",
    "kitty",
    "kitty-direct",
    "kitty-icat",
    "sixel",
    "chafa",
    "iterm",
    "raw",
];
/// Tools that only work inside a running Hyprland session.
const HYPRLAND_ONLY: [&str; 3] = ["hyprctl", "hyprpm", "hyprshade"];
const SHELL_BUILTINS: [&str; 40] = [
    "echo", "printf", "test", "[", "[[", "cd", "read", "export", "true", "false", "local", "if",
    "then", "else", "elif", "fi", "for", "do", "done", "while", "until", "case", "esac", "set",
    "eval", "exec", "command", "type", "source", ".", "let", "declare", "shift", "return", "exit",
    "{", "}", "!", "time", "in",
];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ImageSize {
    pub width: u32,
    /// 0 keeps the image's aspect ratio from the width.
    pub height: u32,
    pub top: u32,
    pub left: u32,
    pub protocol: String,
}

impl Default for ImageSize {
    fn default() -> Self {
        Self {
            width: 28,
            height: 0,
            top: 1,
            left: 1,
            protocol: "auto".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Logo {
    #[default]
    Keep,
    Distro {
        name: String,
        colors: Option<[String; 2]>,
    },
    Image {
        path: PathBuf,
        size: ImageSize,
    },
    Ascii {
        path: PathBuf,
    },
    None,
}

pub(super) type SharedLogo = Rc<RefCell<Logo>>;

// ---------------------------------------------------------------- JSONC ---

/// Drop `//` and `/* */` comments and trailing commas, leaving strings intact.
fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                while chars.peek().is_some_and(|&n| n != '\n') {
                    chars.next();
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            _ => out.push(c),
        }
    }
    let chars: Vec<char> = out.chars().collect();
    let mut result = String::with_capacity(out.len());
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            result.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if c == '"' {
            in_string = true;
        }
        if c == ','
            && chars[i + 1..]
                .iter()
                .find(|n| !n.is_whitespace())
                .is_some_and(|n| *n == '}' || *n == ']')
        {
            continue;
        }
        result.push(c);
    }
    result
}

pub(super) fn parse_jsonc(text: &str) -> Option<Value> {
    serde_json::from_str(&strip_jsonc(text.trim_start_matches('\u{feff}'))).ok()
}

// ------------------------------------------------------ compatibility ---

fn expand(path: &str) -> PathBuf {
    let home = glib::home_dir();
    let config = glib::user_config_dir();
    let path = path.trim_matches('"');
    for (prefix, base) in [
        ("${XDG_CONFIG_HOME:-$HOME/.config}", &config),
        ("$XDG_CONFIG_HOME", &config),
        ("${HOME}", &home),
        ("$HOME", &home),
        ("~", &home),
    ] {
        if let Some(rest) = path.strip_prefix(prefix) {
            return base.join(rest.trim_start_matches('/'));
        }
    }
    PathBuf::from(path)
}

/// The programs a shell snippet runs, roughly: the first word of each
/// pipeline stage or command substitution.
fn commands(script: &str) -> Vec<String> {
    // Single-quoted text (awk/sed programs) holds no commands to check.
    let mut scrubbed = String::with_capacity(script.len());
    let mut quoted = false;
    for c in script.chars() {
        if c == '\'' {
            quoted = !quoted;
        } else if !quoted {
            scrubbed.push(c);
        }
    }
    let mut out = vec![];
    for segment in scrubbed.split(['|', ';', '&', '\n', '`', '(']) {
        for token in segment.split_whitespace() {
            if let Some((key, _)) = token.split_once('=')
                && !key.is_empty()
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                continue;
            }
            let token = token.trim_matches(|c| matches!(c, '"' | ')' | '{' | '}'));
            if !token.is_empty() {
                out.push(token.to_owned());
            }
            break;
        }
    }
    out
}

fn missing(command: &str) -> bool {
    if command.starts_with(['$', '-', '>', '<', '&', '\\'])
        || command.chars().all(|c| c.is_ascii_digit())
        || SHELL_BUILTINS.contains(&command)
        || !command
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./+-~".contains(c))
    {
        return false;
    }
    let base = command.rsplit('/').next().unwrap_or(command);
    if HYPRLAND_ONLY.contains(&base) && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return true;
    }
    if command.contains('/') {
        return !expand(command).is_file();
    }
    !crate::available(command)
}

fn looks_like_path(source: &str) -> bool {
    source.contains('/')
        || source.starts_with(['~', '$'])
        || Path::new(source)
            .extension()
            .is_some_and(|e| e.len() <= 5 && !e.is_empty())
}

pub(super) fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"BM")
}

/// Copy a logo file into the plan and return the target it will have.
fn add_logo_file(files: &mut Vec<(String, Vec<u8>)>, path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "png".into());
    let ext = if ext == "icon" { "png".into() } else { ext };
    files.retain(|(name, _)| !name.starts_with(LOGO_DIR));
    let target = format!("{LOGO_DIR}/logo.{ext}");
    files.push((target.clone(), bytes));
    Ok(target)
}

#[derive(Debug, Default)]
pub(super) struct Prepared {
    /// Plan target of the image logo, if the final config shows one.
    pub image: Option<String>,
    pub notes: Vec<String>,
}

/// Apply the chosen logo to a config plan and make it runnable here: logo
/// scripts or files that don't exist fall back to the distro logo, and
/// `command` modules whose programs are missing are skipped. The config is
/// rewritten only when something changed.
pub(super) fn finish(files: &mut Vec<(String, Vec<u8>)>, logo: &Logo) -> Result<Prepared, String> {
    let mut prepared = Prepared::default();
    let text = files
        .iter()
        .find(|(name, _)| name == TARGET)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .ok_or("The config file is missing")?;
    let Some(mut config) = parse_jsonc(&text) else {
        if *logo != Logo::Keep {
            return Err("This config isn’t valid JSONC, so its logo can’t be changed.".into());
        }
        prepared.image = files
            .iter()
            .find(|(name, bytes)| name != TARGET && is_image(bytes))
            .map(|(name, _)| name.clone());
        return Ok(prepared);
    };
    let Some(object) = config.as_object_mut() else {
        return Ok(prepared);
    };
    let mut changed = true;
    match logo {
        Logo::Keep => changed = false,
        Logo::None => {
            object.insert("logo".into(), json!({ "type": "none" }));
        }
        Logo::Distro { name, colors } => {
            let mut new = json!({
                "type": "builtin",
                "source": name,
                "padding": { "top": 1, "right": 2 },
            });
            if let Some([one, two]) = colors {
                new["color"] = json!({ "1": one, "2": two });
            }
            object.insert("logo".into(), new);
        }
        Logo::Image { path, size } => {
            let target = add_logo_file(files, path)?;
            let mut new = json!({
                "type": size.protocol,
                "source": format!("__CONFIG_DIR__/{target}"),
                "width": size.width,
                "preserveAspectRatio": true,
                "padding": { "top": size.top, "left": size.left, "right": 2 },
            });
            if size.height > 0 {
                new["height"] = json!(size.height);
            }
            object.insert("logo".into(), new);
        }
        Logo::Ascii { path } => {
            let target = add_logo_file(files, path)?;
            object.insert(
                "logo".into(),
                json!({
                    "type": "file",
                    "source": format!("__CONFIG_DIR__/{target}"),
                    "padding": { "top": 1, "right": 2 },
                }),
            );
        }
    }

    let names: BTreeSet<String> = files.iter().map(|(n, _)| n.clone()).collect();
    let exists = |source: &str| match source.strip_prefix("__CONFIG_DIR__/") {
        Some(rest) => names.contains(rest) || glib::user_config_dir().join(rest).exists(),
        None => expand(source).exists(),
    };
    if let Some(current) = object.get_mut("logo").and_then(Value::as_object_mut) {
        let kind = current
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("auto")
            .to_ascii_lowercase();
        let source = current
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let needs = if source.is_empty() {
            None
        } else if matches!(kind.as_str(), "command" | "command-raw") || source.contains("$(") {
            commands(&source).into_iter().find(|c| missing(c))
        } else if matches!(
            kind.as_str(),
            "builtin" | "small" | "none" | "data" | "data-raw"
        ) {
            None
        } else if (looks_like_path(&source) || IMAGE_TYPES[1..].contains(&kind.as_str()))
            && !exists(&source)
        {
            Some(source.clone())
        } else {
            None
        };
        if let Some(needs) = needs {
            let padding = current.get("padding").cloned();
            current.clear();
            if let Some(padding) = padding {
                current.insert("padding".into(), padding);
            }
            prepared.notes.push(format!(
                "Its logo needs {needs}, which isn’t on this PC, so your distro logo is used."
            ));
            changed = true;
        } else if let Some(rest) = source.strip_prefix("__CONFIG_DIR__/")
            && !matches!(kind.as_str(), "file" | "file-raw" | "builtin" | "none")
            && files
                .iter()
                .any(|(name, bytes)| name == rest && is_image(bytes))
        {
            prepared.image = Some(rest.to_owned());
        }
    }

    if let Some(modules) = object.get_mut("modules").and_then(Value::as_array_mut) {
        let mut skipped = BTreeSet::new();
        modules.retain(|module| {
            let is_command = module["type"]
                .as_str()
                .is_some_and(|t| t.eq_ignore_ascii_case("command"));
            if is_command
                && let Some(text) = module["text"].as_str()
                && let Some(program) = commands(text).into_iter().find(|c| missing(c))
            {
                skipped.insert(program);
                return false;
            }
            true
        });
        if !skipped.is_empty() {
            changed = true;
            prepared.notes.push(format!(
                "Skipped lines that need {}, which isn’t available here.",
                skipped.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    }

    if changed {
        let body = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
        let bytes = format!("// Prepared by ArchEasy\n{body}\n").into_bytes();
        if let Some((_, old)) = files.iter_mut().find(|(name, _)| name == TARGET) {
            *old = bytes;
        }
    }
    Ok(prepared)
}

// ------------------------------------------------------------ favorites ---

fn favorites_path() -> PathBuf {
    glib::user_config_dir().join("archeasy/fastfetch-favorites.json")
}

pub(super) fn favorites() -> BTreeSet<String> {
    fs::read_to_string(favorites_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub(super) fn set_favorite(id: &str, on: bool) {
    let mut all = favorites();
    if on {
        all.insert(id.to_owned());
    } else {
        all.remove(id);
    }
    let path = favorites_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&all) {
        let _ = write_atomic(&path, text.as_bytes(), 0o600);
    }
}

// ------------------------------------------------------------ Logo Bank ---

struct BankLogo {
    name: String,
    ascii: bool,
    url: String,
}

fn bank() -> Vec<(String, Vec<BankLogo>)> {
    let catalog: Vec<Value> =
        serde_json::from_str(include_str!("../../presets/fastfetch-logos.json"))
            .unwrap_or_default();
    catalog
        .iter()
        .map(|group| {
            let logos = group["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| {
                    Some(BankLogo {
                        name: e["name"].as_str()?.to_owned(),
                        ascii: e["kind"].as_str() == Some("ascii"),
                        url: e["url"].as_str()?.to_owned(),
                    })
                })
                .collect();
            (group["group"].as_str().unwrap_or("Logos").to_owned(), logos)
        })
        .collect()
}

/// Download a Logo Bank file once and keep it under a stable local path.
fn fetch_file(url: &str) -> Result<PathBuf, String> {
    let key = glib::compute_checksum_for_string(glib::ChecksumType::Sha256, url)
        .ok_or("Checksum unavailable")?;
    let ext = url
        .rsplit('.')
        .next()
        .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("bin")
        .to_ascii_lowercase();
    let dir = glib::user_cache_dir().join("archeasy/fastfetch-gallery/logos");
    let path = dir.join(format!("{key}.{ext}"));
    if !path.is_file() {
        let bytes = fetch(url)?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        write_atomic(&path, &bytes, 0o600)?;
    }
    Ok(path)
}

/// The first lines of an ASCII logo, with fastfetch's `$1`… color markers removed.
fn ascii_excerpt(text: &str, lines: usize) -> String {
    let mut clean = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek().is_some_and(|n| n.is_ascii_digit()) {
            chars.next();
            continue;
        }
        if c == '\u{1b}' {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        clean.push(c);
    }
    clean
        .lines()
        .take(lines)
        .map(|l| l.chars().take(34).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn thumbnail(path: &Path, size: i32) -> Option<gtk::gdk::Texture> {
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, size, size, true).ok()?;
    Some(gtk::gdk::Texture::for_pixbuf(&pixbuf))
}

type Thumbs = Rc<RefCell<VecDeque<(u32, String, bool, gtk::Box)>>>;

fn next_thumb(queue: Thumbs, generation: Rc<Cell<u32>>) {
    let Some((wanted, url, ascii, slot)) = queue.borrow_mut().pop_front() else {
        return;
    };
    if wanted != generation.get() {
        return;
    }
    let errors = gtk::Label::new(None);
    let gen_done = generation.clone();
    crate::system_tools::task_with_finish(
        &errors,
        move || fetch_file(&url),
        move |path: PathBuf| {
            if wanted != gen_done.get() {
                return;
            }
            while let Some(child) = slot.first_child() {
                slot.remove(&child);
            }
            if ascii {
                let text = fs::read_to_string(&path).unwrap_or_default();
                let label = gtk::Label::new(Some(&ascii_excerpt(&text, 10)));
                label.add_css_class("fastfetch-ascii-thumb");
                label.set_xalign(0.0);
                slot.append(&label);
            } else if let Some(texture) = thumbnail(&path, 104) {
                let picture = gtk::Picture::for_paintable(&texture);
                picture.set_size_request(104, 104);
                slot.append(&picture);
            } else {
                slot.append(&crate::label("Not an image", "subtitle"));
            }
        },
        move || next_thumb(queue.clone(), generation.clone()),
    );
}

/// A window of every Logo Bank logo, one source at a time; calls `pick` with
/// the downloaded file of the logo the user clicks.
fn bank_dialog(parent: &gtk::Window, pick: Rc<dyn Fn(String, PathBuf, bool)>) {
    let groups = Rc::new(bank());
    let window = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Logo Bank")
        .default_width(900)
        .default_height(680)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    for side in [
        gtk::PositionType::Top,
        gtk::PositionType::Bottom,
        gtk::PositionType::Left,
        gtk::PositionType::Right,
    ] {
        match side {
            gtk::PositionType::Top => content.set_margin_top(14),
            gtk::PositionType::Bottom => content.set_margin_bottom(14),
            gtk::PositionType::Left => content.set_margin_start(14),
            _ => content.set_margin_end(14),
        }
    }
    let total: usize = groups.iter().map(|(_, l)| l.len()).sum();
    let intro = crate::label(
        &format!(
            "{total} community logos and ASCII art, pinned to an exact commit of each repository and downloaded when shown. Click one to use it."
        ),
        "subtitle",
    );
    intro.set_wrap(true);
    intro.set_halign(gtk::Align::Start);
    content.append(&intro);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let names: Vec<String> = groups
        .iter()
        .map(|(g, l)| format!("{g} ({})", l.len()))
        .collect();
    let source = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Filter logos"));
    search.set_hexpand(true);
    bar.append(&source);
    bar.append(&search);
    content.append(&bar);
    let status = crate::label("", "subtitle");
    status.set_halign(gtk::Align::Start);
    content.append(&status);
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .max_children_per_line(8)
        .min_children_per_line(3)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    content.append(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&flow)
            .build(),
    );
    window.set_child(Some(&content));

    let s = search.clone();
    flow.set_filter_func(move |child| {
        let query = s.text().to_lowercase();
        query.is_empty() || child.widget_name().to_lowercase().contains(&query)
    });
    let f = flow.clone();
    search.connect_search_changed(move |_| f.invalidate_filter());

    let generation = Rc::new(Cell::new(0u32));
    let show = {
        let (flow, groups, window, status) =
            (flow.clone(), groups.clone(), window.clone(), status.clone());
        move |index: usize| {
            generation.set(generation.get() + 1);
            while let Some(child) = flow.first_child() {
                flow.remove(&child);
            }
            let Some((_, logos)) = groups.get(index) else {
                return;
            };
            let queue: Thumbs = Rc::new(RefCell::new(VecDeque::new()));
            for logo in logos {
                let tile = gtk::Box::new(gtk::Orientation::Vertical, 4);
                let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
                slot.set_size_request(104, 104);
                slot.set_valign(gtk::Align::Center);
                slot.append(&gtk::Spinner::builder().spinning(true).build());
                tile.append(&slot);
                let name = gtk::Label::new(Some(&logo.name));
                name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                name.set_max_width_chars(16);
                name.add_css_class("caption");
                tile.append(&name);
                let button = gtk::Button::builder().child(&tile).build();
                button.add_css_class("flat");
                button.set_tooltip_text(Some(&format!(
                    "{} · {}",
                    logo.name,
                    if logo.ascii { "ASCII art" } else { "Image" }
                )));
                let (url, ascii, label) = (logo.url.clone(), logo.ascii, logo.name.clone());
                let (pick, window, status) = (pick.clone(), window.clone(), status.clone());
                button.connect_clicked(move |_| {
                    status.set_text(&format!("Downloading {label}…"));
                    let (url, pick, window, label) =
                        (url.clone(), pick.clone(), window.clone(), label.clone());
                    crate::system_tools::task(
                        &status,
                        move || fetch_file(&url),
                        move |path: PathBuf| {
                            pick(label.clone(), path, ascii);
                            window.close();
                        },
                    );
                });
                let child = gtk::FlowBoxChild::new();
                child.set_widget_name(&logo.name);
                child.set_child(Some(&button));
                flow.append(&child);
                queue.borrow_mut().push_back((
                    generation.get(),
                    logo.url.clone(),
                    logo.ascii,
                    slot,
                ));
            }
            status.set_text("");
            for _ in 0..6 {
                next_thumb(queue.clone(), generation.clone());
            }
        }
    };
    let show = Rc::new(show);
    let show_changed = show.clone();
    source.connect_selected_notify(move |d| show_changed(d.selected() as usize));
    show(0);
    window.present();
}

// ------------------------------------------------------ distro logos ---

fn distro_logos() -> Vec<String> {
    let Ok(output) = std::process::Command::new("fastfetch")
        .arg("--list-logos")
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return vec![];
    };
    let mut names: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split('"').nth(1).map(str::to_owned))
        .filter(|n| !n.is_empty())
        .collect();
    names.dedup();
    // Familiar logos first.
    const POPULAR: [&str; 12] = [
        "Arch",
        "CachyOS",
        "EndeavourOS",
        "Manjaro",
        "Garuda",
        "Artix",
        "Fedora",
        "Ubuntu",
        "Debian",
        "NixOS",
        "openSUSE",
        "Linux",
    ];
    names.sort_by_key(|n| {
        POPULAR
            .iter()
            .position(|p| p.eq_ignore_ascii_case(n))
            .unwrap_or(POPULAR.len())
    });
    names
}

fn hex(rgba: &gtk::gdk::RGBA) -> String {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        c(rgba.red()),
        c(rgba.green()),
        c(rgba.blue())
    )
}

// -------------------------------------------------------------- panel ---

#[derive(Clone)]
struct Controls {
    mode: gtk::DropDown,
    distros: gtk::StringList,
    distro: gtk::DropDown,
    custom_colors: gtk::CheckButton,
    color_one: gtk::ColorDialogButton,
    color_two: gtk::ColorDialogButton,
    picked: Rc<RefCell<Option<(String, PathBuf, bool)>>>,
    width: gtk::SpinButton,
    height: gtk::SpinButton,
    top: gtk::SpinButton,
    left: gtk::SpinButton,
    protocol: gtk::DropDown,
}

const MODES: [&str; 5] = [
    "Keep each config’s own logo",
    "Distro logo",
    "Logo Bank",
    "My own image or ASCII file",
    "No logo",
];

impl Controls {
    fn read(&self) -> Logo {
        let file = || self.picked.borrow().clone();
        match self.mode.selected() {
            1 => {
                let name = self
                    .distro
                    .selected_item()
                    .and_downcast::<gtk::StringObject>()
                    .map(|s| s.string().to_string())
                    .unwrap_or_else(|| "Arch".into());
                Logo::Distro {
                    name,
                    colors: self
                        .custom_colors
                        .is_active()
                        .then(|| [hex(&self.color_one.rgba()), hex(&self.color_two.rgba())]),
                }
            }
            2 | 3 => match file() {
                Some((_, path, true)) => Logo::Ascii { path },
                Some((_, path, false)) => Logo::Image {
                    path,
                    size: ImageSize {
                        width: self.width.value() as u32,
                        height: self.height.value() as u32,
                        top: self.top.value() as u32,
                        left: self.left.value() as u32,
                        protocol: PROTOCOLS
                            .get(self.protocol.selected() as usize)
                            .unwrap_or(&"auto")
                            .to_string(),
                    },
                },
                None => Logo::Keep,
            },
            4 => Logo::None,
            _ => Logo::Keep,
        }
    }
}

fn summary(logo: &Logo, picked: &Option<(String, PathBuf, bool)>) -> String {
    let name = picked.as_ref().map(|p| p.0.as_str()).unwrap_or("");
    match logo {
        Logo::Keep => "Logo: each config’s own".into(),
        Logo::Distro { name, colors } => format!(
            "Logo: {name}{}",
            if colors.is_some() {
                " in custom colors"
            } else {
                ""
            }
        ),
        Logo::Image { .. } => format!("Logo: image “{name}”"),
        Logo::Ascii { .. } => format!("Logo: ASCII art “{name}”"),
        Logo::None => "Logo: none".into(),
    }
}

fn spin(min: f64, max: f64, value: f64) -> gtk::SpinButton {
    let spin = gtk::SpinButton::with_range(min, max, 1.0);
    spin.set_value(value);
    spin
}

fn labeled(text: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&crate::label(text, "subtitle"));
    row.append(widget);
    row
}

fn current_config() -> Vec<u8> {
    fs::read(glib::user_config_dir().join(TARGET)).unwrap_or_else(|_| b"{}".to_vec())
}

/// Turn an SVG into a 512px PNG fastfetch can show; other files pass through.
fn usable_file(path: &Path) -> Result<(PathBuf, bool), String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if is_image(&bytes) {
        return Ok((path.to_owned(), false));
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    if head.contains("<svg") {
        let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 512, 512, true)
            .map_err(|e| format!("Could not convert the SVG: {e}"))?;
        let dir = glib::user_data_dir().join("archeasy/fastfetch-logos");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("logo")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c))
            .collect::<String>();
        let out = dir.join(format!(
            "{}.png",
            if stem.is_empty() { "logo" } else { &stem }
        ));
        pixbuf
            .savev(&out, "png", &[])
            .map_err(|e| format!("Could not save the converted SVG: {e}"))?;
        return Ok((out, false));
    }
    if std::str::from_utf8(&bytes).is_ok() {
        return Ok((path.to_owned(), true));
    }
    Err("Pick a PNG, JPG, GIF, WEBP, SVG image or a text (ASCII art) file.".into())
}

/// The "Logo" panel: choose a logo once and it is used for every Apply.
pub(super) fn panel(parent: &gtk::ApplicationWindow, logo: SharedLogo) -> gtk::Expander {
    let expander = gtk::Expander::new(Some(MODES[0]));
    expander.set_widget_name("fastfetch-logo-panel");
    expander.set_label(Some("Logo: each config’s own"));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_top(10);
    body.set_margin_bottom(6);
    let intro = crate::label(
        "Swap the logo of any config: one of fastfetch’s built-in distro logos in your colors, community logos and ASCII art from the Logo Bank, or your own PNG, JPG, GIF, WEBP, SVG or ASCII file. Your choice is used every time you Apply a config below, or right away with “Use on my current config”.",
        "subtitle",
    );
    intro.set_wrap(true);
    intro.set_halign(gtk::Align::Start);
    body.append(&intro);

    let mode = gtk::DropDown::from_strings(&MODES);
    body.append(&labeled("Logo", &mode));

    // Distro logos.
    let distros = gtk::StringList::new(&[]);
    let distro = gtk::DropDown::new(
        Some(distros.clone()),
        Some(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            None::<&gtk::Expression>,
            "string",
        )),
    );
    distro.set_enable_search(true);
    let custom_colors = gtk::CheckButton::with_label("Custom colors");
    let color_one = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
    let color_two = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
    color_one.set_rgba(&gtk::gdk::RGBA::parse("#89b4fa").unwrap());
    color_two.set_rgba(&gtk::gdk::RGBA::parse("#cba6f7").unwrap());
    color_one.set_tooltip_text(Some("Main logo color"));
    color_two.set_tooltip_text(Some("Second logo color"));
    let distro_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    distro_row.append(&labeled("Distro", &distro));
    distro_row.append(&custom_colors);
    distro_row.append(&color_one);
    distro_row.append(&color_two);
    body.append(&distro_row);

    // Logo Bank / own file.
    let picked: Rc<RefCell<Option<(String, PathBuf, bool)>>> = Rc::new(RefCell::new(None));
    let file_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let browse = gtk::Button::with_label("Browse Logo Bank…");
    let choose = gtk::Button::with_label("Choose a file…");
    let thumb = gtk::Picture::new();
    thumb.set_size_request(72, 72);
    thumb.set_can_shrink(true);
    let chosen = crate::label("Nothing picked yet.", "subtitle");
    chosen.set_wrap(true);
    file_row.append(&browse);
    file_row.append(&choose);
    file_row.append(&thumb);
    file_row.append(&chosen);
    body.append(&file_row);

    let width = spin(6.0, 80.0, 28.0);
    let height = spin(0.0, 50.0, 0.0);
    height.set_tooltip_text(Some("0 keeps the image’s proportions"));
    let top = spin(0.0, 12.0, 1.0);
    let left = spin(0.0, 12.0, 1.0);
    let protocol = gtk::DropDown::from_strings(&PROTOCOLS);
    protocol.set_tooltip_text(Some(
        "How the terminal draws the image. auto picks Kitty graphics in Kitty, Ghostty, WezTerm and Konsole; chafa draws it with characters anywhere.",
    ));
    let size_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    size_row.append(&labeled("Width", &width));
    size_row.append(&labeled("Height", &height));
    size_row.append(&labeled("Top", &top));
    size_row.append(&labeled("Left", &left));
    size_row.append(&labeled("Protocol", &protocol));
    body.append(&size_row);

    // Preview of the current config with this logo, plus apply.
    let preview_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let image = gtk::Picture::new();
    image.set_size_request(180, 180);
    image.set_can_shrink(true);
    image.set_visible(false);
    let view = preview_view();
    view.buffer()
        .set_text("Open this panel to preview your current config.");
    preview_box.append(&image);
    preview_box.append(
        &gtk::ScrolledWindow::builder()
            .child(&view)
            .hexpand(true)
            .min_content_height(300)
            .max_content_height(300)
            .build(),
    );
    body.append(&preview_box);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let use_now = gtk::Button::with_label("Use on my current config");
    use_now.add_css_class("suggested-action");
    let reset = gtk::Button::with_label("Reset");
    let message = crate::label("", "subtitle");
    message.set_wrap(true);
    actions.append(&use_now);
    actions.append(&reset);
    actions.append(&message);
    body.append(&actions);
    expander.set_child(Some(&body));

    let controls = Controls {
        mode: mode.clone(),
        distros,
        distro: distro.clone(),
        custom_colors: custom_colors.clone(),
        color_one: color_one.clone(),
        color_two: color_two.clone(),
        picked: picked.clone(),
        width: width.clone(),
        height: height.clone(),
        top: top.clone(),
        left: left.clone(),
        protocol: protocol.clone(),
    };

    // Preview refresh, debounced; stale results are dropped.
    let generation = Rc::new(Cell::new(0u32));
    let refresh: Rc<dyn Fn()> = {
        let (view, image, message, generation, logo, expander) = (
            view.clone(),
            image.clone(),
            message.clone(),
            generation.clone(),
            logo.clone(),
            expander.clone(),
        );
        Rc::new(move || {
            if !expander.is_expanded() {
                return;
            }
            let wanted = generation.get() + 1;
            generation.set(wanted);
            let (view, image, message, generation, logo) = (
                view.clone(),
                image.clone(),
                message.clone(),
                generation.clone(),
                logo.clone(),
            );
            glib::timeout_add_local_once(std::time::Duration::from_millis(350), move || {
                if generation.get() != wanted {
                    return;
                }
                if !fastfetch_installed() {
                    view.buffer()
                        .set_text("Install fastfetch to preview. Apply will offer to install it.");
                    return;
                }
                let chosen = logo.borrow().clone();
                let errors = gtk::Label::new(None);
                let (view_err, errors_done, generation_done) =
                    (view.clone(), errors.clone(), generation.clone());
                crate::system_tools::task_with_finish(
                    &errors,
                    move || {
                        let mut files = vec![(TARGET.to_owned(), current_config())];
                        let prepared = finish(&mut files, &chosen)?;
                        let (text, image) = render_files("__logo", files, &prepared)?;
                        Ok((text, image, prepared.notes))
                    },
                    move |(text, path, notes): (String, Option<PathBuf>, Vec<String>)| {
                        if generation.get() != wanted {
                            return;
                        }
                        show_ansi(&view, &text);
                        match path.and_then(|p| thumbnail(&p, 360)) {
                            Some(texture) => {
                                image.set_paintable(Some(&texture));
                                image.set_visible(true);
                            }
                            None => image.set_visible(false),
                        }
                        message.set_text(&notes.join(" "));
                    },
                    move || {
                        if generation_done.get() == wanted && !errors_done.text().is_empty() {
                            view_err
                                .buffer()
                                .set_text(&format!("Preview unavailable. {}", errors_done.text()));
                        }
                    },
                );
            });
        })
    };

    let sync: Rc<dyn Fn()> = {
        let (controls, logo, expander, refresh) = (
            controls.clone(),
            logo.clone(),
            expander.clone(),
            refresh.clone(),
        );
        let (distro_row, file_row, size_row, browse, choose, chosen) = (
            distro_row.clone(),
            file_row.clone(),
            size_row.clone(),
            browse.clone(),
            choose.clone(),
            chosen.clone(),
        );
        Rc::new(move || {
            let selected = controls.mode.selected();
            distro_row.set_visible(selected == 1);
            file_row.set_visible(selected == 2 || selected == 3);
            browse.set_visible(selected == 2);
            choose.set_visible(selected == 3);
            controls
                .color_one
                .set_sensitive(controls.custom_colors.is_active());
            controls
                .color_two
                .set_sensitive(controls.custom_colors.is_active());
            let current = controls.read();
            size_row.set_visible(matches!(current, Logo::Image { .. }));
            if (selected == 2 || selected == 3) && controls.picked.borrow().is_none() {
                chosen.set_text("Nothing picked yet, so each config keeps its own logo.");
            }
            expander.set_label(Some(&summary(&current, &controls.picked.borrow())));
            *logo.borrow_mut() = current;
            refresh();
        })
    };

    let s = sync.clone();
    mode.connect_selected_notify(move |_| s());
    let s = sync.clone();
    distro.connect_selected_notify(move |_| s());
    let s = sync.clone();
    custom_colors.connect_toggled(move |_| s());
    for button in [&color_one, &color_two] {
        let s = sync.clone();
        button.connect_rgba_notify(move |_| s());
    }
    for spin in [&width, &height, &top, &left] {
        let s = sync.clone();
        spin.connect_value_changed(move |_| s());
    }
    let s = sync.clone();
    protocol.connect_selected_notify(move |_| s());

    // Picking a logo (Logo Bank or own file) updates the thumbnail and state.
    let pick: Rc<dyn Fn(String, PathBuf, bool)> = {
        let (picked, thumb, chosen, sync) =
            (picked.clone(), thumb.clone(), chosen.clone(), sync.clone());
        Rc::new(move |name: String, path: PathBuf, ascii: bool| {
            match (!ascii).then(|| thumbnail(&path, 144)).flatten() {
                Some(texture) => {
                    thumb.set_paintable(Some(&texture));
                    thumb.set_visible(true);
                }
                None => thumb.set_visible(false),
            }
            chosen.set_text(&format!(
                "{} {name}",
                if ascii { "ASCII art:" } else { "Image:" }
            ));
            *picked.borrow_mut() = Some((name, path, ascii));
            sync();
        })
    };
    let (weak, p) = (parent.downgrade(), pick.clone());
    browse.connect_clicked(move |_| {
        if let Some(parent) = weak.upgrade() {
            bank_dialog(parent.upcast_ref(), p.clone());
        }
    });
    let (weak, p, m) = (parent.downgrade(), pick.clone(), message.clone());
    choose.connect_clicked(move |_| {
        let Some(parent) = weak.upgrade() else {
            return;
        };
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Images and ASCII art"));
        for mime in [
            "image/png",
            "image/jpeg",
            "image/gif",
            "image/webp",
            "image/svg+xml",
            "text/plain",
        ] {
            filter.add_mime_type(mime);
        }
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title("Choose a logo")
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        let (p, m) = (p.clone(), m.clone());
        dialog.open(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
            let Some(path) = result.ok().and_then(|f| f.path()) else {
                return;
            };
            match usable_file(&path) {
                Ok((usable, ascii)) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    p(name, usable, ascii);
                }
                Err(e) => m.set_text(&e),
            }
        });
    });

    let (c, s) = (controls.clone(), sync.clone());
    reset.connect_clicked(move |_| {
        c.mode.set_selected(0);
        c.custom_colors.set_active(false);
        s();
    });

    let weak = parent.downgrade();
    let (logo_now, m) = (logo.clone(), message.clone());
    use_now.connect_clicked(move |_| {
        let chosen = logo_now.borrow().clone();
        if chosen == Logo::Keep {
            m.set_text("Pick a logo first.");
            return;
        }
        let Some(parent) = weak.upgrade() else {
            return;
        };
        let mut files = vec![(TARGET.to_owned(), current_config())];
        match finish(&mut files, &chosen) {
            Ok(_) => apply_ready_plan("your current config", files, &parent, &m),
            Err(e) => m.set_text(&e),
        }
    });

    // Load the distro list and the first preview when the panel opens.
    let loaded = Rc::new(Cell::new(false));
    let (c, r) = (controls.clone(), refresh.clone());
    expander.connect_expanded_notify(move |e| {
        if !e.is_expanded() {
            return;
        }
        if !loaded.replace(true) {
            let c = c.clone();
            let errors = gtk::Label::new(None);
            crate::system_tools::task(
                &errors,
                || Ok(distro_logos()),
                move |names: Vec<String>| {
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    c.distros.splice(0, c.distros.n_items(), &refs);
                },
            );
        }
        r();
    });
    sync();
    expander
}

/// "Edit…" on a card: tweak the JSONC by hand before applying it.
pub(super) fn edit_dialog(
    parent: &gtk::ApplicationWindow,
    name: &str,
    files: Vec<(String, Vec<u8>)>,
    message: &gtk::Label,
) {
    let text = files
        .iter()
        .find(|(n, _)| n == TARGET)
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    let window = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(format!("Edit · {name}"))
        .default_width(820)
        .default_height(680)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_top(14);
    content.set_margin_bottom(14);
    content.set_margin_start(14);
    content.set_margin_end(14);
    let hint = crate::label(
        "Edit the config, then apply it. __CONFIG_DIR__ becomes your ~/.config folder. Your current config is backed up first.",
        "subtitle",
    );
    hint.set_wrap(true);
    hint.set_halign(gtk::Align::Start);
    content.append(&hint);
    let editor = gtk::TextView::builder()
        .monospace(true)
        .wrap_mode(gtk::WrapMode::None)
        .top_margin(8)
        .bottom_margin(8)
        .left_margin(10)
        .right_margin(10)
        .build();
    editor.buffer().set_text(&text);
    content.append(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&editor)
            .build(),
    );
    let status = crate::label("", "subtitle");
    status.set_halign(gtk::Align::Start);
    content.append(&status);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let apply = gtk::Button::with_label("Apply edited config");
    apply.add_css_class("suggested-action");
    actions.append(&cancel);
    actions.append(&apply);
    content.append(&actions);
    window.set_child(Some(&content));
    let w = window.clone();
    cancel.connect_clicked(move |_| w.close());
    let (w, weak, name, message) = (
        window.clone(),
        parent.downgrade(),
        name.to_owned(),
        message.clone(),
    );
    apply.connect_clicked(move |_| {
        let buffer = editor.buffer();
        let edited = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string();
        if parse_jsonc(&edited).is_none() {
            status.set_text(
                "This isn’t valid JSONC yet. Check for a missing comma, quote or bracket.",
            );
            return;
        }
        let mut files = files.clone();
        if let Some((_, bytes)) = files.iter_mut().find(|(n, _)| n == TARGET) {
            *bytes = edited.into_bytes();
        }
        if let Some(parent) = weak.upgrade() {
            apply_ready_plan(&name, files, &parent, &message);
        }
        w.close();
    });
    window.present();
}

/// Run fastfetch with the real config (image logos included) in a terminal.
pub(super) fn try_in_terminal(id: &str, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let dir = glib::user_cache_dir()
        .join("archeasy/fastfetch-gallery/try")
        .join(id);
    let _ = fs::remove_dir_all(&dir);
    for (name, bytes) in files {
        let rel = name.trim_start_matches("fastfetch/");
        let bytes = substitute_text(bytes, "__CONFIG_DIR__/fastfetch", &dir.to_string_lossy());
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_atomic(&path, &bytes, 0o600)?;
    }
    crate::terminal_with_lock(
        vec![
            "sh".into(),
            "-c".into(),
            "fastfetch -c \"$1\"; printf '\\nPress Enter to close. '; read -r _".into(),
            "sh".into(),
            dir.join("config.jsonc").to_string_lossy().into_owned(),
        ],
        false,
    )
}

pub(super) fn install_css() {
    let css = gtk::CssProvider::new();
    css.load_from_data(
        "label.fastfetch-ascii-thumb { font-family: monospace; font-size: 4pt; } expander#fastfetch-logo-panel > title { font-weight: bold; }",
    );
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonc_comments_and_trailing_commas_are_accepted() {
        let value = parse_jsonc(
            "// hi\n{ \"a\": \"x // not a comment\", /* block */ \"b\": [1, 2,], \"c\": \"q\\\"/*\", }",
        )
        .unwrap();
        assert_eq!(value["a"], "x // not a comment");
        assert_eq!(value["b"], json!([1, 2]));
        assert_eq!(value["c"], "q\"/*");
    }

    #[test]
    fn shell_commands_are_found() {
        assert_eq!(
            commands("LANG=C pacman -Q | wc -l; echo \"$(uname -r)\""),
            ["pacman", "wc", "echo", "uname"]
        );
        assert_eq!(commands("awk '/a|b/ {print $1}' file"), ["awk"]);
        assert_eq!(commands("\"$(fastfetch.sh logo)\""), ["$", "fastfetch.sh"]);
        assert!(missing("archeasy-no-such-tool"));
        assert!(!missing("echo"));
        assert!(!missing("sh"));
    }

    #[test]
    fn missing_logo_scripts_and_commands_fall_back() {
        let config = br#"{
            // HyDE-style logo script
            "logo": { "source": "\"$(archeasy-no-such-tool logo)\"", "type": "kitty", "padding": {"top": 2} },
            "modules": ["os", {"type": "command", "text": "archeasy-no-such-tool --x"}, {"type": "command", "text": "echo hi"},],
        }"#;
        let mut files = vec![(TARGET.to_owned(), config.to_vec())];
        let prepared = finish(&mut files, &Logo::Keep).unwrap();
        let out = parse_jsonc(std::str::from_utf8(&files[0].1).unwrap()).unwrap();
        assert_eq!(out["logo"], json!({ "padding": { "top": 2 } }));
        assert_eq!(out["modules"].as_array().unwrap().len(), 2);
        assert_eq!(prepared.notes.len(), 2);

        // Untouched configs keep their exact text (and comments).
        let original = b"// keep me\n{\"modules\": [\"os\"]}".to_vec();
        let mut files = vec![(TARGET.to_owned(), original.clone())];
        finish(&mut files, &Logo::Keep).unwrap();
        assert_eq!(files[0].1, original);
    }

    #[test]
    fn logo_choices_rewrite_the_config() {
        let base = std::env::temp_dir().join(format!("archeasy-ff-logo-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        let png = base.join("me.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\nfake").unwrap();
        let start = || {
            vec![
                (TARGET.to_owned(), br#"{"logo": {"source": "__CONFIG_DIR__/fastfetch/old.png"}, "modules": ["os"]}"#.to_vec()),
                ("fastfetch/old.png".to_owned(), b"\x89PNG\r\n\x1a\nold".to_vec()),
            ]
        };
        let config = |files: &[(String, Vec<u8>)]| {
            parse_jsonc(std::str::from_utf8(&files[0].1).unwrap()).unwrap()
        };

        let mut files = start();
        let prepared = finish(&mut files, &Logo::Keep).unwrap();
        assert_eq!(prepared.image.as_deref(), Some("fastfetch/old.png"));

        let mut files = start();
        let logo = Logo::Distro {
            name: "Arch".into(),
            colors: Some(["#ff0000".into(), "#00ff00".into()]),
        };
        let prepared = finish(&mut files, &logo).unwrap();
        assert_eq!(prepared.image, None);
        let out = config(&files);
        assert_eq!(out["logo"]["source"], "Arch");
        assert_eq!(out["logo"]["color"]["2"], "#00ff00");

        let mut files = start();
        let size = ImageSize {
            height: 12,
            protocol: "kitty".into(),
            ..ImageSize::default()
        };
        let prepared = finish(
            &mut files,
            &Logo::Image {
                path: png.clone(),
                size,
            },
        )
        .unwrap();
        assert_eq!(
            prepared.image.as_deref(),
            Some("fastfetch/archeasy-logo/logo.png")
        );
        let out = config(&files);
        assert_eq!(out["logo"]["type"], "kitty");
        assert_eq!(out["logo"]["height"], 12);
        assert_eq!(
            out["logo"]["source"],
            "__CONFIG_DIR__/fastfetch/archeasy-logo/logo.png"
        );
        assert!(
            files
                .iter()
                .any(|(n, b)| n == "fastfetch/archeasy-logo/logo.png" && is_image(b))
        );

        let mut files = start();
        finish(&mut files, &Logo::None).unwrap();
        assert_eq!(config(&files)["logo"], json!({ "type": "none" }));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn logo_bank_is_pinned() {
        let groups = bank();
        assert!(groups.len() >= 7);
        let total: usize = groups.iter().map(|(_, l)| l.len()).sum();
        assert!(total >= 450, "{total}");
        for (_, logos) in &groups {
            for logo in logos {
                assert!(
                    community::pinned_raw_url(&json!({ "url": logo.url })).is_ok(),
                    "{}",
                    logo.url
                );
            }
        }
    }

    #[test]
    fn ascii_excerpts_drop_color_markers() {
        assert_eq!(ascii_excerpt("$1ab$2c\n\u{1b}[31mde\nf", 2), "abc\nde");
    }
}
