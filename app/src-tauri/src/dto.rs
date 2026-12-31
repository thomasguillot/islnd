use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    /// Made by the page once for each sheet, so that pressing Make twice makes one app.
    pub token: String,
    pub name: String,
    pub url: String,
    pub icon: DraftIcon,
    pub toolbar: bool,
    pub tabs: bool,
    pub notifications: bool,
    pub unread_count: bool,
    /// None leaves it as it is, as the app itself can turn it off.
    pub blocking: Option<bool>,
    pub reject_cookies: bool,
    #[serde(default)]
    pub icon_design: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum DraftIcon {
    Keep(Keep),
    Preset {
        preset: String,
    },
    /// PNGs in base64, one for each size of the set.
    Images {
        set: Set,
        png: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keep {
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Set {
    Default,
    Classic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Missing,
    /// Ours, but with a part missing or unreadable. It can be repaired.
    Broken,
    /// The record can't be read. It can only be deleted.
    Damaged,
    /// Installed, but without a record. It can only be deleted.
    Unknown,
    /// Its record is from a newer islnd. It can be opened, and only that.
    Newer,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub notifications: bool,
    pub unread_count: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: Option<String>,
    pub url: Option<String>,
    pub status: Status,
    pub open: bool,
    /// Seconds since 1970.
    pub last_opened: Option<u64>,
    pub toolbar: bool,
    pub tabs: bool,
    pub notifications: bool,
    pub unread_count: bool,
    /// Off when turned off from the app itself.
    pub blocking: bool,
    pub reject_cookies: bool,
    /// What the app's site was seen or is known to do.
    pub detected: Detected,
    /// macOS blocks this app's notifications.
    pub notifications_refused: bool,
    pub icon: Option<String>,
    pub waiting_for_update: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub icon_set: Set,
    pub apps: Vec<App>,
    pub block_lists: BlockLists,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct BlockLists {
    /// Seconds since 1970. None until the lists have arrived.
    pub updated: Option<u64>,
    /// They are old, and trying since hasn't helped.
    pub failing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub app: App,
    pub data_size: u64,
    pub preset: Option<String>,
    pub icon_design: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct Site {
    pub url: String,
    pub name: Option<String>,
    pub icon: Option<SiteImage>,
    /// False when the site couldn't be reached.
    pub answered: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteImage {
    pub data_url: String,
    pub kind: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Deleted {
    pub leftovers: Vec<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Refreshed {
    pub updated: u32,
    pub waiting: u32,
    pub failed: u32,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::error::{ErrorCode, Failure};

    // What the page takes these to look like. tsc holds the same file against its types.
    fn shapes() -> Value {
        let file = include_str!("../../src/shapes.ts");
        let (_, rest) = file.split_once("export const shapes = ").unwrap();
        let (json, _) = rest.split_once(" satisfies Shapes;").unwrap();
        serde_json::from_str(json).unwrap()
    }

    fn app() -> App {
        App {
            id: "aaaaaaaa".into(),
            name: Some("Mail".into()),
            url: Some("https://example.com/".into()),
            status: Status::Ok,
            open: true,
            last_opened: Some(1),
            toolbar: true,
            tabs: true,
            notifications: true,
            unread_count: true,
            blocking: true,
            reject_cookies: true,
            detected: Detected {
                notifications: true,
                unread_count: true,
            },
            notifications_refused: true,
            icon: Some("data:image/png;base64,AA==".into()),
            waiting_for_update: true,
        }
    }

    fn same(name: &str, value: impl Serialize) {
        assert_eq!(
            serde_json::to_value(value).unwrap(),
            shapes()[name],
            "{name}"
        );
    }

    fn names<T: Serialize>(values: &[T]) -> Value {
        values
            .iter()
            .map(|value| {
                let name = serde_json::to_value(value).unwrap();
                (name.as_str().unwrap().to_owned(), json!(true))
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    #[test]
    fn what_rust_sends_has_the_shapes_the_page_expects() {
        same("app", app());
        let damaged = App {
            name: None,
            url: None,
            status: Status::Damaged,
            last_opened: None,
            icon: None,
            ..app()
        };
        same("damagedApp", damaged);
        same(
            "library",
            Library {
                icon_set: Set::Default,
                apps: vec![app()],
                block_lists: BlockLists {
                    updated: Some(1),
                    failing: true,
                },
            },
        );
        same(
            "details",
            Details {
                app: app(),
                data_size: 1,
                preset: Some("gmail".into()),
                icon_design: Some(json!({ "kind": "letter" })),
            },
        );
        let icon = SiteImage {
            data_url: "data:image/png;base64,AA==".into(),
            kind: "png",
        };
        same(
            "site",
            Site {
                url: "https://example.com/".into(),
                name: Some("Example".into()),
                icon: Some(icon),
                answered: true,
            },
        );
        same(
            "deleted",
            Deleted {
                leftovers: vec!["old.app".into()],
            },
        );
        same(
            "refreshed",
            Refreshed {
                updated: 1,
                waiting: 2,
                failed: 3,
            },
        );
        same("failure", Failure::new(ErrorCode::Busy, "why"));
        assert_eq!(
            shapes()["statuses"],
            names(&[
                Status::Ok,
                Status::Missing,
                Status::Broken,
                Status::Damaged,
                Status::Unknown,
                Status::Newer,
            ])
        );
        assert_eq!(shapes()["iconSets"], names(&[Set::Default, Set::Classic]));
    }

    #[test]
    fn the_drafts_the_page_can_write_are_understood() {
        let drafts: Vec<Draft> = serde_json::from_value(shapes()["drafts"].clone()).unwrap();
        assert!(matches!(
            &drafts[..],
            [
                Draft {
                    icon: DraftIcon::Keep(_),
                    ..
                },
                Draft {
                    icon: DraftIcon::Preset { .. },
                    ..
                },
                Draft {
                    icon: DraftIcon::Images { .. },
                    icon_design: Some(_),
                    ..
                },
            ]
        ));
    }
}
