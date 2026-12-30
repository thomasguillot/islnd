use url::Url;

use crate::SavedTab;

const TITLE_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: u32,
    pub title: String,
    pub url: Url,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Now(u32),
    LastOne,
    NotFound,
}

#[derive(Debug)]
pub struct TabList {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u32,
    opened_in_background: Vec<u32>,
}

impl TabList {
    pub fn new(first: Url) -> Self {
        let mut list = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            opened_in_background: Vec::new(),
        };
        let tab = list.tab(first);
        list.tabs.push(tab);
        list
    }

    pub fn restore(urls: Vec<Url>, active: usize) -> Option<Self> {
        let mut urls = urls.into_iter();
        let mut list = Self::new(urls.next()?);
        for url in urls {
            let tab = list.tab(url);
            list.tabs.push(tab);
        }
        list.active = active.min(list.tabs.len() - 1);
        Some(list)
    }

    /// Puts saved tabs on both sides of those there are. The same one stays in front.
    pub fn surround(&mut self, before: Vec<SavedTab>, after: Vec<SavedTab>) {
        self.active += before.len();
        let before: Vec<_> = before.into_iter().map(|saved| self.saved(saved)).collect();
        self.tabs.splice(0..0, before);
        for saved in after {
            let tab = self.saved(saved);
            self.tabs.push(tab);
        }
    }

    pub fn open(&mut self, url: Url, activate: bool) -> u32 {
        let tab = self.tab(url);
        let id = tab.id;
        let after = if activate {
            self.active
        } else {
            self.opened_in_background
                .iter()
                .filter_map(|&id| self.position(id))
                .fold(self.active, usize::max)
        };
        self.tabs.insert(after + 1, tab);
        if activate {
            self.activate(after + 1);
        } else {
            self.opened_in_background.push(id);
        }
        id
    }

    pub fn close(&mut self, id: u32) -> Closed {
        let Some(index) = self.position(id) else {
            return Closed::NotFound;
        };
        if self.tabs.len() == 1 {
            return Closed::LastOne;
        }
        self.tabs.remove(index);
        if index == self.active {
            self.opened_in_background.clear();
        }
        if index < self.active || self.active == self.tabs.len() {
            self.active -= 1;
        }
        Closed::Now(self.active().id)
    }

    pub fn select(&mut self, id: u32) -> bool {
        let Some(index) = self.position(id) else {
            return false;
        };
        self.activate(index);
        true
    }

    pub fn step(&mut self, by: i32) -> u32 {
        let target = (self.active as i64 + i64::from(by)).rem_euclid(self.tabs.len() as i64);
        self.activate(target as usize);
        self.active().id
    }

    pub fn move_to(&mut self, id: u32, index: usize) -> bool {
        let Some(from) = self.position(id) else {
            return false;
        };
        let to = index.min(self.tabs.len() - 1);
        if to == from {
            return true;
        }
        let active = self.active().id;
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = self.position(active).unwrap_or_default();
        self.opened_in_background.clear();
        true
    }

    pub fn set_title(&mut self, id: u32, title: String) -> bool {
        let Some(index) = self.position(id) else {
            return false;
        };
        self.tabs[index].title = clean(&title);
        true
    }

    pub fn set_url(&mut self, id: u32, url: Url) -> bool {
        let Some(index) = self.position(id) else {
            return false;
        };
        self.tabs[index].url = url;
        true
    }

    pub fn active(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn all(&self) -> &[Tab] {
        &self.tabs
    }

    fn tab(&mut self, url: Url) -> Tab {
        let id = self.next_id;
        self.next_id += 1;
        Tab {
            id,
            title: clean(url.host_str().unwrap_or_default()),
            url,
        }
    }

    fn saved(&mut self, saved: SavedTab) -> Tab {
        let mut tab = self.tab(saved.url);
        if !saved.title.is_empty() {
            tab.title = clean(&saved.title);
        }
        tab
    }

    fn position(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    fn activate(&mut self, index: usize) {
        if index != self.active {
            self.active = index;
            self.opened_in_background.clear();
        }
    }
}

fn clean(title: &str) -> String {
    title
        .chars()
        .take(TITLE_LIMIT)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
