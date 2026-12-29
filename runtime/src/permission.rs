//! Which sites may download more than one file at a time.

use std::{cell::RefCell, collections::HashMap};

use crate::{
    input::{self, Use},
    questions::{self, Question},
};

const LIMIT: usize = 100;

type Waiting = Vec<Box<dyn FnOnce(bool)>>;

enum Verdict {
    Asking(Waiting),
    Given { yes: bool, to: u32 },
}

thread_local! {
    static VERDICTS: RefCell<HashMap<String, Verdict>> = RefCell::default();
}

/// Lets a page that was refused ask again.
pub fn start_over(site: u32) {
    VERDICTS.with_borrow_mut(|all| {
        all.retain(
            |_, verdict| !matches!(verdict, Verdict::Given { yes: false, to } if *to == site),
        );
    });
}

/// Lets a page have one download for each click or key press. For more it needs a yes, which is
/// asked for once per site.
pub fn ask(site: u32, host: Option<String>, decide: impl FnOnce(bool) + 'static) {
    if input::take(site, Use::Download).is_some() {
        return decide(true);
    }
    let key = host.clone().unwrap_or_else(|| format!("#{site}"));
    let mut decide: Option<Box<dyn FnOnce(bool)>> = Some(Box::new(decide));
    let given = VERDICTS.with_borrow_mut(|all| match all.get_mut(&key) {
        Some(Verdict::Given { yes, .. }) => Some(*yes),
        Some(Verdict::Asking(waiting)) if waiting.len() >= LIMIT => Some(false),
        Some(Verdict::Asking(waiting)) => {
            waiting.extend(decide.take());
            Some(false)
        }
        None => {
            let waiting = decide.take().into_iter().collect();
            all.insert(key.clone(), Verdict::Asking(waiting));
            None
        }
    });
    if let Some(yes) = given {
        if let Some(decide) = decide {
            decide(yes);
        }
        return;
    }
    let question = Question {
        title: format!(
            "Allow {} to download several files?",
            host.as_deref().unwrap_or("an embedded page")
        ),
        buttons: ["Don't Allow", "Allow"],
        careful: true,
        ..Question::default()
    };
    questions::ask(site, question, move |answer| {
        let yes = answer.button == Some(1);
        let asked = VERDICTS.with_borrow_mut(|all| {
            let asked = all.remove(&key);
            if answer.button.is_some() {
                all.insert(key, Verdict::Given { yes, to: site });
            }
            asked
        });
        if let Some(Verdict::Asking(waiting)) = asked {
            for decide in waiting {
                decide(yes);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reload_forgets_a_no_but_keeps_a_yes() {
        let given = |yes, to| Verdict::Given { yes, to };
        VERDICTS.with_borrow_mut(|all| {
            all.insert("no.com".into(), given(false, 1));
            all.insert("yes.com".into(), given(true, 1));
            all.insert("elsewhere.com".into(), given(false, 2));
        });
        start_over(1);
        VERDICTS.with_borrow(|all| {
            assert!(!all.contains_key("no.com"));
            assert!(all.contains_key("yes.com") && all.contains_key("elsewhere.com"));
        });
    }
}
