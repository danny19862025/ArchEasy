//! "Fastfetch" sidebar page: a gallery of fastfetch configs with a live
//! preview (fastfetch's real output on this machine, rendered with its ANSI
//! colors) and one-click Apply. Community configs are pinned to an exact
//! commit and downloaded on demand (not bundled). Every apply saves a backup
//! under one shared ID so "Restore previous config" and the undo toast work.
//! The logo switcher, Logo Bank, Edit, Try-in-terminal and favorites come
//! from Fastfetch Studio (see fastfetch_studio.rs).
use super::fastfetch_studio::{self as studio, Logo, Prepared, SharedLogo};
use super::*;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

const TARGET: &str = "fastfetch/config.jsonc";
pub(super) const BACKUP_ID: &str = "fastfetch-gallery";
const LOADING: &str = "Loading preview…";

#[derive(Clone)]
struct Item {
    id: String,
    name: String,
    group: String,
    description: String,
    url: Option<String>,
    /// Extra files (logo images, ASCII art): (pinned GitHub URL, target).
    extras: Vec<(String, String)>,
    /// Path rewrites so the config finds its extras under ~/.config/fastfetch.
    replace: Vec<(String, String)>,
    builtin: Option<&'static Preset>,
}

fn catalog() -> Vec<Value> {
    serde_json::from_str(include_str!("../../presets/fastfetch-gallery.json")).unwrap_or_default()
}

fn items() -> Vec<Item> {
    let mut items: Vec<Item> = PRESETS
        .iter()
        .filter(|p| p.id == "fastfetch")
        .enumerate()
        .map(|(i, p)| Item {
            id: format!("danny-{i}"),
            name: p.name.trim_start_matches("Fastfetch · ").into(),
            group: "Danny’s presets".into(),
            description: p.description.into(),
            url: None,
            extras: vec![],
            replace: vec![],
            builtin: Some(p),
        })
        .collect();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    for source in catalog() {
        let group = source["group"].as_str().unwrap_or("Community").to_owned();
        for entry in source["entries"].as_array().cloned().unwrap_or_default() {
            items.push(Item {
                id: text(&entry["id"]),
                name: entry["name"].as_str().unwrap_or("Fastfetch config").into(),
                group: group.clone(),
                description: text(&entry["description"]),
                url: entry["url"].as_str().map(str::to_owned),
                extras: entry["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| (text(&f["url"]), text(&f["target"])))
                    .collect(),
                replace: entry["replace"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| (text(&r[0]), text(&r[1])))
                    .collect(),
                builtin: None,
            });
        }
    }
    items
}

/// Download a pinned GitHub file as raw bytes, caching it by URL.
pub(super) fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let raw = community::pinned_raw_url(&json!({ "url": url }))?;
    let key = glib::compute_checksum_for_string(glib::ChecksumType::Sha256, &raw)
        .ok_or("Checksum unavailable")?;
    let cache = glib::user_cache_dir().join("archeasy/fastfetch-gallery/files");
    let path = cache.join(format!("v2-{key}"));
    if let Ok(bytes) = fs::read(&path) {
        return Ok(bytes);
    }
    let mut bytes = curl(&raw)?;
    // Git LFS files come back as a pointer; fetch the real file from GitHub's
    // LFS media host at the same commit and check it against the pointer.
    if let Some(oid) = lfs_oid(&bytes) {
        let media = raw.replacen(
            "https://raw.githubusercontent.com/",
            "https://media.githubusercontent.com/media/",
            1,
        );
        bytes = curl(&media)?;
        let actual = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &bytes)
            .ok_or("Checksum unavailable")?;
        if !actual.as_str().eq_ignore_ascii_case(&oid) {
            return Err("Downloaded image does not match its Git LFS checksum.".into());
        }
    }
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes, 0o600)?;
    Ok(bytes)
}

/// The sha256 from a Git LFS pointer file, if `bytes` is one.
fn lfs_oid(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes.get(..bytes.len().min(512))?).ok()?;
    if !text.starts_with("version https://git-lfs.github.com/spec/v1") {
        return None;
    }
    text.lines()
        .find_map(|l| l.strip_prefix("oid sha256:"))
        .map(|oid| oid.trim().to_owned())
        .filter(|oid| oid.len() == 64 && oid.bytes().all(|c| c.is_ascii_hexdigit()))
}

fn curl(url: &str) -> Result<Vec<u8>, String> {
    let output = std::process::Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--max-time",
            "60",
            "--max-filesize",
            "16777216",
        ])
        .arg(url)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Download failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// The files this item writes, downloading (and caching) community configs.
fn files(item: &Item) -> Result<Vec<(String, Vec<u8>)>, String> {
    if let Some(preset) = item.builtin {
        return Ok(workflow::Plan::builtin(preset).files);
    }
    let url = item.url.as_deref().ok_or("Missing config URL")?;
    let mut config = fetch(url)?;
    for (from, to) in &item.replace {
        config = substitute_text(&config, from, to);
    }
    let mut files = vec![(TARGET.to_owned(), config)];
    for (url, target) in &item.extras {
        files.push((target.clone(), fetch(url)?));
    }
    Ok(files)
}

fn plan(name: &str, files: Vec<(String, Vec<u8>)>) -> Result<workflow::Plan, String> {
    workflow::Plan::parse(&json!({
        "id": BACKUP_ID,
        "name": format!("Fastfetch · {name}"),
        "files": files.iter().map(|(p, b)| json!({"path":p,"bytes":b})).collect::<Vec<_>>(),
        "dependencies": ["fastfetch"],
    }))
}

pub(super) fn fastfetch_installed() -> bool {
    std::process::Command::new("fastfetch")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The files an item writes, with the chosen logo and compatibility fixes.
type Files = Vec<(String, Vec<u8>)>;

fn prepared_files(item: &Item, logo: &Logo) -> Result<(Files, Prepared), String> {
    let mut files = files(item)?;
    let prepared = studio::finish(&mut files, logo)?;
    Ok((files, prepared))
}

/// Run fastfetch with these config files and return its colored text output
/// and the image logo (shown beside the text, since a pipe can't draw it).
pub(super) fn render_files(
    id: &str,
    files: Vec<(String, Vec<u8>)>,
    prepared: &Prepared,
) -> Result<(String, Option<PathBuf>), String> {
    let dir = glib::user_cache_dir()
        .join("archeasy/fastfetch-gallery/preview")
        .join(id);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut image = None;
    for (name, bytes) in &files {
        let rel = name.trim_start_matches("fastfetch/");
        // Configs point at __CONFIG_DIR__/fastfetch/...; use the preview copy.
        let bytes = substitute_text(bytes, "__CONFIG_DIR__/fastfetch", &dir.to_string_lossy());
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_atomic(&path, &bytes, 0o600)?;
        if prepared.image.as_deref() == Some(name.as_str()) {
            image = Some(path);
        }
    }
    let mut command = std::process::Command::new("fastfetch");
    command
        .args(["--pipe", "false", "-c"])
        .arg(dir.join("config.jsonc"));
    if image.is_some() {
        // Image logos can't print as text; the card shows the image beside it.
        command.args(["--logo", "none"]);
    }
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if text.trim().is_empty() && image.is_none() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok((text, image))
}

const PALETTE: [&str; 16] = [
    "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
    "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8",
];

fn xterm(n: u8) -> String {
    match n {
        0..=15 => PALETTE[n as usize].into(),
        16..=231 => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            format!(
                "#{:02x}{:02x}{:02x}",
                level(n / 36),
                level(n / 6 % 6),
                level(n % 6)
            )
        }
        _ => {
            let v = 8 + (n - 232) * 10;
            format!("#{v:02x}{v:02x}{v:02x}")
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct Style {
    fg: Option<String>,
    bg: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
}

fn apply_sgr(style: &mut Style, params: &str) {
    let codes: Vec<u16> = if params.is_empty() {
        vec![0]
    } else {
        params.split(';').map(|p| p.parse().unwrap_or(0)).collect()
    };
    let mut i = 0;
    while i < codes.len() {
        match codes[i] {
            0 => *style = Style::default(),
            1 => style.bold = true,
            3 => style.italic = true,
            4 => style.underline = true,
            22 => style.bold = false,
            23 => style.italic = false,
            24 => style.underline = false,
            c @ 30..=37 => style.fg = Some(PALETTE[(c - 30) as usize].into()),
            c @ 90..=97 => style.fg = Some(PALETTE[(c - 82) as usize].into()),
            c @ 40..=47 => style.bg = Some(PALETTE[(c - 40) as usize].into()),
            c @ 100..=107 => style.bg = Some(PALETTE[(c - 92) as usize].into()),
            39 => style.fg = None,
            49 => style.bg = None,
            c @ (38 | 48) => {
                let color = match codes.get(i + 1) {
                    Some(5) => {
                        i += 2;
                        codes.get(i).map(|&n| xterm(n.min(255) as u8))
                    }
                    Some(2) => {
                        i += 4;
                        match (codes.get(i - 2), codes.get(i - 1), codes.get(i)) {
                            (Some(r), Some(g), Some(b)) => Some(format!(
                                "#{:02x}{:02x}{:02x}",
                                r.min(&255),
                                g.min(&255),
                                b.min(&255)
                            )),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if c == 38 {
                    style.fg = color;
                } else {
                    style.bg = color;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Split ANSI text into (text, style) runs. Non-color escapes are dropped.
fn ansi_runs(text: &str) -> Vec<(String, Style)> {
    let mut runs = vec![];
    let mut style = Style::default();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if c != '\r' {
                current.push(c);
            }
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                let mut params = String::new();
                let mut fin = None;
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        fin = Some(c);
                        break;
                    }
                    params.push(c);
                }
                if fin == Some('m') {
                    if !current.is_empty() {
                        runs.push((std::mem::take(&mut current), style.clone()));
                    }
                    apply_sgr(&mut style, &params);
                }
            }
            Some(']') => {
                // OSC: skip to BEL or ST.
                while let Some(c) = chars.next() {
                    if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {
                chars.next();
            }
        }
    }
    if !current.is_empty() {
        runs.push((current, style));
    }
    runs
}

pub(super) fn show_ansi(view: &gtk::TextView, text: &str) {
    let buffer = view.buffer();
    buffer.set_text("");
    let table = buffer.tag_table();
    let mut tags: HashMap<Style, gtk::TextTag> = HashMap::new();
    let mut end = buffer.end_iter();
    for (run, style) in ansi_runs(text.trim_end()) {
        if style == Style::default() {
            buffer.insert(&mut end, &run);
            continue;
        }
        let tag = tags
            .entry(style.clone())
            .or_insert_with(|| {
                let tag = gtk::TextTag::new(None);
                if let Some(fg) = &style.fg {
                    tag.set_foreground(Some(fg));
                }
                if let Some(bg) = &style.bg {
                    tag.set_background(Some(bg));
                }
                if style.bold {
                    tag.set_weight(700);
                }
                if style.italic {
                    tag.set_style(gtk::pango::Style::Italic);
                }
                if style.underline {
                    tag.set_underline(gtk::pango::Underline::Single);
                }
                table.add(&tag);
                tag
            })
            .clone();
        buffer.insert_with_tags(&mut end, &run, &[&tag]);
    }
    buffer.place_cursor(&buffer.start_iter());
}

pub(super) fn preview_view() -> gtk::TextView {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::None)
        .top_margin(10)
        .bottom_margin(10)
        .left_margin(12)
        .right_margin(12)
        .build();
    view.add_css_class("fastfetch-preview");
    view.buffer().set_text(LOADING);
    view
}

fn install_css() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    studio::install_css();
    let css = gtk::CssProvider::new();
    css.load_from_data(
        "textview.fastfetch-preview, textview.fastfetch-preview text { background-color: #11111b; color: #cdd6f4; font-size: 9pt; } textview.fastfetch-preview { border-radius: 10px; }",
    );
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Apply config files (already downloaded and prepared), backing up the
/// current config; offers to install fastfetch first when it's missing.
pub(super) fn apply_ready_plan(
    name: &str,
    files: Vec<(String, Vec<u8>)>,
    parent: &gtk::ApplicationWindow,
    message: &gtk::Label,
) {
    message.set_text(&format!("Applying {name}…"));
    let weak = parent.downgrade();
    // Unparented helpers the shared review flow expects.
    let status = crate::label("", "subtitle");
    let refresh = gtk::Button::new();
    let message_done = message.clone();
    let name = name.to_owned();
    let name_bg = name.clone();
    crate::system_tools::task(
        message,
        move || {
            let plan = plan(&name_bg, files)?;
            if !fastfetch_installed() {
                return Ok((plan, None));
            }
            let backup = apply_plan(&plan, &glib::user_config_dir(), &backups_dir())?;
            Ok((plan, Some(backup)))
        },
        move |(plan, backup): (workflow::Plan, Option<PathBuf>)| match backup {
            Some(backup) => {
                message_done.set_text(&format!(
                    "Applied {name}. Open a new terminal and run fastfetch to see it. Your previous config was backed up."
                ));
                crate::ux::undo_toast(&format!("Fastfetch · {name} applied"), move || {
                    match restore_snapshot(&backup, &glib::user_config_dir()) {
                        Ok(()) => crate::ux::toast("Previous fastfetch config restored"),
                        Err(e) => crate::ux::toast(&format!("Could not undo: {e}")),
                    }
                });
            }
            // fastfetch isn't installed: use the review flow, which installs it.
            None => {
                message_done
                    .set_text("Fastfetch is not installed. Review to install it and apply.");
                if let Some(parent) = weak.upgrade() {
                    workflow::review_dialog(
                        &parent,
                        plan,
                        workflow::Mode::Setup,
                        &status,
                        &refresh,
                        None,
                    );
                }
            }
        },
    );
}

#[derive(Clone, Copy)]
enum Action {
    Apply,
    Edit,
    Try,
}

/// Download and prepare an item's files with the chosen logo, then act on them.
fn run_action(
    action: Action,
    item: &Item,
    logo: &SharedLogo,
    parent: &gtk::ApplicationWindow,
    message: &gtk::Label,
) {
    message.set_text(&format!("Preparing {}…", item.name));
    let (item_bg, chosen) = (item.clone(), logo.borrow().clone());
    let (weak, message_done, name, id) = (
        parent.downgrade(),
        message.clone(),
        item.name.clone(),
        item.id.clone(),
    );
    crate::system_tools::task(
        message,
        move || prepared_files(&item_bg, &chosen),
        move |(files, prepared): (Vec<(String, Vec<u8>)>, Prepared)| {
            let Some(parent) = weak.upgrade() else {
                return;
            };
            message_done.set_text(&prepared.notes.join(" "));
            match action {
                Action::Apply => apply_ready_plan(&name, files, &parent, &message_done),
                Action::Edit => studio::edit_dialog(&parent, &name, files, &message_done),
                Action::Try => {
                    if let Err(e) = studio::try_in_terminal(&id, &files) {
                        message_done.set_text(&format!("Could not open a terminal: {e}"));
                    }
                }
            }
        },
    );
}

/// Fastfetch Studio's logo (same file as its website) and name, shown at the
/// top of the page this app absorbed.
fn studio_header() -> gtk::Box {
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.set_widget_name("fastfetch-studio-header");
    if let Ok(loader) = gtk::gdk_pixbuf::PixbufLoader::with_type("svg") {
        loader.set_size(40, 40);
        if loader
            .write(include_bytes!("../../assets/fastfetch-studio.svg"))
            .is_ok()
            && loader.close().is_ok()
            && let Some(pixbuf) = loader.pixbuf()
        {
            let logo = gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)));
            logo.set_pixel_size(40);
            logo.set_widget_name("fastfetch-studio-logo");
            header.append(&logo);
        }
    }
    let name = crate::label("Fastfetch Studio", "title-2");
    name.set_valign(gtk::Align::Center);
    header.append(&name);
    header
}

pub fn page(parent: &gtk::ApplicationWindow) -> gtk::Box {
    install_css();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_widget_name("fastfetch-page");
    page.append(&studio_header());
    let intro = crate::label(
        "Pick a fastfetch look. Previews are fastfetch’s real output on this PC. Apply replaces ~/.config/fastfetch/config.jsonc in one click and backs up your current config first.",
        "subtitle",
    );
    intro.set_wrap(true);
    page.append(&intro);
    let message = crate::label("", "subtitle");
    message.set_wrap(true);
    message.set_selectable(true);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search configs"));
    search.set_hexpand(true);
    bar.append(&search);
    let restore = gtk::Button::with_label("Restore previous config");
    let msg = message.clone();
    restore.connect_clicked(move |_| match latest_backup(BACKUP_ID, &backups_dir()) {
        Some(backup) => match restore_snapshot(&backup, &glib::user_config_dir()) {
            Ok(()) => msg.set_text("Restored the fastfetch config from before your last Apply."),
            Err(e) => msg.set_text(&format!("Could not restore: {e}")),
        },
        None => msg.set_text("Nothing to restore yet. Apply a config first."),
    });
    bar.append(&restore);
    if let Ok(uri) = glib::filename_to_uri(glib::user_config_dir().join("fastfetch"), None) {
        bar.append(&gtk::LinkButton::with_label(
            &uri,
            "Open fastfetch folder ↗",
        ));
    }
    page.append(&bar);
    page.append(&message);

    // Logo switcher (from Fastfetch Studio); its choice is used by Apply.
    let logo: SharedLogo = Rc::new(RefCell::new(Logo::Keep));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 14);
    list.append(&studio::panel(parent, logo.clone()));

    let favorites = Rc::new(RefCell::new(studio::favorites()));
    let mut pending: Vec<(Item, gtk::TextView, gtk::Picture)> = vec![];
    // (group, item id, search text, card) and (group, heading).
    let mut cards: Vec<(String, String, String, gtk::Widget)> = vec![];
    let mut headings: Vec<(String, gtk::Widget)> = vec![];
    let mut groups: Vec<String> = vec![];
    for item in items() {
        if groups.last() != Some(&item.group) {
            groups.push(item.group.clone());
            let heading = crate::label(&item.group, "name");
            heading.set_margin_top(8);
            heading.set_halign(gtk::Align::Start);
            list.append(&heading);
            headings.push((item.group.clone(), heading.upcast()));
        }
        let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        card.add_css_class("card");
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let name = crate::label(&item.name, "name");
        name.set_hexpand(true);
        name.set_halign(gtk::Align::Start);
        title.append(&name);
        let star = gtk::ToggleButton::new();
        star.add_css_class("flat");
        let set_star = |star: &gtk::ToggleButton| {
            let on = star.is_active();
            star.set_icon_name(if on {
                "starred-symbolic"
            } else {
                "non-starred-symbolic"
            });
            star.set_tooltip_text(Some(if on {
                "Remove from favorites"
            } else {
                "Add to favorites"
            }));
        };
        star.set_active(favorites.borrow().contains(&item.id));
        set_star(&star);
        let (id, favs) = (item.id.clone(), favorites.clone());
        star.connect_toggled(move |star| {
            set_star(star);
            studio::set_favorite(&id, star.is_active());
            if star.is_active() {
                favs.borrow_mut().insert(id.clone());
            } else {
                favs.borrow_mut().remove(&id);
            }
        });
        title.append(&star);
        card.append(&title);
        let desc = crate::label(&item.description, "subtitle");
        desc.set_wrap(true);
        card.append(&desc);
        let preview = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let picture = gtk::Picture::new();
        picture.set_can_shrink(true);
        picture.set_size_request(220, 220);
        picture.set_valign(gtk::Align::Center);
        picture.set_tooltip_text(Some(
            "Image logo · shown in Kitty-compatible terminals (Kitty, Ghostty, WezTerm, Konsole)",
        ));
        picture.set_visible(false);
        preview.append(&picture);
        let view = preview_view();
        preview.append(
            &gtk::ScrolledWindow::builder()
                .child(&view)
                .hexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Automatic)
                .vscrollbar_policy(gtk::PolicyType::Automatic)
                .min_content_height(340)
                .max_content_height(340)
                .build(),
        );
        card.append(&preview);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for (label, action, tooltip) in [
            (
                "Apply",
                Action::Apply,
                "Use this config, with your logo choice, and back up the current one",
            ),
            (
                "Edit…",
                Action::Edit,
                "Change the JSONC by hand before applying it",
            ),
            (
                "Try in terminal",
                Action::Try,
                "Run it in a terminal without applying, image logos included",
            ),
        ] {
            let button = gtk::Button::with_label(label);
            button.set_tooltip_text(Some(tooltip));
            if matches!(action, Action::Apply) {
                button.add_css_class("suggested-action");
            }
            let weak = parent.downgrade();
            let (it, logo, m) = (item.clone(), logo.clone(), message.clone());
            button.connect_clicked(move |_| {
                if let Some(parent) = weak.upgrade() {
                    run_action(action, &it, &logo, &parent, &m);
                }
            });
            actions.append(&button);
        }
        if let Some(url) = &item.url {
            actions.append(&gtk::LinkButton::with_label(url, "Source ↗"));
        }
        card.append(&actions);
        list.append(&card);
        cards.push((
            item.group.clone(),
            item.id.clone(),
            format!("{} {} {}", item.name, item.description, item.group).to_lowercase(),
            card.upcast(),
        ));
        pending.push((item, view, picture));
    }

    // Source filter (with Favorites), shown in the top bar with search.
    let mut choices = vec![
        format!("All sources ({})", cards.len()),
        "★ Favorites".to_owned(),
    ];
    choices.extend(groups.iter().map(|g| {
        let count = cards.iter().filter(|(group, ..)| group == g).count();
        format!("{g} ({count})")
    }));
    let filter =
        gtk::DropDown::from_strings(&choices.iter().map(String::as_str).collect::<Vec<_>>());
    filter.set_widget_name("fastfetch-source-filter");
    let refilter: Rc<dyn Fn()> = {
        let (filter, search, favorites) = (filter.clone(), search.clone(), favorites.clone());
        Rc::new(move || {
            let selected = filter.selected() as usize;
            let query = search.text().to_lowercase();
            let mut shown = std::collections::HashSet::new();
            for (group, id, text, card) in &cards {
                let visible = match selected {
                    0 => true,
                    1 => favorites.borrow().contains(id),
                    n => groups.get(n - 2) == Some(group),
                } && query.split_whitespace().all(|word| text.contains(word));
                card.set_visible(visible);
                if visible {
                    shown.insert(group.clone());
                }
            }
            for (group, heading) in &headings {
                heading.set_visible(shown.contains(group));
            }
        })
    };
    let r = refilter.clone();
    filter.connect_selected_notify(move |_| r());
    let r = refilter.clone();
    search.connect_search_changed(move |_| r());
    bar.prepend(&filter);

    page.append(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build(),
    );

    // Render previews the first time the page is shown, a few at a time.
    let pending = Rc::new(RefCell::new(Some(pending)));
    page.connect_map(move |_| {
        let Some(pending) = pending.borrow_mut().take() else {
            return;
        };
        if !fastfetch_installed() {
            for (_, view, _) in pending {
                view.buffer().set_text(
                    "Install fastfetch to see a live preview. Apply will offer to install it.",
                );
            }
            return;
        }
        let queue = Rc::new(RefCell::new(std::collections::VecDeque::from(pending)));
        for _ in 0..4 {
            next_preview(queue.clone());
        }
    });
    page
}

type Queue = Rc<RefCell<std::collections::VecDeque<(Item, gtk::TextView, gtk::Picture)>>>;

fn next_preview(queue: Queue) {
    let Some((item, view, picture)) = queue.borrow_mut().pop_front() else {
        return;
    };
    let errors = gtk::Label::new(None);
    let shown = view.clone();
    let errors_done = errors.clone();
    crate::system_tools::task_with_finish(
        &errors,
        move || {
            let (files, prepared) = prepared_files(&item, &Logo::Keep)?;
            render_files(&item.id, files, &prepared)
        },
        move |(text, image): (String, Option<PathBuf>)| {
            if text.trim().is_empty() {
                shown
                    .buffer()
                    .set_text("(This config shows only its image logo.)");
            } else {
                show_ansi(&shown, &text);
            }
            if let Some(image) = image
                && let Ok(pixbuf) =
                    gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&image, 440, 440, true)
            {
                picture.set_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)));
                picture.set_visible(true);
            }
        },
        move || {
            let buffer = view.buffer();
            if buffer.text(&buffer.start_iter(), &buffer.end_iter(), false) == LOADING {
                buffer.set_text(&format!("Preview unavailable. {}", errors_done.text()));
            }
            next_preview(queue.clone());
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_entries_are_pinned_github_files() {
        assert!(catalog().len() >= 4);
        let mut ids = std::collections::HashSet::new();
        for item in items() {
            assert!(ids.insert(item.id.clone()), "duplicate {}", item.id);
            for url in item.url.iter().chain(item.extras.iter().map(|(u, _)| u)) {
                assert!(
                    community::pinned_raw_url(&json!({ "url": url })).is_ok(),
                    "{url}"
                );
            }
            for (_, target) in &item.extras {
                assert!(target.starts_with("fastfetch/") && !target.contains(".."));
                assert!(
                    item.replace
                        .iter()
                        .any(|(_, to)| to.contains(target.as_str()))
                );
            }
        }
        assert!(ids.len() >= 60);
    }
    #[test]
    fn apply_writes_config_and_logo_with_backup() {
        let base = std::env::temp_dir().join(format!("archeasy-ff-{}", std::process::id()));
        let (root, backups) = (base.join("config"), base.join("backups"));
        fs::create_dir_all(root.join("fastfetch")).unwrap();
        fs::write(root.join("fastfetch/config.jsonc"), "old").unwrap();
        let item = items()
            .into_iter()
            .find(|i| i.id == "fastfetch-maheswara-01")
            .unwrap();
        let mut config = br#"{"logo":{"source":"~/.config/fastfetch/image/image.png"}}"#.to_vec();
        for (from, to) in &item.replace {
            config = substitute_text(&config, from, to);
        }
        let files = vec![
            (TARGET.to_owned(), config),
            (item.extras[0].1.clone(), b"\x89PNG fake".to_vec()),
        ];
        let backup = apply_plan(&plan(&item.name, files).unwrap(), &root, &backups).unwrap();
        let written = fs::read_to_string(root.join("fastfetch/config.jsonc")).unwrap();
        assert!(written.contains(&format!("{}/fastfetch/image/image.png", root.display())));
        assert_eq!(
            fs::read(root.join("fastfetch/image/image.png")).unwrap(),
            b"\x89PNG fake"
        );
        assert_eq!(latest_backup(BACKUP_ID, &backups), Some(backup.clone()));
        restore_snapshot(&backup, &root).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("fastfetch/config.jsonc")).unwrap(),
            "old"
        );
        let _ = fs::remove_dir_all(&base);
    }
    #[test]
    fn lfs_pointers_are_detected() {
        let oid = "c96db050ea14f643097983ef88a64d40f0e2ad2b4d4a77f3545802a052d1a329";
        let pointer =
            format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 1316077\n");
        assert_eq!(lfs_oid(pointer.as_bytes()).as_deref(), Some(oid));
        assert_eq!(lfs_oid(b"\x89PNG\r\n"), None);
        assert_eq!(
            lfs_oid(b"version https://git-lfs.github.com/spec/v1\noid sha256:xyz\n"),
            None
        );
    }
    #[test]
    fn ansi_colors_become_runs() {
        let runs = ansi_runs("\u{1b}[1;34mOS\u{1b}[0m: Arch\u{1b}[38;2;255;0;16m!\u{1b}[?25l");
        assert_eq!(runs[0].0, "OS");
        assert!(runs[0].1.bold);
        assert_eq!(runs[0].1.fg.as_deref(), Some(PALETTE[4]));
        assert_eq!(runs[1], (": Arch".to_string(), Style::default()));
        assert_eq!(runs[2].1.fg.as_deref(), Some("#ff0010"));
        let mut style = Style::default();
        apply_sgr(&mut style, "48;5;196");
        assert_eq!(style.bg.as_deref(), Some("#ff0000"));
    }
    #[test]
    #[ignore = "requires a desktop and network; writes a screenshot to ARCHEASY_SHOT"]
    fn fastfetch_page_renders_previews() {
        adw::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.github.archeasy.FastfetchTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gtk::gio::Cancellable::NONE).unwrap();
        let window = gtk::ApplicationWindow::builder()
            .application(&app)
            .default_width(900)
            .default_height(1100)
            .build();
        window.set_child(Some(&page(&window)));
        window.present();
        let ctx = glib::MainContext::default();
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(30) {
            ctx.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        fn walk(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
            out.push(w.clone());
            let mut child = w.first_child();
            while let Some(c) = child {
                walk(&c, out);
                child = c.next_sibling();
            }
        }
        let mut all = vec![];
        walk(window.upcast_ref(), &mut all);
        let mut bad = vec![];
        let mut count = 0;
        for view in all.iter().filter_map(|w| w.downcast_ref::<gtk::TextView>()) {
            count += 1;
            let b = view.buffer();
            let text = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            if text == LOADING || text.starts_with("Preview unavailable") {
                bad.push(text);
            }
        }
        eprintln!("previews: {count}, not rendered: {bad:?}");
        if let Ok(index) = std::env::var("ARCHEASY_FILTER")
            && let Some(filter) = all
                .iter()
                .find(|w| w.widget_name() == "fastfetch-source-filter")
                .and_then(|w| w.downcast_ref::<gtk::DropDown>())
        {
            filter.set_selected(index.parse().unwrap());
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(2) {
                ctx.iteration(false);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        if let Ok(mode) = std::env::var("ARCHEASY_LOGO_MODE")
            && let Some(panel) = all
                .iter()
                .find(|w| w.widget_name() == "fastfetch-logo-panel")
                .and_then(|w| w.downcast_ref::<gtk::Expander>())
        {
            panel.set_expanded(true);
            let mut inner = vec![];
            walk(panel.upcast_ref(), &mut inner);
            if let Some(dropdown) = inner.iter().find_map(|w| w.downcast_ref::<gtk::DropDown>()) {
                dropdown.set_selected(mode.parse().unwrap());
            }
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(8) {
                ctx.iteration(false);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        eprintln!(
            "window {}x{} mapped={}",
            window.width(),
            window.height(),
            window.is_mapped()
        );
        window.present();
        let paintable = gtk::WidgetPaintable::new(Some(&window));
        let start = std::time::Instant::now();
        let node = loop {
            ctx.iteration(false);
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(
                &snapshot,
                f64::from(window.width()),
                f64::from(window.height()),
            );
            if let Some(node) = snapshot.to_node() {
                break node;
            }
            assert!(
                start.elapsed() < std::time::Duration::from_secs(10),
                "no frame"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let path = std::env::var("ARCHEASY_SHOT").unwrap_or("/tmp/archeasy-fastfetch.png".into());
        window
            .renderer()
            .unwrap()
            .render_texture(&node, None)
            .save_to_png(&path)
            .unwrap();
    }
}
