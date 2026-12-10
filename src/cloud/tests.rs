use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "archeasy-cloud-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn client(&self) -> Client {
        fs::create_dir_all(self.0.join("remote")).unwrap();
        let config = self.0.join("rclone.conf");
        fs::write(
            &config,
            format!(
                "[fixture]\ntype = alias\nremote = {}\n",
                self.0.join("remote").display()
            ),
        )
        .unwrap();
        Client {
            config: Some(config),
        }
    }
    fn home(&self) -> PathBuf {
        let home = self.0.join("home");
        fs::create_dir_all(home.join(".config/example")).unwrap();
        fs::write(
            home.join(".config/example/settings.conf"),
            b"original config\n",
        )
        .unwrap();
        home
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn snapshot_rejects_external_paths_skips_links_and_preserves_originals() {
    let fixture = Fixture::new();
    let home = fixture.home();
    symlink("/etc/passwd", home.join(".config/example/external-link")).unwrap();
    let snapshot = core::snapshot(
        &home,
        &[
            home.join(".config/example"),
            home.join(".config/example/settings.conf"),
        ],
        &fixture.0.join("stage"),
    )
    .unwrap();
    assert_eq!(snapshot.files, 1);
    assert_eq!(snapshot.skipped, 1);
    assert_eq!(
        fs::read(snapshot.path.join("files/.config/example/settings.conf")).unwrap(),
        b"original config\n"
    );
    assert!(
        !snapshot
            .path
            .join("files/.config/example/external-link")
            .exists()
    );
    assert_eq!(
        fs::metadata(&snapshot.path).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(core::validate_source(&home, &home).is_err());
    assert!(core::validate_source(&home, &home.join("../outside")).is_err());
    assert!(core::validate_source(&home, &PathBuf::from("/etc/passwd")).is_err());
    assert!(core::snapshot(&home, &[], &fixture.0.join("stage")).is_err());
    let path = snapshot.path.clone();
    drop(snapshot);
    assert!(!path.exists());
    assert_eq!(
        fs::read(home.join(".config/example/settings.conf")).unwrap(),
        b"original config\n"
    );
}
#[test]
fn snapshot_rejects_staging_overlap_before_creating_or_changing_directories() {
    let fixture = Fixture::new();
    let home = fixture.home();
    let selected = home.join(".config/example");
    let staging = selected.join("cache/cloud-staging");
    let error = core::snapshot(&home, std::slice::from_ref(&selected), &staging).unwrap_err();
    assert!(error.contains("overlap"), "{error}");
    assert!(!selected.join("cache").exists());

    fs::create_dir_all(&staging).unwrap();
    fs::set_permissions(&staging, fs::Permissions::from_mode(0o750)).unwrap();
    fs::write(staging.join("old-backup"), b"keep me").unwrap();
    for source in [&selected, &staging, &staging.join("old-backup")] {
        let error = core::snapshot(&home, std::slice::from_ref(source), &staging).unwrap_err();
        assert!(error.contains("overlap"), "{error}");
    }
    assert_eq!(
        fs::metadata(&staging).unwrap().permissions().mode() & 0o777,
        0o750
    );
    assert_eq!(fs::read(staging.join("old-backup")).unwrap(), b"keep me");
    assert_eq!(fs::read_dir(&staging).unwrap().count(), 1);

    let alias = fixture.0.join("stage-alias");
    symlink(&selected, &alias).unwrap();
    let error = core::snapshot(
        &home,
        std::slice::from_ref(&selected),
        &alias.join("new/stage"),
    )
    .unwrap_err();
    assert!(error.contains("overlap"), "{error}");
    assert!(!selected.join("new").exists());

    // A similarly named sibling is safe and must not be rejected as a prefix.
    let sibling = selected.with_file_name("example-stage");
    let snapshot = core::snapshot(&home, &[selected], &sibling).unwrap();
    assert!(snapshot.files > 0);
}
#[test]
fn cloud_backup_excludes_credentials_and_browser_profiles_from_parent_selections() {
    let fixture = Fixture::new();
    let home = fixture.home();
    for name in [
        ".config/google-chrome/Default/Cookies",
        ".config/rclone/rclone.conf",
        ".ssh/id_rsa",
    ] {
        let path = home.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"private").unwrap();
    }
    let stage = fixture.0.join("stage");
    let snapshot = core::snapshot(&home, &[home.join(".config")], &stage).unwrap();
    assert_eq!(snapshot.files, 1);
    assert_eq!(snapshot.skipped, 2);
    assert!(!snapshot.path.join("files/.config/google-chrome").exists());
    assert!(
        core::snapshot(&home, &[home.join(".ssh")], &stage)
            .unwrap_err()
            .contains("excluded")
    );
    assert!(
        core::suggestions(&home, &home.join(".config"))
            .iter()
            .all(|p| p.ends_with("example"))
    );
}
#[test]
fn local_cloud_roundtrip_preserves_backups_and_refuses_overwrites() {
    let fixture = Fixture::new();
    let client = fixture.client();
    let home = fixture.home();
    assert_eq!(client.remotes().unwrap()[0].name, "fixture");
    let first = core::snapshot(
        &home,
        &[home.join(".config/example")],
        &fixture.0.join("stage"),
    )
    .unwrap();
    let target = client
        .upload(&first, "fixture", "ArchEasy/ConfigBackups")
        .unwrap();
    assert!(target.contains(&first.name));
    fs::write(
        home.join(".config/example/settings.conf"),
        b"changed config",
    )
    .unwrap();
    let second = core::snapshot(
        &home,
        &[home.join(".config/example")],
        &fixture.0.join("stage"),
    )
    .unwrap();
    client
        .upload(&second, "fixture", "ArchEasy/ConfigBackups")
        .unwrap();
    let names = client.list("fixture", "ArchEasy/ConfigBackups").unwrap();
    assert_eq!(names.len(), 2);
    fs::create_dir(fixture.0.join("downloads")).unwrap();
    let downloaded = client
        .download(
            "fixture",
            "ArchEasy/ConfigBackups",
            &first.name,
            &fixture.0.join("downloads"),
        )
        .unwrap();
    assert_eq!(
        fs::read(downloaded.join("files/.config/example/settings.conf")).unwrap(),
        b"original config\n"
    );
    assert!(downloaded.join("manifest.json").is_file());
    assert!(
        client
            .download(
                "fixture",
                "ArchEasy/ConfigBackups",
                &first.name,
                &fixture.0.join("downloads")
            )
            .is_err()
    );
    assert!(client.list("fixture", "../bad").is_err());
    assert!(client.list("--help", "safe").is_err());
    assert!(
        client
            .download("fixture", "safe", "../bad", &fixture.0)
            .is_err()
    );
    assert_eq!(
        fs::read(home.join(".config/example/settings.conf")).unwrap(),
        b"changed config"
    );
}
fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut out = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(w) = child {
        out.extend(descendants(&w));
        child = w.next_sibling();
    }
    out
}
fn named(root: &gtk::Widget, name: &str) -> gtk::Widget {
    descendants(root)
        .into_iter()
        .find(|w| w.widget_name() == name)
        .unwrap()
}
fn wait_until(condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        while glib::MainContext::default().pending() {
            glib::MainContext::default().iteration(false);
        }
        if condition() {
            return;
        }
        assert!(Instant::now() < deadline, "cloud UI timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
#[ignore = "requires a graphical session; uses only a local fixture cloud"]
fn cloud_tab_workflow() {
    gtk::init().unwrap();
    let fixture = Fixture::new();
    let client = fixture.client();
    let home = fixture.home();
    let app = gtk::Application::builder()
        .application_id("io.github.archeasy.CloudTest")
        .build();
    app.register(gtk::gio::Cancellable::NONE).unwrap();
    let window = gtk::ApplicationWindow::new(&app);
    fs::create_dir_all(home.join(".config/kitty")).unwrap();
    fs::write(home.join(".config/kitty/kitty.conf"), b"font_size 12\n").unwrap();
    let page = page_with_client(&window, client.clone(), home.clone(), home.join(".config"));
    window.set_child(Some(&page));
    window.present();
    let start = Instant::now();
    wait_until(|| start.elapsed() > Duration::from_secs(2));
    let status = named(page.upcast_ref(), "cloud-status")
        .downcast::<gtk::Label>()
        .unwrap();
    wait_until(|| status.text().contains("1 cloud connections"));
    let picker = named(page.upcast_ref(), "cloud-account")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(picker.active_id().as_deref(), Some("fixture"));
    let save = named(page.upcast_ref(), "cloud-save")
        .downcast::<gtk::Button>()
        .unwrap();
    // Important configs sit on top, ticked; other app folders start unticked.
    let checks = |name: &str| -> Vec<gtk::CheckButton> {
        descendants(&named(page.upcast_ref(), name))
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
            .collect()
    };
    let important = checks("cloud-important");
    assert_eq!(important.len(), 1);
    assert_eq!(important[0].label().as_deref(), Some("~/.config/kitty"));
    assert!(important[0].is_active());
    assert!(save.is_sensitive());
    let expander = named(page.upcast_ref(), "cloud-others-expander")
        .downcast::<gtk::Expander>()
        .unwrap();
    assert!(!expander.is_expanded());
    assert_eq!(expander.label().as_deref(), Some("Other app configs (1)"));
    expander.set_expanded(true);
    let others = checks("cloud-others");
    assert!(others.iter().all(|c| !c.is_active()));
    let clear = descendants(page.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("Clear all"))
        .unwrap();
    clear.emit_clicked();
    assert!(!important[0].is_active());
    assert!(!save.is_sensitive());
    let check = others
        .into_iter()
        .find(|c| c.label().as_deref() == Some("~/.config/example"))
        .unwrap();
    check.set_active(true);
    assert!(save.is_sensitive());
    save.emit_clicked();
    let button = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .flat_map(|w| descendants(&w))
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some("Save backup"))
    };
    wait_until(|| button().is_some());
    let cancel = gtk::Window::list_toplevels()
        .into_iter()
        .flat_map(|w| descendants(&w))
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("Cancel"))
        .unwrap();
    cancel.emit_clicked();
    assert!(!fixture.0.join("remote/ArchEasy").exists());
    save.emit_clicked();
    wait_until(|| button().is_some());
    button().unwrap().emit_clicked();
    wait_until(|| status.text().starts_with("Saved 1 files"));
    assert_eq!(
        client
            .list("fixture", "ArchEasy/ConfigBackups")
            .unwrap()
            .len(),
        1
    );
    let browse = descendants(page.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("List backups"))
        .unwrap();
    browse.emit_clicked();
    wait_until(|| status.text().contains("1 backups found"));
    let backups = named(page.upcast_ref(), "cloud-backups")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert!(backups.active_id().unwrap().starts_with("config-"));
    let rendered = Instant::now();
    wait_until(|| rendered.elapsed() > Duration::from_millis(300));
    let paintable = gtk::WidgetPaintable::new(Some(&window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(
        &snapshot,
        f64::from(window.width()),
        f64::from(window.height()),
    );
    let node = snapshot.to_node().unwrap();
    window
        .renderer()
        .unwrap()
        .render_texture(&node, None)
        .save_to_png("/tmp/archeasy-cloud-tab.png")
        .unwrap();
    assert_eq!(
        fs::read(home.join(".config/example/settings.conf")).unwrap(),
        b"original config\n"
    );
    window.close();
}
#[test]
fn cloud_backup_of_a_whole_app_folder_skips_caches_sessions_and_huge_files() {
    let fixture = Fixture::new();
    let home = fixture.home();
    let app = home.join(".config/Code");
    for name in [
        "User/settings.json",
        "Cache/data_1",
        "Code Cache/js/index",
        "Local Storage/leveldb/000003.log",
        "Network/Cookies",
        "logs/main.log",
    ] {
        let path = app.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"{}").unwrap();
    }
    let big = fs::File::create(app.join("bundle.vhdx")).unwrap();
    big.set_len(16 * 1024 * 1024).unwrap();
    fs::write(app.join("agent"), b"\x7fELF\x02\x01").unwrap();
    // Unreadable app state must not abort the whole backup.
    let locked = app.join("Crash Reports");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let snapshot = core::snapshot(&home, std::slice::from_ref(&app), &fixture.0.join("stage"));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    let snapshot = snapshot.unwrap();
    assert_eq!(snapshot.files, 1);
    assert!(
        snapshot
            .path
            .join("files/.config/Code/User/settings.json")
            .is_file()
    );
    for gone in [
        "Cache",
        "Code Cache",
        "Local Storage",
        "Network/Cookies",
        "logs",
        "bundle.vhdx",
    ] {
        assert!(
            !snapshot.path.join("files/.config/Code").join(gone).exists(),
            "{gone}"
        );
    }
}
#[test]
fn cloud_backup_excludes_xdg_firefox_and_thunderbird_profiles() {
    let fixture = Fixture::new();
    let home = fixture.home();
    for name in [
        ".config/mozilla/firefox/abc.default/logins.json",
        ".config/thunderbird/abc.default/key4.db",
        ".config/gh/hosts.yml",
        ".config/gh/config.yml",
    ] {
        let path = home.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"private").unwrap();
    }
    let snapshot =
        core::snapshot(&home, &[home.join(".config")], &fixture.0.join("stage")).unwrap();
    assert!(!snapshot.path.join("files/.config/mozilla").exists());
    assert!(!snapshot.path.join("files/.config/thunderbird").exists());
    assert!(!snapshot.path.join("files/.config/gh/hosts.yml").exists());
    assert!(snapshot.path.join("files/.config/gh/config.yml").is_file());
}
#[test]
fn local_zip_backup_contains_selected_configs_and_manifest() {
    let fixture = Fixture::new();
    let home = fixture.home();
    let snapshot = core::snapshot(
        &home,
        &[home.join(".config/example")],
        &fixture.0.join("stage"),
    )
    .unwrap();
    let zip = core::save_zip(&snapshot, &fixture.0.join("my-backup")).unwrap();
    assert_eq!(zip, fixture.0.join("my-backup.zip"));
    assert_eq!(
        fs::metadata(&zip).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let listing = std::process::Command::new("python3")
        .args([
            "-c",
            "import sys,zipfile;print('\\n'.join(zipfile.ZipFile(sys.argv[1]).namelist()))",
        ])
        .arg(&zip)
        .output()
        .unwrap();
    let names = String::from_utf8(listing.stdout).unwrap();
    assert!(names.contains("manifest.json"), "{names}");
    assert!(
        names.contains("files/.config/example/settings.conf"),
        "{names}"
    );
    assert!(!fixture.0.join("my-backup.zip.part").exists());
}
