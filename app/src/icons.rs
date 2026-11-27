//! Hand-drawn vector icons: crisp at any size and identical on every platform (system emoji
//! fonts differ between Windows, macOS, iPad and the web).
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Menu,
    Undo,
    Redo,
    Symmetry,
    Eye,
    Sliders,
    // stages
    Sculpt,
    Retopo,
    Unwrap,
    Bake,
    Paint,
    // tools
    Orbit,
    Select,
    Draw,
    Clay,
    Inflate,
    Smooth,
    Grab,
    Flatten,
    Pinch,
    Crease,
    Layer,
    Mask,
    Hook,
    Nudge,
    Twist,
    Pencil,
    Tube,
    Build,
    Extend,
    Loop,
    Knife,
    Move,
    Relax,
    Delete,
    Seam,
    Island,
    Brush,
    Erase,
    Picker,
    // actions
    Plus,
    Trash,
    Up,
    Down,
    Duplicate,
    Import,
    Export,
    Frame,
    Touch,
}

/// Draw `icon` filling `rect` (square works best) in `c`.
pub fn draw(p: &Painter, rect: Rect, icon: Icon, c: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s * 0.5);
    let q = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let w = (s * 0.075).max(1.2);
    let st = Stroke::new(w, c);
    let line = |pts: &[(f32, f32)]| p.add(Shape::line(pts.iter().map(|&(x, y)| q(x, y)).collect(), st));
    let closed = |pts: &[(f32, f32)]| p.add(Shape::closed_line(pts.iter().map(|&(x, y)| q(x, y)).collect(), st));
    let fill = |pts: &[(f32, f32)]| p.add(Shape::convex_polygon(pts.iter().map(|&(x, y)| q(x, y)).collect(), c, Stroke::NONE));
    let ring = |x: f32, y: f32, r: f32| p.circle_stroke(q(x, y), r * s, st);
    let dot = |x: f32, y: f32, r: f32| p.circle_filled(q(x, y), r * s, c);
    let arc = |x: f32, y: f32, r: f32, a0: f32, a1: f32| {
        let n = 18;
        let pts: Vec<Pos2> = (0..=n).map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            q(x + r * a.cos(), y + r * a.sin())
        }).collect();
        p.add(Shape::line(pts, st));
    };
    let arrow = |x0: f32, y0: f32, x1: f32, y1: f32| {
        line(&[(x0, y0), (x1, y1)]);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l = (dx * dx + dy * dy).sqrt().max(1e-4);
        let (ux, uy) = (dx / l * 0.13, dy / l * 0.13);
        line(&[(x1 - ux - uy * 0.8, y1 - uy + ux * 0.8), (x1, y1), (x1 - ux + uy * 0.8, y1 - uy - ux * 0.8)]);
    };
    use std::f32::consts::PI;
    match icon {
        Icon::Menu => {
            for y in [0.3, 0.5, 0.7] {
                line(&[(0.22, y), (0.78, y)]);
            }
        }
        Icon::Undo | Icon::Redo => {
            let flip = icon == Icon::Redo;
            let fx = |x: f32| if flip { 1.0 - x } else { x };
            let pts: Vec<(f32, f32)> = (0..=14).map(|i| {
                let a = -PI * 0.5 + PI * i as f32 / 14.0;
                (fx(0.52 + 0.22 * a.cos()), 0.55 + 0.2 * a.sin())
            }).collect();
            line(&pts);
            line(&[(fx(0.52), 0.75), (fx(0.3), 0.75)]);
            line(&[(fx(0.4), 0.24), (fx(0.28), 0.35), (fx(0.4), 0.46)]);
            line(&[(fx(0.28), 0.35), (fx(0.52), 0.35)]);
        }
        Icon::Symmetry => {
            p.add(Shape::dashed_line(&[q(0.5, 0.15), q(0.5, 0.85)], st, w * 1.6, w * 1.4));
            closed(&[(0.4, 0.3), (0.15, 0.5), (0.4, 0.7)]);
            fill(&[(0.6, 0.3), (0.85, 0.5), (0.6, 0.7)]);
        }
        Icon::Eye => {
            arc(0.5, 0.85, 0.48, -PI * 0.78, -PI * 0.22);
            arc(0.5, 0.15, 0.48, PI * 0.22, PI * 0.78);
            dot(0.5, 0.5, 0.1);
        }
        Icon::Sliders => {
            for (x, k) in [(0.3, 0.38), (0.5, 0.65), (0.7, 0.3)] {
                line(&[(x, 0.18), (x, 0.82)]);
                p.circle(q(x, k), 0.08 * s, Color32::from_rgb(28, 29, 34), st);
            }
        }
        Icon::Sculpt | Icon::Draw => {
            // a blob with a raised stroke on it
            arc(0.5, 0.95, 0.42, -PI * 0.92, -PI * 0.08);
            line(&[(0.1, 0.82), (0.9, 0.82)]);
            if icon == Icon::Sculpt {
                line(&[(0.62, 0.12), (0.84, 0.34), (0.56, 0.62), (0.4, 0.62), (0.4, 0.46), (0.62, 0.12)]);
            } else {
                arc(0.5, 0.62, 0.14, -PI, 0.0);
            }
        }
        Icon::Retopo | Icon::Build => {
            let pts = [(0.18, 0.2), (0.5, 0.15), (0.82, 0.2), (0.15, 0.5), (0.5, 0.5), (0.85, 0.5), (0.18, 0.8), (0.5, 0.85), (0.82, 0.8)];
            for r in 0..3 {
                line(&[pts[r * 3], pts[r * 3 + 1], pts[r * 3 + 2]]);
                line(&[pts[r], pts[r + 3], pts[r + 6]]);
            }
            if icon == Icon::Build {
                for pt in pts {
                    dot(pt.0, pt.1, 0.05);
                }
            }
        }
        Icon::Unwrap => {
            closed(&[(0.12, 0.3), (0.42, 0.18), (0.42, 0.72), (0.12, 0.84)]);
            closed(&[(0.58, 0.18), (0.88, 0.3), (0.88, 0.84), (0.58, 0.72)]);
            p.add(Shape::dashed_line(&[q(0.5, 0.1), q(0.5, 0.9)], st, w * 1.4, w * 1.4));
        }
        Icon::Bake => {
            line(&[(0.5, 0.12), (0.7, 0.42), (0.72, 0.62), (0.62, 0.8), (0.5, 0.86), (0.38, 0.8), (0.28, 0.62), (0.32, 0.46), (0.42, 0.56), (0.42, 0.36), (0.5, 0.12)]);
            line(&[(0.5, 0.86), (0.44, 0.7), (0.5, 0.58), (0.58, 0.72), (0.5, 0.86)]);
        }
        Icon::Paint | Icon::Brush => {
            line(&[(0.82, 0.12), (0.5, 0.52)]);
            line(&[(0.88, 0.18), (0.56, 0.58)]);
            line(&[(0.82, 0.12), (0.88, 0.18)]);
            fill(&[(0.48, 0.5), (0.6, 0.62), (0.5, 0.76), (0.3, 0.86), (0.14, 0.86), (0.22, 0.72), (0.32, 0.56)]);
        }
        Icon::Orbit => {
            // a globe with an orbit around it
            ring(0.5, 0.5, 0.2);
            p.add(Shape::ellipse_stroke(q(0.5, 0.5), Vec2::new(0.4 * s, 0.14 * s), st));
            dot(0.86, 0.42, 0.055);
        }
        Icon::Select => {
            p.add(Shape::dashed_line(&[q(0.15, 0.15), q(0.75, 0.15), q(0.75, 0.45)], st, w * 1.6, w * 1.4));
            p.add(Shape::dashed_line(&[q(0.15, 0.15), q(0.15, 0.75), q(0.45, 0.75)], st, w * 1.6, w * 1.4));
            fill(&[(0.5, 0.5), (0.88, 0.66), (0.72, 0.72), (0.66, 0.88)]);
        }
        Icon::Clay => {
            arc(0.5, 0.95, 0.42, -PI * 0.92, -PI * 0.08);
            line(&[(0.1, 0.82), (0.9, 0.82)]);
            fill(&[(0.3, 0.58), (0.7, 0.58), (0.66, 0.66), (0.34, 0.66)]);
        }
        Icon::Inflate => {
            ring(0.5, 0.5, 0.17);
            for k in 0..4 {
                let a = PI * 0.25 + PI * 0.5 * k as f32;
                arrow(0.5 + 0.24 * a.cos(), 0.5 + 0.24 * a.sin(), 0.5 + 0.42 * a.cos(), 0.5 + 0.42 * a.sin());
            }
        }
        Icon::Smooth => {
            let pts: Vec<(f32, f32)> = (0..=24).map(|i| {
                let x = i as f32 / 24.0;
                (0.12 + x * 0.76, 0.45 + 0.14 * (x * PI * 3.0).sin() * (1.0 - x))
            }).collect();
            line(&pts);
            line(&[(0.12, 0.72), (0.88, 0.72)]);
        }
        Icon::Grab | Icon::Move => {
            arrow(0.5, 0.5, 0.5, 0.12);
            arrow(0.5, 0.5, 0.5, 0.88);
            arrow(0.5, 0.5, 0.12, 0.5);
            arrow(0.5, 0.5, 0.88, 0.5);
            if icon == Icon::Grab {
                dot(0.5, 0.5, 0.11);
            }
        }
        Icon::Flatten => {
            line(&[(0.12, 0.72), (0.88, 0.72)]);
            arrow(0.3, 0.2, 0.3, 0.56);
            arrow(0.7, 0.2, 0.7, 0.56);
        }
        Icon::Pinch => {
            arrow(0.1, 0.5, 0.38, 0.5);
            arrow(0.9, 0.5, 0.62, 0.5);
            line(&[(0.5, 0.2), (0.5, 0.8)]);
        }
        Icon::Crease => {
            line(&[(0.1, 0.35), (0.38, 0.35), (0.5, 0.75), (0.62, 0.35), (0.9, 0.35)]);
        }
        Icon::Layer => {
            closed(&[(0.12, 0.62), (0.5, 0.78), (0.88, 0.62), (0.5, 0.46)]);
            closed(&[(0.12, 0.42), (0.5, 0.58), (0.88, 0.42), (0.5, 0.26)]);
        }
        Icon::Mask => {
            ring(0.5, 0.5, 0.32);
            let pts: Vec<Pos2> = (0..=16).map(|i| {
                let a = -PI * 0.5 + PI * i as f32 / 16.0;
                q(0.5 + 0.32 * a.cos(), 0.5 + 0.32 * a.sin())
            }).collect();
            p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
        }
        Icon::Hook => {
            line(&[(0.12, 0.84), (0.88, 0.84)]);
            let pts: Vec<(f32, f32)> = (0..=16).map(|i| {
                let t = i as f32 / 16.0;
                (0.3 + 0.35 * t + 0.12 * (t * PI * 2.0).sin(), 0.84 - 0.68 * t)
            }).collect();
            line(&pts);
            dot(0.65, 0.16, 0.06);
        }
        Icon::Nudge => {
            line(&[(0.1, 0.72), (0.9, 0.72)]);
            arrow(0.2, 0.48, 0.8, 0.48);
            arc(0.35, 0.72, 0.15, -PI, 0.0);
        }
        Icon::Twist => {
            let pts: Vec<(f32, f32)> = (0..=40).map(|i| {
                let t = i as f32 / 40.0;
                let a = t * PI * 3.2;
                (0.5 + 0.36 * t * a.cos(), 0.5 + 0.36 * t * a.sin())
            }).collect();
            line(&pts);
        }
        Icon::Pencil => {
            closed(&[(0.72, 0.14), (0.86, 0.28), (0.36, 0.78), (0.18, 0.82), (0.22, 0.64)]);
            line(&[(0.62, 0.24), (0.76, 0.38)]);
        }
        Icon::Tube => {
            for x in [0.3, 0.5, 0.7] {
                arc(x, 0.5, 0.3, -PI * 0.5, PI * 0.5);
            }
            line(&[(0.2, 0.2), (0.82, 0.2)]);
            line(&[(0.2, 0.8), (0.82, 0.8)]);
            p.add(Shape::ellipse_stroke(q(0.2, 0.5), Vec2::new(0.08 * s, 0.3 * s), st));
        }
        Icon::Extend => {
            closed(&[(0.12, 0.25), (0.46, 0.25), (0.46, 0.75), (0.12, 0.75)]);
            p.add(Shape::dashed_line(&[q(0.46, 0.25), q(0.86, 0.25), q(0.86, 0.75), q(0.46, 0.75)], st, w * 1.4, w * 1.4));
            arrow(0.54, 0.5, 0.8, 0.5);
        }
        Icon::Loop => {
            closed(&[(0.15, 0.2), (0.85, 0.2), (0.85, 0.8), (0.15, 0.8)]);
            line(&[(0.15, 0.5), (0.85, 0.5)]);
            line(&[(0.5, 0.2), (0.5, 0.8)]);
        }
        Icon::Knife => {
            fill(&[(0.18, 0.84), (0.7, 0.24), (0.84, 0.18), (0.8, 0.32), (0.3, 0.88)]);
            p.add(Shape::dashed_line(&[q(0.08, 0.6), q(0.6, 0.94)], Stroke::new(w * 0.8, c), w * 1.2, w * 1.2));
        }
        Icon::Relax => {
            for (x, y) in [(0.25, 0.3), (0.5, 0.25), (0.75, 0.3), (0.3, 0.55), (0.5, 0.52), (0.7, 0.55), (0.35, 0.78), (0.65, 0.78)] {
                dot(x, y, 0.055);
            }
            ring(0.5, 0.52, 0.4);
        }
        Icon::Delete => {
            line(&[(0.25, 0.25), (0.75, 0.75)]);
            line(&[(0.75, 0.25), (0.25, 0.75)]);
        }
        Icon::Seam => {
            p.add(Shape::dashed_line(&[q(0.1, 0.8), q(0.9, 0.2)], st, w * 1.6, w * 1.3));
            ring(0.28, 0.28, 0.1);
            ring(0.72, 0.72, 0.1);
        }
        Icon::Island => {
            closed(&[(0.12, 0.18), (0.48, 0.18), (0.48, 0.52), (0.12, 0.52)]);
            closed(&[(0.56, 0.42), (0.88, 0.5), (0.8, 0.86), (0.5, 0.78)]);
        }
        Icon::Erase => {
            closed(&[(0.18, 0.62), (0.56, 0.22), (0.84, 0.48), (0.48, 0.86), (0.36, 0.86)]);
            line(&[(0.34, 0.45), (0.62, 0.72)]);
            line(&[(0.5, 0.86), (0.9, 0.86)]);
        }
        Icon::Picker => {
            line(&[(0.2, 0.84), (0.6, 0.44)]);
            closed(&[(0.52, 0.36), (0.68, 0.52), (0.84, 0.36), (0.68, 0.2)]);
            dot(0.2, 0.84, 0.06);
        }
        Icon::Plus => {
            line(&[(0.5, 0.2), (0.5, 0.8)]);
            line(&[(0.2, 0.5), (0.8, 0.5)]);
        }
        Icon::Trash => {
            closed(&[(0.25, 0.3), (0.75, 0.3), (0.7, 0.86), (0.3, 0.86)]);
            line(&[(0.18, 0.3), (0.82, 0.3)]);
            line(&[(0.4, 0.3), (0.42, 0.18), (0.58, 0.18), (0.6, 0.3)]);
        }
        Icon::Up => {
            line(&[(0.25, 0.62), (0.5, 0.36), (0.75, 0.62)]);
        }
        Icon::Down => {
            line(&[(0.25, 0.38), (0.5, 0.64), (0.75, 0.38)]);
        }
        Icon::Duplicate => {
            closed(&[(0.18, 0.32), (0.62, 0.32), (0.62, 0.82), (0.18, 0.82)]);
            line(&[(0.38, 0.32), (0.38, 0.16), (0.82, 0.16), (0.82, 0.66), (0.62, 0.66)]);
        }
        Icon::Import | Icon::Export => {
            line(&[(0.18, 0.62), (0.18, 0.84), (0.82, 0.84), (0.82, 0.62)]);
            if icon == Icon::Import {
                arrow(0.5, 0.12, 0.5, 0.66);
            } else {
                arrow(0.5, 0.66, 0.5, 0.12);
            }
        }
        Icon::Frame => {
            for (x, y, dx, dy) in [(0.15, 0.15, 1.0, 1.0), (0.85, 0.15, -1.0, 1.0), (0.15, 0.85, 1.0, -1.0), (0.85, 0.85, -1.0, -1.0)] {
                line(&[(x + 0.2 * dx, y), (x, y), (x, y + 0.2 * dy)]);
            }
            dot(0.5, 0.5, 0.08);
        }
        Icon::Touch => {
            ring(0.5, 0.36, 0.14);
            line(&[(0.5, 0.36), (0.5, 0.86)]);
            arc(0.5, 0.36, 0.28, -PI * 0.95, -PI * 0.05);
        }
    }
}
