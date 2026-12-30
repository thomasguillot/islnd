//! Questions on a sheet, one at a time per window. One from a tab in the background waits, and
//! one that is up goes away and comes back with its tab.

use std::cell::{Cell, RefCell};

use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSColor, NSFont, NSModalResponse,
    NSScrollView, NSTextField, NSTextView, NSView, NSWindow,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::{closing, later::later, quit, site};

const SET_ASIDE: NSModalResponse = -7001;
const CAREFUL_FOR: f64 = 0.5;
const RETRY: f64 = 0.1;
const WAITING_LIMIT: usize = 20;
const TEXT_LIMIT: usize = 10_000;
const FEW_LINES: usize = 8;
const FEW_LETTERS: usize = 400;
const WIDTH: f64 = 260.0;

/// What a question of a page has to do with closing it.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Topic {
    #[default]
    Other,
    Leaving,
    /// A form would be sent once more.
    Sending,
    /// Asked by us, as the page doesn't answer.
    Hanging,
}

#[derive(Default)]
pub struct Question {
    pub title: String,
    pub text: String,
    /// The first one answers to Return.
    pub buttons: [&'static str; 2],
    /// Which button Escape stands for.
    pub escape: usize,
    /// The second button waits a moment, so a click meant for the page can't press it.
    pub careful: bool,
    pub field: Option<String>,
    pub can_stop: bool,
    pub topic: Topic,
}

pub struct Answer {
    pub button: Option<usize>,
    /// The page went away first, or doesn't need the answer any more.
    pub is_gone: bool,
    pub text: String,
    pub stop: bool,
}

struct Sheet {
    alert: Retained<NSAlert>,
    parent: Retained<NSWindow>,
    field: Option<Retained<NSTextField>>,
}

struct Entry {
    id: u64,
    site: u32,
    question: Question,
    answer: Box<dyn FnOnce(Answer)>,
    sheet: Option<Sheet>,
}

thread_local! {
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

pub fn ask(site: u32, question: Question, answer: impl FnOnce(Answer) + 'static) {
    let waiting = ENTRIES.with_borrow(|all| all.iter().filter(|e| e.site == site).count());
    if waiting >= WAITING_LIMIT || quit::all_agreed() {
        answer(Answer::none(quit::all_agreed()));
        return;
    }
    let id = NEXT.replace(NEXT.get() + 1);
    ENTRIES.with_borrow_mut(|all| {
        all.push(Entry {
            id,
            site,
            question,
            answer: Box::new(answer),
            sheet: None,
        });
    });
    refresh();
}

pub fn any_shown() -> bool {
    ENTRIES.with_borrow(|all| all.iter().any(|entry| entry.sheet.is_some()))
}

/// Whether a page has a question of its own.
pub fn waiting(site: u32) -> bool {
    let is_own = |entry: &Entry| entry.site == site && entry.question.topic != Topic::Hanging;
    ENTRIES.with_borrow(|all| all.iter().any(is_own))
}

/// Puts up what belongs to the pages on screen and sets the rest aside.
pub fn refresh() {
    let hidden: Vec<_> = ENTRIES.with_borrow(|all| {
        all.iter()
            .filter(|entry| site::window_if_shown(entry.site).is_none())
            .filter_map(|entry| entry.sheet.as_ref())
            .map(|sheet| (sheet.parent.clone(), sheet.alert.window()))
            .collect()
    });
    for (parent, sheet) in hidden {
        parent.endSheet_returnCode(&sheet, SET_ASIDE);
    }

    let waiting: Vec<_> = ENTRIES.with_borrow(|all| {
        all.iter()
            .filter(|entry| entry.sheet.is_none())
            .filter_map(|entry| Some((entry.id, site::window_if_shown(entry.site)?)))
            .collect()
    });
    let mut busy = false;
    for (id, window) in waiting {
        if window.attachedSheet().is_some() {
            busy |= !ENTRIES.with_borrow(|all| {
                all.iter()
                    .filter_map(|entry| entry.sheet.as_ref())
                    .any(|sheet| sheet.parent == window)
            });
        } else {
            show(id, window);
        }
    }
    if busy {
        later(RETRY, refresh);
    }
}

/// Answers a question with its Escape button. Says whether this window was one.
pub fn escape(window: &NSWindow) -> bool {
    let found = ENTRIES.with_borrow(|all| {
        all.iter().find_map(|entry| {
            let sheet = entry.sheet.as_ref()?;
            (*sheet.alert.window() == *window)
                .then(|| (sheet.parent.clone(), entry.question.escape))
        })
    });
    let Some((parent, button)) = found else {
        return false;
    };
    parent.endSheet_returnCode(window, NSAlertFirstButtonReturn + button as NSModalResponse);
    true
}

/// Drops the questions of a page that is going away. Each still gets an answer, because the web
/// engine stops the app when one is missing.
pub fn forget(site: u32) {
    drop_all(|entry| entry.site == site);
}

/// Takes back a page's questions of one kind. Says whether there were any.
pub fn withdraw(site: u32, topic: Topic) -> bool {
    drop_all(|entry| entry.site == site && entry.question.topic == topic)
}

/// Drops every question, before the app quits.
pub fn abandon() {
    drop_all(|_| true);
}

fn drop_all(gone: impl Fn(&Entry) -> bool) -> bool {
    let gone: Vec<_> =
        ENTRIES.with_borrow_mut(|all| all.extract_if(.., |entry| gone(entry)).collect());
    let any = !gone.is_empty();
    for entry in gone {
        if let Some(sheet) = entry.sheet {
            sheet
                .parent
                .endSheet_returnCode(&sheet.alert.window(), SET_ASIDE);
        }
        (entry.answer)(Answer::none(true));
    }
    any
}

impl Answer {
    fn none(is_gone: bool) -> Self {
        Self {
            button: None,
            is_gone,
            text: String::new(),
            stop: false,
        }
    }
}

fn show(id: u64, parent: Retained<NSWindow>) {
    let mtm = MainThreadMarker::from(&*parent);
    let alert = NSAlert::new(mtm);
    let field = ENTRIES.with_borrow_mut(|all| {
        let entry = all.iter_mut().find(|entry| entry.id == id)?;
        let question = &entry.question;
        alert.setMessageText(&NSString::from_str(&question.title));
        let text = short(&question.text);
        let long = is_long(&text).then(|| scrolling(&text, mtm));
        if long.is_none() {
            alert.setInformativeText(&NSString::from_str(&text));
        }
        for (index, title) in question.buttons.iter().enumerate() {
            if title.is_empty() {
                continue;
            }
            let button = alert.addButtonWithTitle(&NSString::from_str(title));
            let key = if index == 0 { "\r" } else { "" };
            button.setKeyEquivalent(&NSString::from_str(key));
            if index == 1 && question.careful {
                button.setEnabled(false);
                later(CAREFUL_FOR, move || button.setEnabled(true));
            }
        }
        if question.can_stop {
            alert.setShowsSuppressionButton(true);
            if let Some(button) = alert.suppressionButton() {
                button.setTitle(&NSString::from_str("Don't let this page ask again"));
            }
        }
        let field = question.field.as_ref().map(|text| {
            let frame = NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, 24.0));
            let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), frame);
            field.setStringValue(&NSString::from_str(text));
            field.setAccessibilityLabel(Some(&NSString::from_str("Answer")));
            if let Some(cell) = field.cell() {
                cell.setSendsActionOnEndEditing(false);
            }
            let ok = alert.buttons().firstObject();
            // SAFETY: the button answers to `performClick:`, and the alert keeps both of them.
            unsafe {
                field.setTarget(ok.as_ref().map(|button| (**button).as_ref()));
                field.setAction(Some(sel!(performClick:)));
            }
            alert.window().setInitialFirstResponder(Some(&field));
            field
        });
        let parts = [
            long.map(Retained::into_super),
            field.clone().map(|field| field.into_super().into_super()),
        ];
        alert.setAccessoryView(stacked(parts.into_iter().flatten().collect(), mtm).as_deref());
        entry.sheet = Some(Sheet {
            alert: alert.clone(),
            parent: parent.clone(),
            field: field.clone(),
        });
        Some(field)
    });
    if field.is_none() {
        return;
    }
    // With more than one button, macOS would refuse to shut down without asking us.
    alert
        .window()
        .setPreventsApplicationTerminationWhenModal(false);
    let done = RcBlock::new(move |code| finished(id, code));
    alert.beginSheetModalForWindow_completionHandler(&parent, Some(&done));
}

fn finished(id: u64, code: NSModalResponse) {
    let entry = ENTRIES.with_borrow_mut(|all| {
        let index = all.iter().position(|entry| entry.id == id)?;
        let entry = &mut all[index];
        if code == SET_ASIDE {
            let typed = entry.sheet.take().and_then(|sheet| sheet.field);
            if let Some(field) = typed {
                entry.question.field = Some(crate::text::text(&field.stringValue()));
            }
            return None;
        }
        Some(all.remove(index))
    });
    if let Some(entry) = entry {
        quit::answered();
        let sheet = entry.sheet.as_ref();
        let text = sheet
            .and_then(|sheet| sheet.field.as_ref())
            .map(|field| crate::text::text(&field.stringValue()));
        let stop = entry.question.can_stop
            && sheet
                .and_then(|sheet| sheet.alert.suppressionButton())
                .is_some_and(|button| button.state() == 1);
        let button = usize::try_from(code - NSAlertFirstButtonReturn).ok();
        (entry.answer)(Answer {
            button: button.filter(|&button| button < 2),
            is_gone: false,
            text: text.unwrap_or_default(),
            stop,
        });
        closing::wait_for(entry.site);
    }
    later(0.0, refresh);
}

// Long text would push the buttons off the screen, so it scrolls instead.
fn is_long(text: &str) -> bool {
    text.lines().count() > FEW_LINES || text.chars().count() > FEW_LETTERS
}

fn scrolling(text: &str, mtm: MainThreadMarker) -> Retained<NSScrollView> {
    let view = NSTextView::scrollableTextView(mtm);
    view.setFrame(NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, 160.0)));
    view.setDrawsBackground(false);
    let words = view.documentView();
    if let Some(words) = words.and_then(|words| words.downcast::<NSTextView>().ok()) {
        words.setString(&NSString::from_str(text));
        words.setEditable(false);
        words.setDrawsBackground(false);
        words.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        words.setTextColor(Some(&NSColor::labelColor()));
    }
    view
}

/// One view with these below each other.
fn stacked(parts: Vec<Retained<NSView>>, mtm: MainThreadMarker) -> Option<Retained<NSView>> {
    const GAP: f64 = 8.0;
    if parts.len() < 2 {
        return parts.into_iter().next();
    }
    let gaps = GAP * (parts.len() - 1) as f64;
    let height = gaps
        + parts
            .iter()
            .map(|part| part.frame().size.height)
            .sum::<f64>();
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, height));
    let whole = NSView::initWithFrame(NSView::alloc(mtm), frame);
    let mut top = height;
    for part in parts {
        top -= part.frame().size.height;
        part.setFrameOrigin(NSPoint::new(0.0, top));
        whole.addSubview(&part);
        top -= GAP;
    }
    Some(whole)
}

fn short(text: &str) -> String {
    if text.chars().count() <= TEXT_LIMIT {
        return text.to_owned();
    }
    text.chars().take(TEXT_LIMIT).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_lines_or_letters_scroll() {
        assert!(!is_long("Sure?"));
        assert!(!is_long(&"line\n".repeat(FEW_LINES)));
        assert!(is_long(&"\n".repeat(FEW_LINES + 1)));
        assert!(is_long(&"word ".repeat(100)));
    }

    #[test]
    fn a_long_question_is_cut() {
        assert_eq!(short("Sure?"), "Sure?");
        let cut = short(&"é".repeat(20_000));
        assert_eq!(cut.chars().count(), TEXT_LIMIT + 1);
        assert!(cut.ends_with('…'));
    }
}
