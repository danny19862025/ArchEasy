use super::*;
use serde_json::json;
use std::{cell::RefCell, io::Write, path::PathBuf, rc::Rc};

const HELPER: &str = include_str!("../scripts/portable-snapshot.py");
fn run(mut request: serde_json::Value) -> Result<String, String> {
    request["helper"] = json!(HELPER);
    let mut child = Command::new("python3")
        .args(["-c", HELPER])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let write = child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes());
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).trim().to_owned());
    }
    write.map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

// Turn a file-chooser result into a local path or a message for the status line.
fn chosen(result: Result<gtk::gio::File, glib::Error>) -> Result<PathBuf, String> {
    match result {
        Ok(file) => file.path().ok_or_else(|| {
            format!(
                "{} is not a local folder. Choose a folder on this computer.",
                file.uri()
            )
        }),
        Err(e)
            if e.matches(gtk::DialogError::Dismissed) || e.matches(gtk::DialogError::Cancelled) =>
        {
            Err("Cancelled. Nothing was saved.".into())
        }
        Err(e) => Err(format!("The file window failed: {e}")),
    }
}
#[allow(deprecated)]
fn tell(owner: &glib::WeakRef<gtk::Dialog>, title: &str, text: &str) {
    gtk::AlertDialog::builder()
        .message(title)
        .detail(text)
        .buttons(["OK"])
        .build()
        .show(owner.upgrade().as_ref());
}
// Progress is shared through a private file the helper rewrites atomically.
fn progress_path() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    glib::user_runtime_dir().join(format!(
        "archeasy-snapshot-{}-{nanos}.json",
        std::process::id()
    ))
}
struct Watch(Rc<std::cell::Cell<bool>>, gtk::ProgressBar);
impl Watch {
    fn stop(&self) {
        self.0.set(false);
        self.1.set_visible(false);
    }
}
fn progress_text(value: &serde_json::Value) -> (Option<f64>, String) {
    let n = |key: &str| value[key].as_u64().unwrap_or(0);
    match value["phase"].as_str().unwrap_or("") {
        "apps" => (None, "Listing installed apps…".into()),
        "scan" => (None, format!("Scanning… {} files found", n("files_total"))),
        "copy" => {
            let fraction = if n("total") == 0 {
                1.0
            } else {
                (n("done") as f64 / n("total") as f64).min(1.0)
            };
            (
                Some(fraction),
                format!(
                    "Copying {} / {} files — {:.0}%",
                    n("files"),
                    n("files_total"),
                    fraction * 100.0
                ),
            )
        }
        "finish" => (Some(1.0), "Finishing ZIP…".into()),
        _ => (None, "Starting…".into()),
    }
}
fn watch_progress(bar: &gtk::ProgressBar, path: PathBuf) -> Watch {
    let running = Rc::new(std::cell::Cell::new(true));
    bar.set_fraction(0.0);
    bar.set_text(Some("Starting…"));
    bar.set_visible(true);
    let (flag, bar_tick) = (running.clone(), bar.clone());
    glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        if !flag.get() {
            return glib::ControlFlow::Break;
        }
        if let Ok(value) = std::fs::read(&path)
            .map_err(|_| ())
            .and_then(|b| serde_json::from_slice(&b).map_err(|_| ()))
        {
            let (fraction, text) = progress_text(&value);
            bar_tick.set_text(Some(&text));
            match fraction {
                Some(f) => bar_tick.set_fraction(f),
                None => bar_tick.pulse(),
            }
        } else {
            bar_tick.pulse();
        }
        glib::ControlFlow::Continue
    });
    Watch(running, bar.clone())
}
fn pulse(bar: &gtk::ProgressBar, text: &str) -> Watch {
    let running = Rc::new(std::cell::Cell::new(true));
    bar.set_text(Some(text));
    bar.set_visible(true);
    let (flag, bar_tick) = (running.clone(), bar.clone());
    glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        if !flag.get() {
            return glib::ControlFlow::Break;
        }
        bar_tick.pulse();
        glib::ControlFlow::Continue
    });
    Watch(running, bar.clone())
}
type Choices = Rc<RefCell<Vec<(gtk::CheckButton, PathBuf)>>>;
fn add(choices: &Choices, list: &gtk::Box, path: PathBuf) {
    if choices.borrow().iter().any(|(_, old)| old == &path) {
        return;
    }
    let check = gtk::CheckButton::with_label(&path.to_string_lossy());
    check.set_active(false);
    if let Some(label) = check.child().and_downcast::<gtk::Label>() {
        label.set_wrap(true);
        label.set_xalign(0.0);
    }
    list.append(&check);
    choices.borrow_mut().push((check, path));
}

const INSTRUCTIONS: &str = "Create a snapshot for another computer

1. Close the apps whose files you want to back up.
2. Leave ‘Include installed app lists…’ ticked to include the Arch Linux app installer and managed configs.
3. Tick the files and folders to copy. Use Add files… or Add folder… for other locations inside your home folder. Added paths must also be ticked.
4. For custom/local apps, include Projects, .local/bin, .local/share/applications and their settings/data. Include .config for settings and .var/app for Flatpak data. Only select folders you need.
5. Click Create snapshot / backup ZIP… and save it somewhere outside all selected folders, such as a USB drive or an unselected Downloads folder.
6. Wait for ‘Saved…’ before closing ArchEasy or removing the drive. Copy that ZIP to the other computer.

Make a files-only backup

Untick ‘Include installed app lists…’, tick your files/folders, then create the ZIP. Keep another copy on an external drive. The ZIP is private but is not encrypted; it may contain passwords and tokens.

Restore using ArchEasy

1. Open Snapshots & backups… at the top of the main window.
2. Click Verify & unpack backup… and choose your ZIP.
3. Choose a parent folder. ArchEasy creates a new archeasy-restored-… folder there, verifies the file checksums and unpacks the backup.
4. Open that new folder in your file manager. Review home/ and copy the files you want into your home folder. Back up current files before replacing them.
5. On another Arch Linux computer, review my-system.sh, open a terminal in the unpacked folder and run: bash my-system.sh
6. Follow the password, package and build-review prompts. Custom apps may need rebuilding or their original dependencies. Restart restored apps afterward.

Restore without ArchEasy

Extract restore-snapshot.py from the ZIP and review it. Open a terminal in that folder and run:
python3 restore-snapshot.py restore /path/to/snapshot.zip /path/to/NEW_FOLDER

Replace both paths with your actual paths; NEW_FOLDER must not exist. Then follow steps 4–6 above. The ZIP also contains README.txt with these restore instructions.

What is included

Packaged apps reinstall from current repositories, rather than preserving exact versions. Vendor or unavailable packages need their original installation source. Personal files are included only when selected. Links and special files are skipped and counted. Limit: 20 GiB / 200,000 entries. Unpacking never replaces your live files or runs the installer automatically.";

fn instructions(parent: &gtk::ApplicationWindow) {
    let window = gtk::Window::builder()
        .title("Snapshot & backup instructions")
        .transient_for(parent)
        .modal(true)
        .default_width(680)
        .default_height(660)
        .build();
    about::follow_theme(parent, &window);
    window.set_widget_name("snapshot-instructions");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 16);
    system_tools::margins(&body);
    let text = label(INSTRUCTIONS, "");
    text.set_wrap(true);
    text.set_selectable(true);
    text.set_max_width_chars(75);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&text)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    body.append(&scroll);
    let close = gtk::Button::with_label("Close instructions");
    close.set_halign(gtk::Align::End);
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    body.append(&close);
    window.set_child(Some(&body));
    window.present();
}

#[allow(deprecated)]
pub(crate) fn dialog(parent: &gtk::ApplicationWindow) {
    let dialog = gtk::Dialog::builder()
        .title("Snapshots & file backups")
        .transient_for(parent)
        .modal(true)
        .default_width(720)
        .default_height(640)
        .build();
    about::follow_theme(parent, dialog.upcast_ref());
    dialog.set_widget_name("portable-snapshot-dialog");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    system_tools::margins(&body);
    let help = gtk::Button::with_label("How to create, transfer & restore a backup…");
    help.set_widget_name("snapshot-instructions-button");
    help.set_halign(gtk::Align::Start);
    let weak = parent.downgrade();
    help.connect_clicked(move |_| {
        if let Some(parent) = weak.upgrade() {
            instructions(&parent);
        }
    });
    body.append(&help);
    let steps = label(
        "1. Choose apps and files below.  2. Create a ZIP outside the selected folders.  3. Copy it to the other computer and use Verify & unpack backup…",
        "subtitle",
    );
    steps.set_wrap(true);
    body.append(&steps);
    let note = label(
        "Save one ZIP for another computer or keep a local file backup. Close apps before capture. Select your app data, local programs and personal files below. SSH/GPG keys, credential stores, browser profiles, links and special files are excluded. Inside folders, caches, cookie/login storage, node_modules, VM images and files that are busy or unreadable are skipped. Limit: 20 GiB / 200,000 entries. ZIP contents may contain passwords; keep the backup private.",
        "subtitle",
    );
    note.set_wrap(true);
    body.append(&note);
    let apps = gtk::CheckButton::with_label(
        "Include installed app lists, managed configs and my-system.sh installer (Arch Linux)",
    );
    apps.set_widget_name("snapshot-include-apps");
    apps.set_active(true);
    body.append(&apps);
    let hint = label(
        "Packaged apps are reinstalled from current repositories. Select Projects and local app folders for custom programs. Untick app lists for a files-only backup. No personal files are selected automatically.",
        "subtitle",
    );
    hint.set_wrap(true);
    body.append(&hint);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    list.set_widget_name("snapshot-sources");
    let choices: Choices = Rc::new(RefCell::new(vec![]));
    let home = glib::home_dir();
    for name in [
        "Documents",
        "Pictures",
        "Desktop",
        "Projects",
        ".config",
        ".local/bin",
        ".local/share/applications",
        ".local/share",
        ".var/app",
    ] {
        let path = home.join(name);
        if path.exists() && !path.is_symlink() {
            add(&choices, &list, path);
        }
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(180)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    body.append(&scroll);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    for folder in [false, true] {
        let button = gtk::Button::with_label(if folder {
            "Add folder…"
        } else {
            "Add files…"
        });
        let weak = dialog.downgrade();
        let choices = choices.clone();
        let list = list.clone();
        button.connect_clicked(move |_| {
            let Some(parent) = weak.upgrade() else {
                return;
            };
            let chooser = gtk::FileDialog::builder()
                .title("Select files inside your home folder")
                .initial_folder(&gtk::gio::File::for_path(glib::home_dir()))
                .build();
            let choices = choices.clone();
            let list = list.clone();
            if folder {
                chooser.select_folder(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
                    if let Ok(file) = result
                        && let Some(path) = file.path()
                    {
                        add(&choices, &list, path);
                    }
                });
            } else {
                chooser.open_multiple(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
                    if let Ok(files) = result {
                        for file in files.iter::<gtk::gio::File>().filter_map(Result::ok) {
                            if let Some(path) = file.path() {
                                add(&choices, &list, path);
                            }
                        }
                    }
                });
            }
        });
        buttons.append(&button);
    }
    body.append(&buttons);
    let status = label(
        "Choose files and create a ZIP, or unpack an existing snapshot for review.",
        "subtitle",
    );
    status.set_widget_name("snapshot-status");
    status.set_wrap(true);
    status.set_selectable(true);
    body.append(&status);
    let bar = gtk::ProgressBar::builder()
        .show_text(true)
        .visible(false)
        .build();
    bar.set_widget_name("snapshot-progress");
    body.append(&bar);
    let create = gtk::Button::with_label("Create snapshot / backup ZIP…");
    create.set_widget_name("snapshot-create");
    create.add_css_class("suggested-action");
    body.append(&create);
    let restore = gtk::Button::with_label("Verify & unpack backup…");
    restore.set_widget_name("snapshot-unpack");
    body.append(&restore);
    dialog.content_area().append(&body);
    dialog.add_button("Close", gtk::ResponseType::Close);
    dialog.connect_response(|dialog, _| dialog.close());
    // File choosers are parented to this modal dialog, not the main window:
    // parenting them to the (blocked) main window left this dialog unusable.
    let weak = dialog.downgrade();
    let status_create = status.clone();
    let form = body.clone();
    let bar_create = bar.clone();
    create.connect_clicked(move |_| {
        let Some(parent) = weak.upgrade() else { return; };
        let paths: Vec<_> = choices.borrow().iter().filter(|(c, _)| c.is_active()).map(|(_, p)| p.clone()).collect();
        let include_apps = apps.is_active();
        if paths.is_empty() && !include_apps {
            status_create.set_text("Select files/folders or include installed app lists first.");
            return;
        }
        let status = status_create.clone();
        let form = form.clone();
        let bar = bar_create.clone();
        let owner = parent.downgrade();
        let name = format!("archeasy-snapshot-{}.zip", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs());
        let mut chooser = gtk::FileDialog::builder().title("Save portable snapshot outside selected folders").initial_name(name);
        if let Some(documents) = glib::user_special_dir(glib::UserDirectory::Documents).filter(|d| d.is_dir()) {
            chooser = chooser.initial_folder(&gtk::gio::File::for_path(documents));
        }
        chooser.build().save(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
            let destination = match chosen(result) {
                Ok(path) => path,
                Err(message) => { status.set_text(&message); return; }
            };
            form.set_sensitive(false);
            status.set_text("Creating snapshot… Keep ArchEasy open until it finishes.");
            let done = status.clone();
            let failed = status.clone();
            let (ok_owner, err_owner) = (owner.clone(), owner.clone());
            let progress_file = progress_path();
            let watch = watch_progress(&bar, progress_file.clone());
            let write_to = progress_file.clone();
            let remembered = destination.clone();
            system_tools::task_with_finish(&status, move || {
                let script = if include_apps {
                    let _ = std::fs::write(&write_to, r#"{"phase":"apps"}"#);
                    system_export::inventory("")?
                } else { String::new() };
                run(json!({"home":glib::home_dir(), "destination":destination, "paths":paths, "script":script, "progress":write_to}))
            }, move |message| { remember_backup(&remembered); done.set_text(&message); tell(&ok_owner, "Backup saved", &message); }, move || {
                watch.stop();
                let _ = std::fs::remove_file(&progress_file);
                form.set_sensitive(true);
                let text = failed.text();
                if !text.starts_with("Saved ") && !text.starts_with("Creating") {
                    tell(&err_owner, "Backup failed", &text);
                }
            });
        });
    });
    let weak = dialog.downgrade();
    let form = body.clone();
    restore.connect_clicked(move |_| {
        let Some(parent) = weak.upgrade() else { return; };
        let weak = parent.downgrade();
        let status = status.clone();
        let form = form.clone();
        let bar = bar.clone();
        gtk::FileDialog::builder().title("Choose an ArchEasy snapshot ZIP").build().open(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
            let source = match chosen(result) { Ok(path) => path, Err(message) => { status.set_text(&message); return; } };
            let Some(parent) = weak.upgrade() else { return; };
            gtk::FileDialog::builder().title("Choose a parent folder for unpacking").build().select_folder(Some(&parent), gtk::gio::Cancellable::NONE, move |result| {
                let folder = match chosen(result) { Ok(path) => path, Err(message) => { status.set_text(&message); return; } };
                let destination = folder.join(format!("archeasy-restored-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
                form.set_sensitive(false);
                status.set_text("Verifying and unpacking backup… Keep ArchEasy open.");
                let done = status.clone();
                let watch = pulse(&bar, "Verifying and unpacking…");
                system_tools::task_with_finish(&status, move || run(json!({"action":"restore", "source":source, "destination":destination})), move |message| done.set_text(&message), move || { watch.stop(); form.set_sensitive(true); });
            });
        });
    });
    dialog.present();
}

// ---- Delete / restore backups -------------------------------------------

/// Remembered backup ZIPs (one path per line), so ZIPs saved anywhere are listed.
fn backup_index() -> PathBuf {
    glib::home_dir().join(".local/state/archeasy/backup-zips.txt")
}
pub(crate) fn remember_backup(path: &std::path::Path) {
    let index = backup_index();
    if let Some(dir) = index.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(index)
    {
        let _ = writeln!(file, "{}", path.display());
    }
}
fn is_backup_name(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("archeasy-") && n.ends_with(".zip"))
}
/// ArchEasy ZIPs from the index plus Documents, Downloads, Desktop and home; newest first.
pub(crate) fn find_backups(
    home: &std::path::Path,
    index: &std::path::Path,
) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut candidates: Vec<PathBuf> = std::fs::read_to_string(index)
        .unwrap_or_default()
        .lines()
        .map(PathBuf::from)
        .collect();
    for dir in ["Documents", "Downloads", "Desktop", ""] {
        if let Ok(entries) = std::fs::read_dir(home.join(dir)) {
            candidates.extend(
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| is_backup_name(p)),
            );
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut found: Vec<_> = candidates
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .filter_map(|p| {
            let meta = std::fs::symlink_metadata(&p).ok()?;
            meta.is_file().then(|| {
                (
                    p,
                    meta.len(),
                    meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                )
            })
        })
        .collect();
    found.sort_by_key(|entry| std::cmp::Reverse(entry.2));
    found
}
fn describe(size: u64, modified: std::time::SystemTime) -> String {
    let when = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| glib::DateTime::from_unix_local(d.as_secs() as i64).ok())
        .and_then(|d| d.format("%d %b %Y, %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_default();
    format!("{:.1} MB · {when}", size as f64 / 1_000_000.0)
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Manage {
    Delete,
    Restore,
}
fn alert(window: &gtk::Window, title: &str, text: &str) {
    gtk::AlertDialog::builder()
        .message(title)
        .detail(text)
        .buttons(["OK"])
        .build()
        .show(Some(window));
}
fn timeshift_installed() -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|d| d.join("timeshift-launcher").is_file())
    })
}
pub(crate) fn manage(parent: &gtk::ApplicationWindow, mode: Manage) {
    let title = if mode == Manage::Delete {
        "Delete backups"
    } else {
        "Restore a backup"
    };
    let window = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(680)
        .default_height(560)
        .build();
    window.set_widget_name(if mode == Manage::Delete {
        "backup-delete-window"
    } else {
        "backup-restore-window"
    });
    about::follow_theme(parent, window.upcast_ref());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    system_tools::margins(&body);
    let intro = label(
        if mode == Manage::Delete {
            "ArchEasy backup ZIPs on this computer. Delete moves the file to the Trash, so you can still get it back."
        } else {
            "ArchEasy backup ZIPs on this computer. Restore verifies the ZIP and unpacks it into a new folder you choose; your live files are never overwritten."
        },
        "subtitle",
    );
    intro.set_wrap(true);
    body.append(&intro);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    list.set_widget_name("backup-list");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(200)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    body.append(&scroll);
    let other = gtk::Button::with_label(if mode == Manage::Delete {
        "Choose another ZIP to delete…"
    } else {
        "Choose another ZIP to restore…"
    });
    other.set_halign(gtk::Align::Start);
    body.append(&other);
    let status = label("", "subtitle");
    status.set_wrap(true);
    status.set_selectable(true);
    body.append(&status);
    let bar = gtk::ProgressBar::builder()
        .show_text(true)
        .visible(false)
        .build();
    body.append(&bar);
    // System snapshots are handled by Timeshift/Snapper, not by these ZIP tools.
    let system = gtk::Box::new(gtk::Orientation::Vertical, 8);
    if timeshift_installed() {
        let open = gtk::Button::with_label(if mode == Manage::Delete {
            "Delete system snapshots in Timeshift…"
        } else {
            "Restore a system snapshot in Timeshift…"
        });
        open.set_halign(gtk::Align::Start);
        let st = status.clone();
        open.connect_clicked(move |_| {
            if let Err(e) = Command::new("timeshift-launcher").spawn() {
                st.set_text(&format!("Could not open Timeshift: {e}"));
            }
        });
        system.append(&open);
    }
    let guide = label("Loading guide…", "subtitle");
    guide.set_wrap(true);
    guide.set_selectable(true);
    system.append(&guide);
    let expander = gtk::Expander::builder()
        .label("System snapshots (Timeshift / Snapper)")
        .child(&system)
        .build();
    body.append(&expander);
    let action = if mode == Manage::Delete {
        "policy"
    } else {
        "recovery"
    };
    let guide_done = guide.clone();
    system_tools::task(
        &guide,
        move || crate::management::inspect(json!({"action":action})),
        move |text| guide_done.set_text(text.trim()),
    );
    let close = gtk::Button::with_label("Close");
    close.set_halign(gtk::Align::End);
    let w = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = w.upgrade() {
            w.close();
        }
    });
    body.append(&close);
    window.set_child(Some(&body));

    // Rebuilds the list; each row acts on its own file.
    type Refresh = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let refresh: Refresh = Rc::default();
    let act: Rc<dyn Fn(PathBuf)> = {
        let (window, status, bar, refresh) = (
            window.downgrade(),
            status.clone(),
            bar.clone(),
            refresh.clone(),
        );
        Rc::new(move |path: PathBuf| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if mode == Manage::Delete {
                let (status, refresh, w) = (status.clone(), refresh.clone(), window.downgrade());
                gtk::AlertDialog::builder()
                    .message(format!("Delete {name}?"))
                    .detail(format!(
                        "{}\n\nIt will be moved to the Trash.",
                        path.display()
                    ))
                    .buttons(["Cancel", "Move to Trash"])
                    .cancel_button(0)
                    .default_button(0)
                    .build()
                    .choose(Some(&window), gtk::gio::Cancellable::NONE, move |choice| {
                        if choice != Ok(1) {
                            return;
                        }
                        match gtk::gio::File::for_path(&path).trash(gtk::gio::Cancellable::NONE) {
                            Ok(()) => status.set_text(&format!("Moved {name} to the Trash.")),
                            Err(e) => {
                                status.set_text(&format!("Could not delete {name}: {e}"));
                                if let Some(w) = w.upgrade() {
                                    alert(&w, "Could not delete the backup", &e.to_string());
                                }
                            }
                        }
                        if let Some(r) = refresh.borrow().clone() {
                            r();
                        }
                    });
            } else {
                let (status, bar, w) = (status.clone(), bar.clone(), window.downgrade());
                let mut chooser =
                    gtk::FileDialog::builder().title("Choose where to unpack the backup");
                if let Some(parent) = path.parent() {
                    chooser = chooser.initial_folder(&gtk::gio::File::for_path(parent));
                }
                chooser.build().select_folder(Some(&window), gtk::gio::Cancellable::NONE, move |result| {
                    let folder = match chosen(result) { Ok(p) => p, Err(m) => { status.set_text(&m); return; } };
                    let stem = name.trim_end_matches(".zip").to_owned();
                    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
                    let destination = folder.join(format!("{stem}-restored-{nanos}"));
                    status.set_text(&format!("Verifying and unpacking {name}…"));
                    let watch = pulse(&bar, "Verifying and unpacking…");
                    let (done, failed) = (status.clone(), status.clone());
                    let (ok_w, err_w) = (w.clone(), w.clone());
                    let opened = destination.clone();
                    system_tools::task_with_finish(&status, move || run(json!({"action":"restore", "source":path, "destination":destination})), move |message| {
                        done.set_text(&message);
                        if let Some(w) = ok_w.upgrade() {
                            let folder = opened.clone();
                            gtk::AlertDialog::builder().message("Backup restored").detail(&message).buttons(["OK", "Open folder"]).build().choose(Some(&w), gtk::gio::Cancellable::NONE, move |choice| {
                                if choice == Ok(1) {
                                    gtk::FileLauncher::new(Some(&gtk::gio::File::for_path(&folder))).launch(gtk::Window::NONE, gtk::gio::Cancellable::NONE, |_| {});
                                }
                            });
                        }
                    }, move || {
                        watch.stop();
                        let text = failed.text();
                        if !text.starts_with("Verified") && !text.starts_with("Unpacked") && !text.starts_with("Verifying") && let Some(w) = err_w.upgrade() { alert(&w, "Restore failed", &text); }
                    });
                });
            }
        })
    };
    let fill: Rc<dyn Fn()> = {
        let (list, act) = (list.clone(), act.clone());
        Rc::new(move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let found = find_backups(&glib::home_dir(), &backup_index());
            if found.is_empty() {
                let empty = label(
                    "No ArchEasy backup ZIPs found in Documents, Downloads, Desktop or your home folder. Use “Choose another ZIP…” if yours is elsewhere.",
                    "subtitle",
                );
                empty.set_wrap(true);
                list.append(&empty);
            }
            for (path, size, modified) in found {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
                text.set_hexpand(true);
                let name = label(
                    &path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    "name",
                );
                name.set_wrap(true);
                name.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                text.append(&name);
                let detail = label(
                    &format!(
                        "{} · {}",
                        describe(size, modified),
                        path.parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ),
                    "subtitle",
                );
                detail.set_wrap(true);
                detail.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                text.append(&detail);
                row.append(&text);
                let button = gtk::Button::with_label(if mode == Manage::Delete {
                    "Delete…"
                } else {
                    "Restore…"
                });
                if mode == Manage::Delete {
                    button.add_css_class("destructive-action");
                } else {
                    button.add_css_class("suggested-action");
                }
                button.set_valign(gtk::Align::Center);
                let act = act.clone();
                button.connect_clicked(move |_| act(path.clone()));
                row.append(&button);
                list.append(&row);
            }
        })
    };
    *refresh.borrow_mut() = Some(fill.clone());
    fill();
    let (w, act_other) = (window.downgrade(), act.clone());
    let status_other = status.clone();
    other.connect_clicked(move |_| {
        let Some(window) = w.upgrade() else {
            return;
        };
        let act = act_other.clone();
        let status = status_other.clone();
        let filter = gtk::FileFilter::new();
        filter.add_pattern("*.zip");
        filter.set_name(Some("ZIP backups"));
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        gtk::FileDialog::builder()
            .title("Choose an ArchEasy backup ZIP")
            .filters(&filters)
            .build()
            .open(
                Some(&window),
                gtk::gio::Cancellable::NONE,
                move |result| match chosen(result) {
                    Ok(path) => act(path),
                    Err(m) => status.set_text(&m),
                },
            );
    });
    window.present();
}

pub fn button(page: &gtk::Box, parent: &gtk::ApplicationWindow) {
    let button = gtk::Button::with_label("Snapshots & backups…");
    button.set_widget_name("portable-snapshots");
    button.set_halign(gtk::Align::Start);
    let weak = parent.downgrade();
    button.connect_clicked(move |_| {
        if let Some(parent) = weak.upgrade() {
            dialog(&parent);
        }
    });
    page.append(&button);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_remembered_and_common_folder_backups_newest_first() {
        let root = std::env::temp_dir().join(format!(
            "archeasy-find-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let home = root.join("home");
        for dir in ["Documents", "Downloads", "elsewhere"] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        let old = home.join("Documents/archeasy-snapshot-1.zip");
        std::fs::write(&old, b"a").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let new = home.join("Downloads/archeasy-config-2.zip");
        std::fs::write(&new, b"bb").unwrap();
        let remembered = home.join("elsewhere/my-backup.zip");
        std::fs::write(&remembered, b"c").unwrap();
        std::fs::write(home.join("Documents/holiday.zip"), b"x").unwrap();
        std::fs::write(home.join("Documents/archeasy-notes.txt"), b"x").unwrap();
        let index = root.join("index.txt");
        std::fs::write(
            &index,
            format!(
                "{}\n{}\n{}\n",
                remembered.display(),
                old.display(),
                root.join("gone.zip").display()
            ),
        )
        .unwrap();
        let found: Vec<_> = find_backups(&home, &index)
            .into_iter()
            .map(|(p, _, _)| p)
            .collect();
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found.contains(&remembered) && found.contains(&old) && found.contains(&new));
        assert!(found.iter().position(|p| p == &new) < found.iter().position(|p| p == &old));
        let _ = std::fs::remove_dir_all(root);
    }
    #[test]
    fn progress_text_covers_each_phase() {
        assert_eq!(
            progress_text(&json!({"phase":"apps"})),
            (None, "Listing installed apps…".into())
        );
        assert_eq!(
            progress_text(&json!({"phase":"scan","files_total":12})).1,
            "Scanning… 12 files found"
        );
        assert_eq!(
            progress_text(
                &json!({"phase":"copy","done":50,"total":200,"files":3,"files_total":10})
            ),
            (Some(0.25), "Copying 3 / 10 files — 25%".into())
        );
        // Bytes of a file skipped mid-copy can overshoot; never past 100%.
        assert_eq!(
            progress_text(
                &json!({"phase":"copy","done":300,"total":200,"files":10,"files_total":10})
            )
            .0,
            Some(1.0)
        );
        assert_eq!(
            progress_text(&json!({"phase":"finish"})).1,
            "Finishing ZIP…"
        );
    }
    #[test]
    #[ignore = "requires a graphical session"]
    fn snapshot_dialog_selection_and_empty_backup_guard() {
        fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
            if root.widget_name() == name {
                return Some(root.clone());
            }
            let mut child = root.first_child();
            while let Some(widget) = child {
                if let Some(found) = find(&widget, name) {
                    return Some(found);
                }
                child = widget.next_sibling();
            }
            None
        }
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.github.archeasy.SnapshotTest")
            .build();
        app.register(gtk::gio::Cancellable::NONE).unwrap();
        let parent = gtk::ApplicationWindow::builder().application(&app).build();
        let page = system_tools::page(&parent);
        parent.set_child(Some(&page));
        find(page.upcast_ref(), "portable-snapshots")
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        let window = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.widget_name() == "portable-snapshot-dialog")
            .unwrap();
        find(window.upcast_ref(), "snapshot-instructions-button")
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        let guide = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.widget_name() == "snapshot-instructions")
            .unwrap();
        assert!(guide.is_visible());
        guide.close();
        let sources = find(window.upcast_ref(), "snapshot-sources").unwrap();
        let mut child = sources.first_child();
        while let Some(widget) = child {
            assert!(
                !widget
                    .clone()
                    .downcast::<gtk::CheckButton>()
                    .unwrap()
                    .is_active()
            );
            child = widget.next_sibling();
        }
        find(window.upcast_ref(), "snapshot-include-apps")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
            .set_active(false);
        find(window.upcast_ref(), "snapshot-create")
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert!(
            find(window.upcast_ref(), "snapshot-status")
                .unwrap()
                .downcast::<gtk::Label>()
                .unwrap()
                .text()
                .contains("Select files/folders")
        );
        window.close();
        parent.close();
    }
    #[test]
    #[ignore = "requires a graphical session and an isolated HOME"]
    fn delete_and_restore_windows_list_backups() {
        let home = glib::home_dir();
        assert!(
            home.starts_with(std::env::temp_dir()),
            "run with an isolated HOME"
        );
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::write(home.join("Documents/archeasy-snapshot-1.zip"), b"zip").unwrap();
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.github.archeasy.ManageTest")
            .build();
        app.register(gtk::gio::Cancellable::NONE).unwrap();
        let parent = gtk::ApplicationWindow::builder().application(&app).build();
        fn all(root: &gtk::Widget) -> Vec<gtk::Widget> {
            let mut out = vec![root.clone()];
            let mut child = root.first_child();
            while let Some(w) = child {
                out.extend(all(&w));
                child = w.next_sibling();
            }
            out
        }
        for (mode, name, action) in [
            (Manage::Delete, "backup-delete-window", "Delete…"),
            (Manage::Restore, "backup-restore-window", "Restore…"),
        ] {
            manage(&parent, mode);
            let window = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Window>().ok())
                .find(|w| w.widget_name() == name)
                .unwrap();
            let widgets = all(window.upcast_ref());
            assert!(
                widgets
                    .iter()
                    .filter_map(|w| w.clone().downcast::<gtk::Label>().ok())
                    .any(|l| l.text() == "archeasy-snapshot-1.zip")
            );
            assert!(
                widgets
                    .iter()
                    .filter_map(|w| w.clone().downcast::<gtk::Button>().ok())
                    .any(|b| b.label().as_deref() == Some(action))
            );
            window.close();
        }
    }
}
