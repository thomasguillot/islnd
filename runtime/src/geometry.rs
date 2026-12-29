pub const TOOLBAR_HEIGHT: f64 = 44.0;
const STRIP_HEIGHT: f64 = 28.0;
const POPUP: (f64, f64) = (520.0, 640.0);
const POPUP_MIN: (f64, f64) = (320.0, 240.0);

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
/// screen, or put it out of sight.
pub fn popup_frame(
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
    parent: Rect,
    screen: Rect,
) -> Rect {
    let fit = |wanted: Option<f64>, usual: f64, least: f64, most: f64| {
        let wanted = wanted.filter(|value| value.is_finite() && *value > 0.0);
        wanted.unwrap_or(usual).max(least).min(most)
    };
    let width = fit(size.0, POPUP.0, POPUP_MIN.0, screen.width);
    let height = fit(size.1, POPUP.1, POPUP_MIN.1, screen.height);
    let place = |wanted: Option<f64>, center: f64, start: f64, room: f64| {
        let wanted = wanted.filter(|value| value.is_finite()).unwrap_or(center);
        wanted.min(start + room).max(start)
    };
    Rect {
        x: place(
            position.0,
            parent.x + (parent.width - width) / 2.0,
            screen.x,
            screen.width - width,
        ),
        y: place(
            position.1,
            parent.y + (parent.height - height) / 2.0,
            screen.y,
            screen.height - height,
        ),
        width,
        height,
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
        );
        assert_eq!((asked.x, asked.y), (50.0, 60.0));
        assert_eq!((asked.width, asked.height), (400.0, 300.0));
        let centered = popup_frame((Some(400.0), Some(300.0)), (None, None), PARENT, SCREEN);
        assert_eq!((centered.x, centered.y), (500.0, 300.0));
    }

    #[test]
    fn a_popup_is_never_tiny_huge_or_out_of_sight() {
        for wild in [-5000.0, 0.0, 1.0, 99999.0, f64::NAN, f64::INFINITY] {
            let value = Some(wild);
            let frame = popup_frame((value, value), (value, value), PARENT, SCREEN);
            assert!(frame.width >= 320.0 && frame.height >= 240.0, "{wild}");
            assert!(frame.x >= SCREEN.x && frame.y >= SCREEN.y, "{wild}");
            assert!(frame.x + frame.width <= SCREEN.x + SCREEN.width, "{wild}");
            assert!(frame.y + frame.height <= SCREEN.y + SCREEN.height, "{wild}");
        }
    }
}
