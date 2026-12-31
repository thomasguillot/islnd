//! Settings… in the app menu, which leaves a note and opens islnd.

use std::{env, fs, path::PathBuf};

use islnd_core::take_wanted_settings;
use objc2_app_kit::NSEventModifierFlags as Keys;
use objc2_foundation::ns_string;

use super::{blocking::calls, driver::Driver, expect, restart::stored, shortcuts::main_menu};

impl Driver {
    pub fn settings_item(&self) {
        let (_, record) = stored();
        let item = self.main(|_| {
            let menu = main_menu().itemAtIndex(0)?.submenu()?;
            let item = menu.itemWithTitle(ns_string!("Settings\u{2026}"))?;
            let with_command = item.keyEquivalentModifierMask() == Keys::Command;
            Some(format!(
                "{} {} {with_command}",
                menu.title(),
                item.keyEquivalent()
            ))
        });
        expect(
            "the app's own menu has Settings, with Command-comma",
            item.unwrap_or_default(),
            &format!("{} , true", record.name),
        );
        expect("islnd isn't open yet", calls(), "");
        self.key(",", 43, true);
        self.wait("Command-comma opens islnd", || !calls().is_empty());
        expect("once, and to do nothing else", calls(), "\n");
        expect(
            "macOS started it, with the note already there",
            opened(),
            "parent 1, a note\n",
        );
        expect(
            "islnd finds a note about this app",
            format!("{:?}", take_wanted_settings(&crate::paths())),
            &format!("{:?}", Some(&record.id)),
        );
        expect("no message is in the way", self.app_question(), "");
        self.open("/two");
        expect("and the app goes on", self.title(), "Second page");
    }
}

fn opened() -> String {
    let program = PathBuf::from(env::var_os("ISLND_PROGRAM").unwrap());
    fs::read_to_string(program.with_extension("opened")).unwrap_or_default()
}
