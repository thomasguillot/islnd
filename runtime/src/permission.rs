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
    Given(bool),
}

thread_local! {
    static VERDICTS: RefCell<HashMap<String, Verdict>> = RefCell::default();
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
        Some(Verdict::Given(yes)) => Some(*yes),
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
                all.insert(key, Verdict::Given(yes));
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
