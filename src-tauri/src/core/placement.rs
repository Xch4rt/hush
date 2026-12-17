//! Panel placement. Coordinates are logical points with a top-left origin;
//! platform adapters convert from their native space.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    pub fn inset(&self, d: f64) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Anchor {
    #[default]
    Bottom,
    Top,
    /// Panel centre as a fraction of the visible frame (0–1 on each axis).
    Custom { fx: f64, fy: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Grow {
    Up,
    Down,
}

pub const PANEL_WIDTH: f64 = 384.0;
pub const EDGE_GAP: f64 = 32.0;
pub const MIN_SIDE: f64 = 16.0;
pub const CARET_CLEARANCE: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The panel at its maximum height (the area it may occupy).
    pub frame: Rect,
    pub grow: Grow,
}

/// Place a panel of `max_h` points inside `visible` (screen minus menu bar
/// and Dock). The panel never gets closer than 16 pt to the screen sides;
/// if the caret is known and covered, the panel moves the minimum amount.
pub fn place(visible: Rect, max_h: f64, anchor: Anchor, caret: Option<Rect>) -> Placement {
    let w = PANEL_WIDTH.min(visible.w - 2.0 * MIN_SIDE).max(160.0);
    let cx = visible.x + visible.w / 2.0;
    let (mut frame, grow) = match anchor {
        Anchor::Bottom => (Rect::new(cx - w / 2.0, visible.bottom() - EDGE_GAP - max_h, w, max_h), Grow::Up),
        Anchor::Top => (Rect::new(cx - w / 2.0, visible.y + EDGE_GAP, w, max_h), Grow::Down),
        Anchor::Custom { fx, fy } => {
            let fx = fx.clamp(0.0, 1.0);
            let fy = fy.clamp(0.0, 1.0);
            let x = visible.x + fx * visible.w - w / 2.0;
            let y = visible.y + fy * visible.h - max_h / 2.0;
            (Rect::new(x, y, w, max_h), if fy < 0.5 { Grow::Down } else { Grow::Up })
        }
    };
    frame = clamp_into(frame, visible);

    if let Some(caret) = caret {
        let caret = caret.inset(CARET_CLEARANCE);
        if frame.intersects(&caret) {
            let up = Rect { y: caret.y - frame.h, ..frame };
            let down = Rect { y: caret.bottom(), ..frame };
            let fits = |r: &Rect| r.y >= visible.y && r.bottom() <= visible.bottom();
            let mut options: Vec<Rect> = [up, down].into_iter().filter(fits).collect();
            options.sort_by(|a, b| (a.y - frame.y).abs().total_cmp(&(b.y - frame.y).abs()));
            if let Some(best) = options.first() {
                frame = *best;
            }
        }
    }
    Placement { frame, grow }
}

fn clamp_into(mut r: Rect, v: Rect) -> Rect {
    let min_x = v.x + MIN_SIDE;
    let max_x = v.right() - MIN_SIDE - r.w;
    r.x = if max_x < min_x { v.x + (v.w - r.w) / 2.0 } else { r.x.clamp(min_x, max_x) };
    let min_y = v.y + MIN_SIDE;
    let max_y = v.bottom() - MIN_SIDE - r.h;
    r.y = if max_y < min_y { v.y } else { r.y.clamp(min_y, max_y) };
    r
}

/// Convert a dragged panel position back into a per-screen custom anchor.
pub fn anchor_from_frame(visible: Rect, frame: Rect) -> Anchor {
    Anchor::Custom {
        fx: ((frame.x + frame.w / 2.0 - visible.x) / visible.w).clamp(0.0, 1.0),
        fy: ((frame.y + frame.h / 2.0 - visible.y) / visible.h).clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0.0, y: 25.0, w: 1512.0, h: 870.0 };

    #[test]
    fn bottom_center_32pt_above_visible_edge() {
        let p = place(SCREEN, 154.0, Anchor::Bottom, None);
        assert_eq!(p.frame.w, 384.0);
        assert_eq!(p.frame.x, (1512.0 - 384.0) / 2.0);
        assert_eq!(p.frame.bottom(), SCREEN.bottom() - 32.0);
        assert_eq!(p.grow, Grow::Up);
    }

    #[test]
    fn narrow_screen_keeps_16pt_sides() {
        let narrow = Rect::new(0.0, 0.0, 380.0, 600.0);
        let p = place(narrow, 154.0, Anchor::Bottom, None);
        assert_eq!(p.frame.x, 16.0);
        assert_eq!(p.frame.w, 348.0);
    }

    #[test]
    fn top_anchor_grows_down() {
        let p = place(SCREEN, 154.0, Anchor::Top, None);
        assert_eq!(p.frame.y, SCREEN.y + 32.0);
        assert_eq!(p.grow, Grow::Down);
    }

    #[test]
    fn caret_under_panel_moves_it_minimally() {
        let base = place(SCREEN, 154.0, Anchor::Bottom, None);
        let caret = Rect::new(700.0, base.frame.bottom() - 20.0, 2.0, 18.0);
        let p = place(SCREEN, 154.0, Anchor::Bottom, Some(caret));
        assert!(!p.frame.intersects(&caret));
        assert_eq!(p.frame.bottom(), caret.y - CARET_CLEARANCE);
    }

    #[test]
    fn caret_elsewhere_does_not_move_panel() {
        let base = place(SCREEN, 154.0, Anchor::Bottom, None);
        let p = place(SCREEN, 154.0, Anchor::Bottom, Some(Rect::new(10.0, 100.0, 2.0, 18.0)));
        assert_eq!(p, base);
    }

    #[test]
    fn custom_anchor_round_trips() {
        let frame = Rect::new(200.0, 300.0, 384.0, 154.0);
        let a = anchor_from_frame(SCREEN, frame);
        let p = place(SCREEN, 154.0, a, None);
        assert!((p.frame.x - frame.x).abs() < 1e-9);
        assert!((p.frame.y - frame.y).abs() < 1e-9);
    }
}
