//! "Fastfetch" sidebar page: a gallery of fastfetch configs with a live
//! preview (fastfetch's real output on this machine, rendered with its ANSI
//! colors) and one-click Apply. Community configs are pinned to an exact
//! commit and downloaded on demand (not bundled). Every apply saves a backup
//! under one shared ID so "Restore previous config" and the undo toast work.
use super::*;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

const TARGET: &str = "fastfetch/config.jsonc";
const BACKUP_ID: &str = "fastfetch-gallery";
const LOADING: &str = "Loading preview…";

#[derive(Clone)]
struct Item {
    id: String,
    name: String,
    group: String,
    description: String,
    url: Option<String>,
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
            builtin: Some(p),
        })
        .collect();
    for source in catalog() {
        let group = source["group"].as_str().unwrap_or("Community").to_owned();
        for entry in source["entries"].as_array().cloned().unwrap_or_default() {
            items.push(Item {
                id: entry["id"].as_str().unwrap_or_default().into(),
                name: entry["name"].as_str().unwrap_or("Fastfetch config").into(),
                group: group.clone(),
                description: entry["description"].as_str().unwrap_or_default().into(),
                url: entry["url"].as_str().map(str::to_owned),
                builtin: None,
            });
        }
    }
    items
}

/// Turn a gallery entry into a community-style pinned GitHub file entry.
fn community_entry(item: &Item) -> Value {
    let url = item.url.as_deref().unwrap_or_default();
    let commit = url.split('/').nth(6).unwrap_or_default();
    json!({"id":item.id,"name":item.name,"url":url,"commit":commit,"target":TARGET,"dependencies":["fastfetch"]})
}

/// The files this item writes, downloading (and caching) community configs.
fn files(item: &Item) -> Result<Vec<(String, Vec<u8>)>, String> {
    if let Some(preset) = item.builtin {
        return Ok(workflow::Plan::builtin(preset).files);
    }
    let entry = community_entry(item);
    let commit = entry["commit"].as_str().unwrap_or_default();
    let cache = glib::user_cache_dir().join("archeasy/fastfetch-gallery");
    let path = cache.join(format!(
        "{}-{}.jsonc",
        item.id,
        &commit[..commit.len().min(12)]
    ));
    if let Ok(bytes) = fs::read(&path) {
        return Ok(vec![(TARGET.into(), bytes)]);
    }
    let plan = community::download(&entry)?;
    let bytes = plan
        .files
        .into_iter()
        .find(|(p, _)| p == TARGET)
        .ok_or("Download contained no fastfetch config")?
        .1;
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes, 0o600)?;
    Ok(vec![(TARGET.into(), bytes)])
}

fn plan(item: &Item, files: Vec<(String, Vec<u8>)>) -> Result<workflow::Plan, String> {
    workflow::Plan::parse(&json!({
        "id": BACKUP_ID,
        "name": format!("Fastfetch · {}", item.name),
        "files": files.iter().map(|(p, b)| json!({"path":p,"bytes":b})).collect::<Vec<_>>(),
        "dependencies": ["fastfetch"],
    }))
}

fn fastfetch_installed() -> bool {
    std::process::Command::new("fastfetch")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Run fastfetch with this config and return its colored text output.
fn render(item: &Item) -> Result<String, String> {
    let files = files(item)?;
    let dir = glib::user_cache_dir()
        .join("archeasy/fastfetch-gallery/preview")
        .join(&item.id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, bytes) in &files {
        let rel = name.trim_start_matches("fastfetch/");
        // The bundled image preset points at __CONFIG_DIR__/fastfetch/arch.png.
        let bytes = substitute_text(bytes, "__CONFIG_DIR__/fastfetch", &dir.to_string_lossy());
        write_atomic(&dir.join(rel), &bytes, 0o600)?;
    }
    let mut child = std::process::Command::new("fastfetch")
        .args(["--pipe", "false", "-c"])
        .arg(dir.join("config.jsonc"))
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
    if text.trim().is_empty() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(text)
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

fn show_ansi(view: &gtk::TextView, text: &str) {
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

fn preview_view() -> gtk::TextView {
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

fn apply_item(
    item: &Item,
    parent: &gtk::ApplicationWindow,
    message: &gtk::Label,
    status: &gtk::Label,
    refresh: &gtk::Button,
) {
    message.set_text(&format!("Applying {}…", item.name));
    let item_bg = item.clone();
    let weak = parent.downgrade();
    let status = status.clone();
    let refresh = refresh.clone();
    let message_done = message.clone();
    let name = item.name.clone();
    crate::system_tools::task(
        message,
        move || {
            let plan = plan(&item_bg, files(&item_bg)?)?;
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

pub fn page(parent: &gtk::ApplicationWindow) -> gtk::Box {
    install_css();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_widget_name("fastfetch-page");
    let intro = crate::label(
        "Pick a fastfetch look. Previews are fastfetch’s real output on this PC. Apply replaces ~/.config/fastfetch/config.jsonc in one click and backs up your current config first.",
        "subtitle",
    );
    intro.set_wrap(true);
    page.append(&intro);
    let message = crate::label("", "subtitle");
    message.set_wrap(true);
    message.set_selectable(true);
    // Unparented helpers the shared review flow expects.
    let status = crate::label("", "subtitle");
    let refresh = gtk::Button::new();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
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

    let list = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let mut pending: Vec<(Item, gtk::TextView)> = vec![];
    let mut last_group = String::new();
    for item in items() {
        if item.group != last_group {
            last_group = item.group.clone();
            let heading = crate::label(&item.group, "name");
            heading.set_margin_top(8);
            heading.set_halign(gtk::Align::Start);
            list.append(&heading);
        }
        let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        card.add_css_class("card");
        card.append(&crate::label(&item.name, "name"));
        let desc = crate::label(&item.description, "subtitle");
        desc.set_wrap(true);
        card.append(&desc);
        let view = preview_view();
        card.append(
            &gtk::ScrolledWindow::builder()
                .child(&view)
                .hscrollbar_policy(gtk::PolicyType::Automatic)
                .vscrollbar_policy(gtk::PolicyType::Automatic)
                .min_content_height(340)
                .max_content_height(340)
                .propagate_natural_height(true)
                .build(),
        );
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let apply = gtk::Button::with_label("Apply");
        apply.add_css_class("suggested-action");
        let weak = parent.downgrade();
        let (it, m, s, r) = (
            item.clone(),
            message.clone(),
            status.clone(),
            refresh.clone(),
        );
        apply.connect_clicked(move |_| {
            if let Some(parent) = weak.upgrade() {
                apply_item(&it, &parent, &m, &s, &r);
            }
        });
        actions.append(&apply);
        if let Some(url) = &item.url {
            actions.append(&gtk::LinkButton::with_label(url, "Source ↗"));
        }
        card.append(&actions);
        list.append(&card);
        pending.push((item, view));
    }
    page.append(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build(),
    );

    // Render previews the first time the page is shown, not at startup.
    let pending = Rc::new(RefCell::new(Some(pending)));
    page.connect_map(move |_| {
        let Some(pending) = pending.borrow_mut().take() else {
            return;
        };
        if !fastfetch_installed() {
            for (_, view) in pending {
                view.buffer().set_text(
                    "Install fastfetch to see a live preview. Apply will offer to install it.",
                );
            }
            return;
        }
        for (item, view) in pending {
            let errors = gtk::Label::new(None);
            let shown = view.clone();
            let failed = view.clone();
            let errors_done = errors.clone();
            crate::system_tools::task_with_finish(
                &errors,
                move || render(&item),
                move |text: String| show_ansi(&shown, &text),
                move || {
                    let buffer = failed.buffer();
                    if buffer.text(&buffer.start_iter(), &buffer.end_iter(), false) == LOADING {
                        buffer.set_text(&format!("Preview unavailable. {}", errors_done.text()));
                    }
                },
            );
        }
    });
    page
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
            if item.builtin.is_none() {
                let entry = community_entry(&item);
                assert!(community::pinned_raw_url(&entry).is_ok(), "{entry}");
            }
        }
        assert!(ids.len() >= 17);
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
        while start.elapsed() < std::time::Duration::from_secs(25) {
            ctx.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let paintable = gtk::WidgetPaintable::new(Some(&window));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(
            &snapshot,
            f64::from(window.width()),
            f64::from(window.height()),
        );
        let node = snapshot.to_node().unwrap();
        let path = std::env::var("ARCHEASY_SHOT").unwrap_or("/tmp/archeasy-fastfetch.png".into());
        window
            .renderer()
            .unwrap()
            .render_texture(&node, None)
            .save_to_png(&path)
            .unwrap();
    }
}
