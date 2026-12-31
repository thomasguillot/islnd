//! One zoom for the whole app.

use crate::{
    session,
    site::{change, read},
};

// SAFETY, for the calls to the web engine: its views, frames and actions never leave the main
// thread, as their types make sure, and every argument is alive and of the kind the method takes.

const STEPS: [f64; 11] = [0.5, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

pub fn larger(zoom: f64) -> Option<f64> {
    STEPS.into_iter().find(|step| *step > zoom)
}

pub fn smaller(zoom: f64) -> Option<f64> {
    STEPS.into_iter().rev().find(|step| *step < zoom)
}

pub fn now() -> f64 {
    read(|sites| Some(sites.zoom)).unwrap_or(1.0)
}

pub fn set(zoom: f64) {
    let views = change(|sites| {
        sites.zoom = zoom;
        let views = sites.open.iter().map(|site| site.attached.webview.clone());
        Some(views.collect::<Vec<_>>())
    });
    for view in views.unwrap_or_default() {
        unsafe { view.setPageZoom(zoom) };
    }
    session::note();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_go_up_and_back_down() {
        let up: Vec<_> = std::iter::successors(Some(0.5), |zoom| larger(*zoom)).collect();
        assert_eq!(up, STEPS);
        let mut down: Vec<_> = std::iter::successors(Some(3.0), |zoom| smaller(*zoom)).collect();
        down.reverse();
        assert_eq!(down, STEPS);
    }

    #[test]
    fn an_odd_zoom_goes_to_the_next_step() {
        assert_eq!(larger(1.1), Some(1.15));
        assert_eq!(smaller(1.1), Some(1.0));
    }
}
