//! What the menus can do, and when.

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSPrintInfo};
use objc2_web_kit::WKWebView;

use crate::{
    closing,
    delegate::{Attached, Step},
    field, input, islnd, links, opening, site, window, zoom,
};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Settings,
    NewTab,
    OpenAddress,
    CloseTab,
    CloseWindow,
    OpenInBrowser,
    Print,
    Find,
    FindNext,
    FindPrevious,
    Reload,
    ActualSize,
    ZoomIn,
    ZoomOut,
    Back,
    Forward,
    Home,
    NextTab,
    PreviousTab,
    /// Counted from 0.
    ShowTab(usize),
    ShowLastTab,
}

/// The window the menus act on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Front {
    Main,
    Popup(u32),
    Nothing,
}

/// What decides whether an action makes sense.
struct Now {
    front: Front,
    /// A question is up in the front window.
    asking: bool,
    tabs_on: bool,
    tabs: usize,
    can_go_back: bool,
    can_go_forward: bool,
    on_web_page: bool,
    can_find_again: bool,
    zoom: f64,
}

pub fn is_available(action: Action) -> bool {
    MainThreadMarker::new().is_some_and(|mtm| Now::look(mtm).allows(action))
}

impl Now {
    fn look(mtm: MainThreadMarker) -> Self {
        let (front, asking) = front(mtm);
        let page = front.page();
        let page = page.as_deref();
        let (tabs_on, tabs) = site::tab_count();
        Self {
            front,
            asking,
            tabs_on,
            tabs,
            can_go_back: page.is_some_and(|page| can_step(page, Step::Back)),
            can_go_forward: page.is_some_and(|page| can_step(page, Step::Forward)),
            on_web_page: page.is_some_and(links::is_on_web),
            can_find_again: field::can_find_again(),
            zoom: zoom::now(),
        }
    }

    fn allows(&self, action: Action) -> bool {
        let in_main = self.front == Front::Main;
        let on_page = self.front != Front::Nothing && !self.asking;
        match action {
            Action::Settings => true,
            Action::NewTab => self.tabs_on,
            Action::OpenAddress | Action::Home => {
                self.front == Front::Nothing || in_main && on_page
            }
            Action::CloseTab | Action::CloseWindow | Action::Print | Action::Reload => on_page,
            Action::OpenInBrowser => on_page && self.on_web_page,
            Action::Find => in_main && on_page,
            Action::FindNext | Action::FindPrevious => in_main && on_page && self.can_find_again,
            Action::ActualSize => self.zoom != 1.0,
            Action::ZoomIn => zoom::larger(self.zoom).is_some(),
            Action::ZoomOut => zoom::smaller(self.zoom).is_some(),
            Action::Back => on_page && self.can_go_back,
            Action::Forward => on_page && self.can_go_forward,
            Action::NextTab | Action::PreviousTab | Action::ShowLastTab => in_main && self.tabs > 1,
            Action::ShowTab(index) => in_main && self.tabs > 1 && index < self.tabs,
        }
    }
}

impl Front {
    fn page(self) -> Option<Retained<WKWebView>> {
        match self {
            Self::Main => site::active(),
            Self::Popup(id) => site::view(id),
            Self::Nothing => None,
        }
    }
}

fn front(mtm: MainThreadMarker) -> (Front, bool) {
    let Some(key) = NSApplication::sharedApplication(mtm).keyWindow() else {
        let main = window::native().is_some_and(|window| window.isVisible());
        return (if main { Front::Main } else { Front::Nothing }, false);
    };
    let window = key.sheetParent().unwrap_or(key);
    let asking = window.attachedSheet().is_some();
    match site::popup_in(&window) {
        Some(id) => (Front::Popup(id), asking),
        None if window::is_shown() => (Front::Main, asking),
        None => (Front::Nothing, asking),
    }
}

pub fn perform(action: Action) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    input::forget_all();
    let now = Now::look(mtm);
    if !now.allows(action) {
        return;
    }
    let page = now.front.page();
    match action {
        Action::Settings => islnd::show_settings(mtm),
        Action::NewTab => opening::open_home(),
        Action::OpenAddress => field::ask_address(),
        Action::CloseTab => match now.front {
            Front::Popup(id) => closing::request(id),
            _ if now.tabs == 1 => window::hide(),
            _ => site::active_id().into_iter().for_each(closing::request),
        },
        Action::CloseWindow => match now.front {
            Front::Popup(id) => closing::request(id),
            _ => window::hide(),
        },
        Action::Find => field::ask_find(),
        Action::FindNext => field::find_again(false),
        Action::FindPrevious => field::find_again(true),
        Action::ActualSize => zoom::set(1.0),
        Action::ZoomIn => zoom::larger(now.zoom).into_iter().for_each(zoom::set),
        Action::ZoomOut => zoom::smaller(now.zoom).into_iter().for_each(zoom::set),
        Action::NextTab => site::step(1),
        Action::PreviousTab => site::step(-1),
        Action::ShowTab(index) => site::show_at(index),
        Action::ShowLastTab => site::show_at(now.tabs - 1),
        Action::Home => {
            window::show();
            if let Some(page) = site::active() {
                site::go_home(&page);
            }
        }
        Action::OpenInBrowser | Action::Print | Action::Reload | Action::Back | Action::Forward => {
            if let Some(page) = page {
                on_page(action, &page);
            }
        }
    }
}

/// What the top row's buttons and the menus do to one page.
pub fn on_page(action: Action, page: &WKWebView) {
    match action {
        Action::OpenInBrowser => links::open_in_browser(page),
        Action::Print => print(page),
        Action::Reload => on_site(page, Attached::reload),
        Action::Back => on_site(page, |site| site.step(Step::Back)),
        Action::Forward => on_site(page, |site| site.step(Step::Forward)),
        _ => {}
    }
}

fn can_step(page: &WKWebView, step: Step) -> bool {
    site::id_of(page).and_then(|id| site::read_site(id, |site| site.attached.can_step(step)))
        == Some(true)
}

fn on_site(page: &WKWebView, act: impl FnOnce(&Attached)) {
    if let Some(id) = site::id_of(page) {
        site::read_site(id, |site| act(&site.attached));
    }
}

fn print(page: &WKWebView) {
    let Some(window) = page.window() else { return };
    // SAFETY: without a delegate or a selector, nothing is called back and no context is needed.
    unsafe {
        let operation = page.printOperationWithPrintInfo(&NSPrintInfo::sharedPrintInfo());
        // The web engine leaves this view without a size, and then prints nothing.
        if let Some(view) = operation.view() {
            view.setFrame(page.bounds());
        }
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &window,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Action; 21] = [
        Action::Settings,
        Action::NewTab,
        Action::OpenAddress,
        Action::CloseTab,
        Action::CloseWindow,
        Action::OpenInBrowser,
        Action::Print,
        Action::Find,
        Action::FindNext,
        Action::FindPrevious,
        Action::Reload,
        Action::ActualSize,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::Back,
        Action::Forward,
        Action::Home,
        Action::NextTab,
        Action::PreviousTab,
        Action::ShowTab(1),
        Action::ShowLastTab,
    ];

    fn now() -> Now {
        Now {
            front: Front::Main,
            asking: false,
            tabs_on: true,
            tabs: 2,
            can_go_back: true,
            can_go_forward: true,
            on_web_page: true,
            can_find_again: true,
            zoom: 1.25,
        }
    }

    fn refused(now: &Now) -> Vec<Action> {
        ALL.into_iter()
            .filter(|action| !now.allows(*action))
            .collect()
    }

    #[test]
    fn everything_works_on_a_page_with_a_history() {
        assert_eq!(refused(&now()), []);
    }

    #[test]
    fn a_question_leaves_only_what_does_not_touch_its_page() {
        let asking = Now {
            asking: true,
            ..now()
        };
        for action in [Action::NewTab, Action::NextTab, Action::ShowTab(0)] {
            assert!(asking.allows(action), "{action:?}");
        }
        for action in [
            Action::CloseTab,
            Action::CloseWindow,
            Action::Reload,
            Action::Find,
        ] {
            assert!(!asking.allows(action), "{action:?}");
        }
    }

    #[test]
    fn a_popup_has_no_tabs_and_no_field() {
        let popup = Now {
            front: Front::Popup(7),
            ..now()
        };
        let main_only = [
            Action::OpenAddress,
            Action::Find,
            Action::FindNext,
            Action::FindPrevious,
            Action::Home,
            Action::NextTab,
            Action::PreviousTab,
            Action::ShowTab(1),
            Action::ShowLastTab,
        ];
        assert_eq!(refused(&popup), main_only);
    }

    #[test]
    fn without_a_window_only_what_brings_it_back_works() {
        let hidden = Now {
            front: Front::Nothing,
            ..now()
        };
        for action in ALL {
            let works = matches!(
                action,
                Action::Settings
                    | Action::NewTab
                    | Action::OpenAddress
                    | Action::Home
                    | Action::ActualSize
                    | Action::ZoomIn
                    | Action::ZoomOut
            );
            assert_eq!(hidden.allows(action), works, "{action:?}");
        }
    }

    #[test]
    fn a_single_page_without_tabs_offers_neither() {
        let single = Now {
            tabs_on: false,
            tabs: 1,
            ..now()
        };
        let tabs_only = [
            Action::NewTab,
            Action::NextTab,
            Action::PreviousTab,
            Action::ShowTab(1),
            Action::ShowLastTab,
        ];
        assert_eq!(refused(&single), tabs_only);
    }

    #[test]
    fn zoom_stops_at_its_limits() {
        let at = |zoom| refused(&Now { zoom, ..now() });
        assert_eq!(at(3.0), [Action::ZoomIn]);
        assert_eq!(at(0.5), [Action::ZoomOut]);
        assert_eq!(at(1.0), [Action::ActualSize]);
    }
}
