pub const TOOLBAR_HEIGHT: f64 = 44.0;
const STRIP_HEIGHT: f64 = 28.0;
const POPUP: (f64, f64) = (520.0, 640.0);
const POPUP_MIN: (f64, f64) = (320.0, 240.0);
const BESIDE: f64 = 24.0;
/// The smallest main window.
pub const WINDOW_MIN: (f64, f64) = (640.0, 320.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn rect(y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x: 0.0,
        y,
        width,
        height,
    }
}

pub struct Layout {
    pub toolbar: Rect,
    pub site: Rect,
}

pub fn layout(width: f64, height: f64, toolbar: bool) -> Layout {
    let top = if toolbar {
        TOOLBAR_HEIGHT
    } else {
        STRIP_HEIGHT
    };
    Layout {
        toolbar: rect(0.0, width, top),
        site: rect(top, width, (height - top).max(0.0)),
    }
}

/// Where a pop-up goes, counted from the top left. A page can't make it tiny, larger than the
/// screen, or put it out of sight. One without a place of its own goes beside those already there.
pub fn popup_frame(
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
    parent: Rect,
    screen: Rect,
    others: &[Rect],
) -> Rect {
    let known = |value: Option<f64>| value.filter(|value| value.is_finite());
    let fit = |wanted: Option<f64>, usual: f64, least: f64, most: f64| {
        let wanted = known(wanted).filter(|value| *value > 0.0);
        wanted.unwrap_or(usual).max(least).min(most)
    };
    let width = fit(size.0, POPUP.0, POPUP_MIN.0, screen.width);
    let height = fit(size.1, POPUP.1, POPUP_MIN.1, screen.height);
    let center = (
        parent.x + (parent.width - width) / 2.0,
        parent.y + (parent.height - height) / 2.0,
    );
    let shifted = |steps: usize| {
        let by = steps as f64 * BESIDE;
        Rect {
            x: known(position.0).unwrap_or(center.0 + by),
            y: known(position.1).unwrap_or(center.1 + by),
            width,
            height,
        }
        .inside(screen)
    };
    (0..others.len())
        .map(shifted)
        .find(|frame| !others.iter().any(|other| frame.covers_corner_of(*other)))
        .unwrap_or_else(|| shifted(others.len()))
}

/// Where the main window comes back: on the screen that shows most of it, whole and not too
/// small. The first screen stands in for one that is gone.
pub fn restored_frame(saved: Rect, screens: &[Rect]) -> Option<Rect> {
    let first = *screens.first()?;
    let screen = screens.iter().fold(first, |best, screen| {
        if saved.overlap(*screen) > saved.overlap(best) {
            *screen
        } else {
            best
        }
    });
    let sized = Rect {
        width: saved.width.max(WINDOW_MIN.0).min(screen.width),
        height: saved.height.max(WINDOW_MIN.1).min(screen.height),
        ..saved
    };
    Some(sized.inside(screen))
}

impl Rect {
    fn inside(self, screen: Self) -> Self {
        let place = |at: f64, start: f64, room: f64| at.min(start + room).max(start);
        Self {
            x: place(self.x, screen.x, screen.width - self.width),
            y: place(self.y, screen.y, screen.height - self.height),
            ..self
        }
    }

    fn covers_corner_of(self, other: Self) -> bool {
        (self.x - other.x).abs() < BESIDE / 2.0 && (self.y - other.y).abs() < BESIDE / 2.0
    }

    fn overlap(self, other: Self) -> f64 {
        let shared = |a: f64, a_size: f64, b: f64, b_size: f64| {
            ((a + a_size).min(b + b_size) - a.max(b)).max(0.0)
        };
        shared(self.x, self.width, other.x, other.width)
            * shared(self.y, self.height, other.y, other.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toolbar_sits_above_the_site() {
        let layout = layout(1000.0, 680.0, true);
        assert_eq!(layout.toolbar, rect(0.0, 1000.0, 44.0));
        assert_eq!(layout.site, rect(44.0, 1000.0, 636.0));
    }

    #[test]
    fn a_hidden_toolbar_leaves_a_strip() {
        let layout = layout(1000.0, 680.0, false);
        assert_eq!(layout.toolbar, rect(0.0, 1000.0, 28.0));
        assert_eq!(layout.site, rect(28.0, 1000.0, 652.0));
    }

    #[test]
    fn a_tiny_window_never_gets_a_negative_height() {
        assert_eq!(layout(200.0, 20.0, true).site.height, 0.0);
    }

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 30.0,
        width: 1440.0,
        height: 850.0,
    };
    const PARENT: Rect = Rect {
        x: 200.0,
        y: 100.0,
        width: 1000.0,
        height: 700.0,
    };

    #[test]
    fn a_popup_opens_where_it_asked_or_over_its_window() {
        let asked = popup_frame(
            (Some(400.0), Some(300.0)),
            (Some(50.0), Some(60.0)),
            PARENT,
            SCREEN,
            &[],
        );
        assert_eq!((asked.x, asked.y), (50.0, 60.0));
        assert_eq!((asked.width, asked.height), (400.0, 300.0));
        let centered = popup_frame(
            (Some(400.0), Some(300.0)),
            (None, None),
            PARENT,
            SCREEN,
            &[],
        );
        assert_eq!((centered.x, centered.y), (500.0, 300.0));
    }

    #[test]
    fn popups_do_not_lie_on_top_of_each_other() {
        let mut open = Vec::new();
        for _ in 0..3 {
            let frame = popup_frame((None, None), (None, None), PARENT, SCREEN, &open);
            assert!(open.iter().all(|other: &Rect| other.x != frame.x));
            open.push(frame);
        }
        let first = open.remove(0);
        let again = popup_frame((None, None), (None, None), PARENT, SCREEN, &open);
        assert_eq!(again, first);
    }

    #[test]
    fn a_popup_is_never_tiny_huge_or_out_of_sight() {
        for wild in [-5000.0, 0.0, 1.0, 99999.0, f64::NAN, f64::INFINITY] {
            let value = Some(wild);
            let frame = popup_frame((value, value), (value, value), PARENT, SCREEN, &[]);
            assert!(frame.width >= 320.0 && frame.height >= 240.0, "{wild}");
            assert!(frame.x >= SCREEN.x && frame.y >= SCREEN.y, "{wild}");
            assert!(frame.x + frame.width <= SCREEN.x + SCREEN.width, "{wild}");
            assert!(frame.y + frame.height <= SCREEN.y + SCREEN.height, "{wild}");
        }
    }

    const SECOND: Rect = Rect {
        x: 1440.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };

    fn at(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_window_returns_to_where_it_was() {
        for frame in [
            at(100.0, 80.0, 900.0, 600.0),
            at(1500.0, 5.0, 1800.0, 1000.0),
        ] {
            assert_eq!(restored_frame(frame, &[SCREEN, SECOND]), Some(frame));
        }
    }

    #[test]
    fn a_window_from_a_lost_screen_moves_to_the_first() {
        let frame = at(1500.0, 100.0, 1800.0, 1000.0);
        assert_eq!(restored_frame(frame, &[SCREEN]), Some(SCREEN));
        let small = restored_frame(at(-3000.0, 9000.0, 800.0, 500.0), &[SCREEN]);
        assert_eq!(small, Some(at(0.0, 380.0, 800.0, 500.0)));
    }

    #[test]
    fn a_window_is_never_restored_too_small() {
        let frame = restored_frame(at(10.0, 40.0, 200.0, 200.0), &[SCREEN]).unwrap();
        assert_eq!((frame.width, frame.height), WINDOW_MIN);
        assert_eq!(restored_frame(frame, &[]), None);
    }
}
