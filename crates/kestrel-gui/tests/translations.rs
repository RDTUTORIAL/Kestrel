// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

// The GUI uses context-free, singular @tr("…", args) calls (see build.rs).
fn collect_messages(dir: &Path, messages: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_messages(&path, messages);
        } else if path.extension().is_some_and(|ext| ext == "slint") {
            let source = fs::read_to_string(&path).unwrap();
            let code = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for call in code.split("@tr").skip(1) {
                let argument = call.trim_start().strip_prefix('(').unwrap().trim_start();
                let (id, rest) = argument.strip_prefix('"').unwrap().split_once('"').unwrap();
                assert!(rest.trim_start().starts_with([',', ')']), "unsupported @tr in {path:?}: {id}");
                messages.insert(id.to_owned());
            }
        }
    }
}

#[test]
fn indonesian_translates_every_slint_message_and_preserves_placeholders() {
    let mut missing = BTreeSet::new();
    collect_messages(Path::new("ui"), &mut missing);
    assert!(!missing.is_empty());

    // Keep each singular msgid/msgstr on one line. Slint falls back to English
    // for missing translations, so a successful build alone cannot prove coverage.
    let catalog = include_str!("../lang/id/LC_MESSAGES/kestrel-gui.po");
    for entry in catalog.split("\n\n").skip(1) {
        let mut fields = entry.lines().filter(|line| !line.starts_with('#'));
        let Some(id) = fields.next() else { continue };
        let id = id.strip_prefix("msgid \"").unwrap().strip_suffix('"').unwrap();
        let text = fields.next().unwrap().strip_prefix("msgstr \"").unwrap().strip_suffix('"').unwrap();
        assert!(fields.next().is_none(), "unexpected PO fields for {id}");
        assert!(
            !entry.lines().any(|line| line.starts_with("#,") && line.contains("fuzzy")),
            "fuzzy translation for {id}"
        );
        assert!(!text.trim().is_empty(), "empty translation for {id}");
        assert_eq!(id.matches("{}").count(), text.matches("{}").count(), "placeholders for {id}");
        assert!(!text.replace("{}", "").contains(['{', '}']), "invalid placeholder for {id}");
        missing.remove(id);
    }
    assert!(missing.is_empty(), "missing Indonesian translations: {missing:?}");
}
