// Held against the types here by tsc, and against what Rust sends and reads by a Rust test.
// Everything between "shapes =" and "satisfies" has to stay plain JSON.
import type {
  App,
  Deleted,
  Details,
  Draft,
  Failure,
  IconSet,
  Library,
  Refreshed,
  Site,
  Status,
} from "./bindings";

interface Shapes {
  app: App;
  damagedApp: App;
  library: Library;
  details: Details;
  site: Site;
  deleted: Deleted;
  refreshed: Refreshed;
  failure: Failure;
  statuses: Record<Status, boolean>;
  iconSets: Record<IconSet, boolean>;
  drafts: Draft[];
}

export const shapes = {
  "app": {
    "id": "aaaaaaaa",
    "name": "Mail",
    "url": "https://example.com/",
    "status": "ok",
    "open": true,
    "lastOpened": 1,
    "toolbar": true,
    "tabs": true,
    "notifications": true,
    "unreadCount": true,
    "blocking": true,
    "rejectCookies": true,
    "detected": { "notifications": true, "unreadCount": true },
    "notificationsRefused": true,
    "icon": "data:image/png;base64,AA==",
    "waitingForUpdate": true
  },
  "damagedApp": {
    "id": "aaaaaaaa",
    "name": null,
    "url": null,
    "status": "damaged",
    "open": true,
    "lastOpened": null,
    "toolbar": true,
    "tabs": true,
    "notifications": true,
    "unreadCount": true,
    "blocking": true,
    "rejectCookies": true,
    "detected": { "notifications": true, "unreadCount": true },
    "notificationsRefused": true,
    "icon": null,
    "waitingForUpdate": true
  },
  "library": {
    "iconSet": "default",
    "apps": [
      {
        "id": "aaaaaaaa",
        "name": "Mail",
        "url": "https://example.com/",
        "status": "ok",
        "open": true,
        "lastOpened": 1,
        "toolbar": true,
        "tabs": true,
        "notifications": true,
        "unreadCount": true,
        "blocking": true,
        "rejectCookies": true,
        "detected": { "notifications": true, "unreadCount": true },
        "notificationsRefused": true,
        "icon": "data:image/png;base64,AA==",
        "waitingForUpdate": true
      }
    ],
    "blockLists": { "updated": 1, "failing": true }
  },
  "details": {
    "app": {
      "id": "aaaaaaaa",
      "name": "Mail",
      "url": "https://example.com/",
      "status": "ok",
      "open": true,
      "lastOpened": 1,
      "toolbar": true,
      "tabs": true,
      "notifications": true,
      "unreadCount": true,
      "blocking": true,
      "rejectCookies": true,
      "detected": { "notifications": true, "unreadCount": true },
      "notificationsRefused": true,
      "icon": "data:image/png;base64,AA==",
      "waitingForUpdate": true
    },
    "dataSize": 1,
    "preset": "gmail",
    "iconDesign": { "kind": "letter" }
  },
  "site": {
    "url": "https://example.com/",
    "name": "Example",
    "icon": { "dataUrl": "data:image/png;base64,AA==", "kind": "png" },
    "answered": true
  },
  "deleted": { "leftovers": ["old.app"] },
  "refreshed": { "updated": 1, "waiting": 2, "failed": 3 },
  "failure": { "code": "busy", "detail": "why" },
  "statuses": { "ok": true, "missing": true, "broken": true, "damaged": true, "unknown": true, "newer": true },
  "iconSets": { "default": true, "classic": true },
  "drafts": [
    {
      "token": "t",
      "name": "Mail",
      "url": "example.com",
      "icon": "keep",
      "toolbar": true,
      "tabs": true,
      "notifications": false,
      "unreadCount": false,
      "blocking": null,
      "rejectCookies": true,
      "iconDesign": null
    },
    {
      "token": "t",
      "name": "Mail",
      "url": "example.com",
      "icon": { "preset": "gmail" },
      "toolbar": true,
      "tabs": true,
      "notifications": false,
      "unreadCount": false,
      "blocking": true,
      "rejectCookies": true,
      "iconDesign": null
    },
    {
      "token": "t",
      "name": "Mail",
      "url": "example.com",
      "icon": { "set": "default", "png": ["AA=="] },
      "toolbar": true,
      "tabs": true,
      "notifications": false,
      "unreadCount": false,
      "blocking": true,
      "rejectCookies": true,
      "iconDesign": { "kind": "letter" }
    }
  ]
} satisfies Shapes;
