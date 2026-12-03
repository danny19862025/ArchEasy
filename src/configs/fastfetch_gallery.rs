//! "Fastfetch configs" section at the top of the Configs page: curated
//! third-party fastfetch configs, each pinned to an exact commit. Files are
//! downloaded on demand (not bundled) and go through the normal review,
//! backup and restore flow before replacing ~/.config/fastfetch/config.jsonc.
use super::*;
use serde_json::{Value, json};

const TARGET: &str = "fastfetch/config.jsonc";

fn catalog() -> Vec<Value> {
    serde_json::from_str(include_str!("../../presets/fastfetch-gallery.json")).unwrap_or_default()
}

/// Turn a gallery entry into a community-style pinned GitHub file entry.
fn community_entry(entry: &Value) -> Value {
    let commit = entry["url"]
        .as_str()
        .and_then(|u| u.split('/').nth(6))
        .unwrap_or_default();
    json!({
        "id": entry["id"],
        "name": entry["name"],
        "url": entry["url"],
        "commit": commit,
        "target": TARGET,
        "dependencies": ["fastfetch"],
    })
}

pub(super) fn section(
    parent: &gtk::ApplicationWindow,
    status: &gtk::Label,
    refresh: &gtk::Button,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("card");
    card.set_widget_name("fastfetch-gallery");
    card.append(&super::super::label("Fastfetch configs", "name"));
    let note = super::super::label(
        "Community fastfetch layouts, pinned to an exact commit. Download & review shows the diff and backs up your current fastfetch/config.jsonc before replacing it; undo from the toast after applying or from Config history. Most look best with a Nerd Font.",
        "subtitle",
    );
    note.set_wrap(true);
    card.append(&note);
    let message = super::super::label("", "subtitle");
    message.set_wrap(true);
    card.append(&message);
    let group = adw::PreferencesGroup::new();
    for source in catalog() {
        let entries = source["entries"].as_array().cloned().unwrap_or_default();
        let expander = adw::ExpanderRow::builder()
            .title(source["group"].as_str().unwrap_or("Fastfetch"))
            .subtitle(format!("{} configs", entries.len()))
            .use_markup(false)
            .build();
        if let Some(repo) = source["repo"].as_str() {
            let link = gtk::LinkButton::with_label(repo, "Repo ↗");
            link.set_valign(gtk::Align::Center);
            expander.add_action(&link);
        }
        for entry in entries {
            let row = adw::ActionRow::builder()
                .title(entry["name"].as_str().unwrap_or("Fastfetch config"))
                .subtitle(entry["description"].as_str().unwrap_or_default())
                .use_markup(false)
                .build();
            row.set_subtitle_lines(2);
            if let Some(url) = entry["url"].as_str() {
                let view = gtk::LinkButton::with_label(url, "Source ↗");
                view.set_valign(gtk::Align::Center);
                row.add_suffix(&view);
            }
            let download = community::download_button(
                parent,
                community_entry(&entry),
                &message,
                status,
                refresh,
            );
            download.set_valign(gtk::Align::Center);
            row.add_suffix(&download);
            expander.add_row(&row);
        }
        group.add(&expander);
    }
    card.append(&group);
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_entries_are_pinned_github_files() {
        let groups = catalog();
        assert!(groups.len() >= 4);
        let mut ids = std::collections::HashSet::new();
        for group in &groups {
            let entries = group["entries"].as_array().unwrap();
            assert!(!entries.is_empty());
            for entry in entries {
                assert!(ids.insert(entry["id"].as_str().unwrap().to_owned()));
                assert!(entry["name"].is_string() && entry["description"].is_string());
                let entry = community_entry(entry);
                assert_eq!(entry["target"], TARGET);
                assert!(community::pinned_raw_url(&entry).is_ok(), "{entry}");
            }
        }
    }
}
