//! The 2D Map as a standalone SVG, drawn in Rust with no browser: for docs,
//! printing and PR images (E4.4). It draws the same layout as the viewer,
//! in the same colours (`viewer/src/palette.ts`), and can mark parts as
//! added, removed or changed.

use rosetta_ir::Graph;
use rosetta_layout::{Archetype, Layout, Placed, RegionKind, Slot};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

/// A change mark on a part, for before/after images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub theme: Theme,
    /// Marks by part ID.
    pub marks: BTreeMap<String, Mark>,
    /// Drawn at the top left.
    pub title: Option<String>,
    /// Pixels per lot; default 22.
    pub scale: Option<f64>,
    /// Draw request and data connections (dashed when inferred).
    pub edges: bool,
}

pub(crate) struct Colors {
    pub bg: &'static str,
    pub surface: &'static str,
    pub fg: &'static str,
    pub muted: &'static str,
    pub region: &'static str,
    pub region_stroke: &'static str,
    pub edge: &'static str,
    pub added: &'static str,
    pub removed: &'static str,
    pub changed: &'static str,
    pub arch: [&'static str; 9],
}

// Kept equal to viewer/src/palette.ts; a test checks.
pub(crate) const LIGHT: Colors = Colors {
    bg: "#e6d9bd",
    surface: "#efe5cd",
    fg: "#1c1e45",
    muted: "#4a4766",
    region: "#dfd0ae",
    region_stroke: "#55527a",
    edge: "#1c1e45",
    added: "#1a7f37",
    removed: "#cf222e",
    changed: "#9a6700",
    arch: [
        "#8a5a00", "#2b3a8c", "#1d6b63", "#9a3b6e", "#2f6b3a", "#6e5a1e", "#5d554a", "#a33a1c",
        "#2a2a3a",
    ],
};

pub(crate) const DARK: Colors = Colors {
    bg: "#121430",
    surface: "#1a1d40",
    fg: "#ece2c8",
    muted: "#b9b09a",
    region: "#20244c",
    region_stroke: "#8f8aa8",
    edge: "#d9cfb5",
    added: "#3fb950",
    removed: "#f85149",
    changed: "#d29922",
    arch: [
        "#e3b04a", "#8fa2ff", "#63cfc2", "#e795c4", "#7fd08c", "#d8c56a", "#b5ad9f", "#f08e68",
        "#d8d3e6",
    ],
};

fn arch_index(a: Archetype) -> usize {
    match a {
        Archetype::Interface => 0,
        Archetype::Compute => 1,
        Archetype::Function => 2,
        Archetype::Stream => 3,
        Archetype::Store => 4,
        Archetype::Blob => 5,
        Archetype::Library => 6,
        Archetype::External => 7,
        Archetype::Gate => 8,
    }
}

/// Glyphs in a unit box, as in the viewer.
fn glyph(a: Archetype) -> &'static str {
    match a {
        Archetype::Interface => "M.12 .2h.76v.6h-.76z M.12 .36h.76",
        Archetype::Compute => "M.15 .14h.7v.3h-.7z M.15 .56h.7v.3h-.7z M.27 .29h.01 M.27 .71h.01",
        Archetype::Function => "M.22 .16h.2l.38 .7 M.5 .44l-.26 .42",
        Archetype::Stream => {
            "M.1 .32h.62 M.58 .18l.14 .14-.14 .14 M.28 .68h.62 M.42 .54l-.14 .14.14 .14"
        }
        Archetype::Store => "M.2 .26a.3 .1 0 1 0 .6 0a.3 .1 0 1 0-.6 0v.48a.3 .1 0 0 0 .6 0v-.48",
        Archetype::Blob => "M.18 .24h.64l-.08 .62h-.48z M.18 .24l.06 .1h.52l.06-.1",
        Archetype::Library => {
            "M.2 .3l.3-.15.3 .15v.4l-.3 .15-.3-.15z M.2 .3l.3 .15.3-.15 M.5 .45v.4"
        }
        Archetype::External => {
            "M.26 .72h.48a.16 .16 0 0 0 0-.32a.2 .2 0 0 0-.38-.06a.16 .16 0 0 0-.1 .38z"
        }
        Archetype::Gate => "M.5 .18a.12 .12 0 1 0 .001 0z M.28 .86v-.22a.22 .22 0 0 1 .44 0v.22",
    }
}

/// Escape text for SVG.
pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Label lines for a card: one line, or two on tall cards, broken after a
/// separator where possible. Kept equal to `labelLines` in the viewer.
pub fn label_lines(text: &str, room: f64, tall: bool) -> Vec<String> {
    let max = ((room / 0.18).floor() as usize).max(1);
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max || !tall {
        return vec![fit(text, room)];
    }
    // Break after a separator; a single long word is truncated instead.
    // A separator just past the line also works: it is dropped.
    let Some(i) = chars[..=max]
        .iter()
        .rposition(|c| matches!(c, '-' | '_' | ' ' | '.' | '/'))
        .filter(|&i| i >= max / 3)
    else {
        return vec![fit(text, room)];
    };
    let first: String = chars[..(i + 1).min(max)]
        .iter()
        .collect::<String>()
        .trim_end()
        .to_string();
    let rest: String = chars[i + 1..]
        .iter()
        .collect::<String>()
        .trim_start()
        .to_string();
    vec![first, fit(&rest, room)]
}

fn fit(text: &str, room: f64) -> String {
    let max = ((room / 0.18).floor() as usize).max(1);
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max.saturating_sub(1).max(1)).collect();
        format!("{cut}…")
    }
}

/// Draw a given layout (real units): each part as its outline seen from
/// the side, scaled to fit. Nothing is on a lot, so there are no cards.
fn given_svg(layout: &Layout, graph: &Graph, opts: &Options, c: &Colors) -> String {
    let names: BTreeMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.name.as_str()))
        .collect();
    let b = layout.bounds;
    // Fit the longer side to 36 units, the size of a mid-sized map.
    let k = 36.0 / f64::from(b.w.max(b.h).max(1));
    let scale = opts.scale.unwrap_or(22.0);
    let margin = 2.0;
    let top = if opts.title.is_some() { 2.0 } else { 0.0 };
    let title_w = opts
        .title
        .as_ref()
        .map_or(0.0, |t| t.chars().count() as f64 * 0.5);
    let w = (f64::from(b.w) * k + 2.0 * margin).max(title_w + 2.0 * margin);
    let h = f64::from(b.h) * k + 2.0 * margin + top + 1.5;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {w} {h}" font-family="Inter, Helvetica, Arial, sans-serif">"#,
        pw = (w * scale).round(),
        ph = (h * scale).round(),
    );
    let _ = write!(s, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, c.bg);
    if let Some(t) = &opts.title {
        let _ = write!(
            s,
            r#"<text x="{margin}" y="{y}" font-size="0.8" font-weight="600" fill="{}">{}</text>"#,
            c.fg,
            esc(t),
            y = margin + 0.4,
        );
    }
    let at = |r: &rosetta_layout::Rect| {
        (
            margin + f64::from(r.x - b.x) * k,
            margin + top + 1.0 + f64::from(r.y - b.y) * k,
            f64::from(r.w) * k,
            f64::from(r.h) * k,
        )
    };
    // Roots first, then the largest parts, so small ones stay on top.
    let mut order: Vec<&Placed> = layout.parts.iter().collect();
    order.sort_by_key(|p| {
        (
            p.slot == Slot::Inside,
            // Joints are marks on the links, so they are drawn last.
            p.kind.as_str() == "joint",
            std::cmp::Reverse(p.rect.area()),
            p.id.clone(),
        )
    });
    for p in order {
        let (x, y, pw, ph) = at(&p.rect);
        let col = c.arch[arch_index(p.archetype)];
        let name = names.get(p.id.as_str()).copied().unwrap_or(p.id.as_str());
        let _ = write!(
            s,
            "<g><title>{}</title>",
            esc(&format!("{name} ({})", p.id))
        );
        if p.slot != Slot::Inside {
            // A root is the frame around its parts.
            let _ = write!(
                s,
                r#"<rect x="{x}" y="{y}" width="{pw}" height="{ph}" rx="0.3" fill="{}" stroke="{}" stroke-width="0.04"/><text x="{x}" y="{}" font-size="0.42" font-weight="600" fill="{}">{}</text>"#,
                c.region,
                c.region_stroke,
                y - 0.3,
                c.fg,
                esc(name)
            );
        } else if p.archetype == Archetype::Function {
            // A joint: a mark where two links meet.
            let _ = write!(
                s,
                r#"<circle cx="{}" cy="{}" r="0.28" fill="{}" stroke="{col}" stroke-width="0.08"/>"#,
                x + pw / 2.0,
                y + ph / 2.0,
                c.surface
            );
        } else {
            if p.outline.len() >= 3 {
                // The part's true outline: a tilted link looks tilted.
                let pts: Vec<String> = p
                    .outline
                    .iter()
                    .map(|q| {
                        format!(
                            "{},{}",
                            margin + f64::from(q[0] - b.x) * k,
                            margin + top + 1.0 + f64::from(q[1] - b.y) * k
                        )
                    })
                    .collect();
                // A bone is a schematic, so its edge is dashed.
                let dash = if p.bones.is_empty() {
                    ""
                } else {
                    r#" stroke-dasharray="0.25 0.18""#
                };
                let _ = write!(
                    s,
                    r#"<polygon points="{}" fill="{}" stroke="{col}" stroke-width="0.07" stroke-linejoin="round"{dash}/>"#,
                    pts.join(" "),
                    c.surface
                );
            } else {
                let _ = write!(
                    s,
                    r#"<rect x="{x}" y="{y}" width="{pw}" height="{ph}" rx="0.08" fill="{}" stroke="{col}" stroke-width="0.07"/>"#,
                    c.surface
                );
            }
            if pw >= 3.0 && ph >= 0.6 {
                let _ = write!(
                    s,
                    r#"<text x="{}" y="{}" font-size="0.34" text-anchor="middle" fill="{}">{}</text>"#,
                    x + pw / 2.0,
                    y + ph / 2.0 + 0.12,
                    c.fg,
                    esc(&fit(name, pw - 0.3))
                );
            }
        }
        s.push_str("</g>");
    }
    // A scale bar, since the drawing is in real units.
    if let Some(unit) = &layout.unit {
        let len = [1000, 500, 200, 100, 50, 20, 10]
            .into_iter()
            .find(|l| f64::from(*l) * k <= 8.0)
            .unwrap_or(10);
        let (x, y) = (margin, h - 0.9);
        let _ = write!(
            s,
            r#"<path d="M{x} {y}h{}" stroke="{}" stroke-width="0.06"/><text x="{}" y="{}" font-size="0.34" fill="{}">{len} {}</text>"#,
            f64::from(len) * k,
            c.fg,
            x + f64::from(len) * k + 0.3,
            y + 0.12,
            c.fg,
            esc(unit)
        );
    }
    s.push_str("</svg>\n");
    s
}

/// Draw a layout. Part names come from the graph.
pub fn map_svg(layout: &Layout, graph: &Graph, opts: &Options) -> String {
    let c = match opts.theme {
        Theme::Light => &LIGHT,
        Theme::Dark => &DARK,
    };
    if layout.unit.is_some() {
        return given_svg(layout, graph, opts, c);
    }
    let names: BTreeMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.name.as_str()))
        .collect();
    let scale = opts.scale.unwrap_or(22.0);
    let margin = 2.0;
    let top = if opts.title.is_some() { 2.0 } else { 0.0 };
    let b = layout.bounds;
    // Wide enough for the title and the legend as well as the map.
    let title_w = opts
        .title
        .as_ref()
        .map_or(0.0, |t| t.chars().count() as f64 * 0.5);
    let legend_w = if opts.marks.is_empty() { 0.0 } else { 12.0 };
    let w = (f64::from(b.w) + 2.0 * margin)
        .max(title_w + 2.0 * margin)
        .max(legend_w + 2.0 * margin);
    let h = f64::from(b.h) + 2.0 * margin + top + 1.0;
    let ox = margin - f64::from(b.x);
    let oy = margin + top + 1.0 - f64::from(b.y);
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {w} {h}" font-family="Inter, Helvetica, Arial, sans-serif">"#,
        pw = (w * scale).round(),
        ph = (h * scale).round(),
    );
    let _ = write!(s, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, c.bg);
    if let Some(t) = &opts.title {
        let _ = write!(
            s,
            r#"<text x="{margin}" y="{y}" font-size="0.8" font-weight="600" fill="{}">{}</text>"#,
            c.fg,
            esc(t),
            y = margin + 0.4,
        );
    }
    let _ = write!(s, r#"<g transform="translate({ox} {oy})">"#);
    for r in &layout.regions {
        let nested = matches!(r.kind, RegionKind::Account | RegionKind::Region);
        let (fill, dash, pad) = match r.kind {
            RegionKind::Docks | RegionKind::Gates => {
                ("none", r#" stroke-dasharray="0.2 0.15""#, 0.2)
            }
            RegionKind::Provider | RegionKind::Account => ("none", "", 0.0),
            _ => (c.region, "", 0.0),
        };
        let _ = write!(
            s,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="0.3" fill="{fill}" stroke="{}" stroke-width="0.04"{dash}/>"#,
            f64::from(r.rect.x) - pad,
            f64::from(r.rect.y) - pad,
            f64::from(r.rect.w) + 2.0 * pad,
            f64::from(r.rect.h) + 2.0 * pad,
            c.region_stroke
        );
        let (lx, ly) = if nested {
            (f64::from(r.rect.x) + 0.25, f64::from(r.rect.y) + 0.55)
        } else {
            (f64::from(r.rect.x), f64::from(r.rect.y) - 0.3 - pad)
        };
        let _ = write!(
            s,
            r#"<text x="{lx}" y="{ly}" font-size="0.42" font-weight="600" fill="{}">{}</text>"#,
            c.fg,
            esc(&r.label)
        );
    }
    // Past this many parts, part names are too small to read at this scale
    // (as on the Map zoomed out); regions keep their labels.
    let labels = layout.parts.len() <= LABEL_LIMIT;
    // A part with parts inside it is drawn first, so they sit on top.
    let open: std::collections::BTreeSet<&str> = layout
        .parts
        .iter()
        .filter(|p| p.slot == Slot::Inside)
        .map(|p| p.region.as_str())
        .collect();
    let by_id: BTreeMap<&str, &Placed> = layout.parts.iter().map(|p| (p.id.as_str(), p)).collect();
    let depth = |p: &Placed| {
        let (mut d, mut at) = (0, p);
        while at.slot == Slot::Inside && d < 40 {
            d += 1;
            match by_id.get(at.region.as_str()) {
                Some(up) => at = up,
                None => break,
            }
        }
        d
    };
    let mut order: Vec<&Placed> = layout.parts.iter().collect();
    order.sort_by_key(|p| depth(p));
    for p in order {
        part(
            &mut s,
            p,
            names.get(p.id.as_str()).copied(),
            labels,
            c,
            opts.marks.get(p.id.as_str()),
            open.contains(p.id.as_str()),
        );
    }
    if opts.edges {
        edges(&mut s, layout, graph, c);
    }
    s.push_str("</g>");
    if !opts.marks.is_empty() {
        legend(&mut s, c, margin, h - 0.6);
    }
    s.push_str("</svg>\n");
    s
}

/// Most parts drawn with their names.
pub const LABEL_LIMIT: usize = 600;

fn part(
    s: &mut String,
    p: &Placed,
    name: Option<&str>,
    labels: bool,
    c: &Colors,
    mark: Option<&Mark>,
    // Has parts inside it: the glyph and name keep to the top border.
    open: bool,
) {
    let (x, y, w, h) = (
        f64::from(p.rect.x),
        f64::from(p.rect.y),
        f64::from(p.rect.w),
        f64::from(p.rect.h),
    );
    let col = c.arch[arch_index(p.archetype)];
    let inset = 0.08;
    let name = name.unwrap_or(p.id.as_str());
    let _ = write!(
        s,
        r#"<g><title>{}</title><rect x="{}" y="{}" width="{}" height="{}" rx="0.18" fill="{}" stroke="{col}" stroke-width="0.05"/><rect x="{}" y="{}" width="0.12" height="{}" fill="{col}"/>"#,
        esc(&format!("{name} ({})", p.id)),
        x + inset,
        y + inset,
        w - 2.0 * inset,
        h - 2.0 * inset,
        c.surface,
        x + inset,
        y + inset,
        h - 2.0 * inset,
    );
    let gs = if open {
        0.5
    } else if h >= 2.0 {
        0.7
    } else {
        0.55
    };
    let gx = x + 0.28;
    let gy = y + if open || h >= 2.0 {
        0.25
    } else {
        (h - gs) / 2.0
    };
    let _ = write!(
        s,
        r#"<path d="{}" transform="translate({gx} {gy}) scale({gs})" fill="none" stroke="{col}" stroke-width="0.09" stroke-linecap="round" stroke-linejoin="round"/>"#,
        glyph(p.archetype)
    );
    if labels && w >= 2.0 {
        let beside = h < 2.0 || open;
        let tx = if beside { gx + gs + 0.12 } else { x + 0.3 };
        let room = if beside { x + w - tx - 0.1 } else { w - 0.5 };
        let lines = label_lines(name, room, !beside);
        let last = if open {
            y + 0.63
        } else if beside {
            y + h / 2.0 + 0.13
        } else {
            y + h - 0.35
        };
        for (i, line) in lines.iter().enumerate() {
            let ty = last - (lines.len() - 1 - i) as f64 * 0.4;
            let _ = write!(
                s,
                r#"<text x="{tx}" y="{ty}" font-size="0.34" fill="{}">{}</text>"#,
                c.fg,
                esc(line)
            );
        }
    }
    if let Some(m) = mark {
        let (col, sym, dash) = match m {
            Mark::Added => (c.added, "+", ""),
            Mark::Removed => (c.removed, "−", r#" stroke-dasharray="0.25 0.15""#),
            Mark::Changed => (c.changed, "~", ""),
        };
        let _ = write!(
            s,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="0.24" fill="none" stroke="{col}" stroke-width="0.16"{dash}/><circle cx="{}" cy="{}" r="0.3" fill="{col}"/><text x="{}" y="{}" font-size="0.42" font-weight="700" text-anchor="middle" fill="{}">{sym}</text>"#,
            x - 0.02,
            y - 0.02,
            w + 0.04,
            h + 0.04,
            x + w - 0.1,
            y + 0.1,
            x + w - 0.1,
            y + 0.25,
            c.surface,
        );
    }
    s.push_str("</g>");
}

fn edges(s: &mut String, layout: &Layout, graph: &Graph, c: &Colors) {
    use rosetta_ir::EdgeKind as K;
    let at: BTreeMap<&str, &Placed> = layout.parts.iter().map(|p| (p.id.as_str(), p)).collect();
    let center = |p: &Placed| {
        (
            f64::from(p.rect.x) + f64::from(p.rect.w) / 2.0,
            f64::from(p.rect.y) + f64::from(p.rect.h) / 2.0,
        )
    };
    let _ = write!(
        s,
        r#"<defs><marker id="a" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="{}"/></marker></defs>"#,
        c.edge
    );
    for e in &graph.edges {
        if !matches!(
            e.kind,
            K::Calls | K::Publishes | K::Consumes | K::Reads | K::Writes
        ) {
            continue;
        }
        let (Some(a), Some(b)) = (at.get(e.from.as_str()), at.get(e.to.as_str())) else {
            continue;
        };
        let ((x1, y1), (x2, y2)) = (center(a), center(b));
        let dash = if e.is_inferred() {
            r#" stroke-dasharray="0.18 0.12""#
        } else {
            ""
        };
        let _ = write!(
            s,
            r#"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{}" stroke-width="0.05" opacity="0.7" marker-end="url(#a)"{dash}/>"#,
            c.edge
        );
    }
}

fn legend(s: &mut String, c: &Colors, x: f64, y: f64) {
    let mut cx = x;
    for (col, label) in [
        (c.added, "+ added"),
        (c.removed, "− removed"),
        (c.changed, "~ changed"),
    ] {
        let _ = write!(
            s,
            r#"<rect x="{cx}" y="{}" width="0.5" height="0.5" rx="0.1" fill="none" stroke="{col}" stroke-width="0.12"/><text x="{}" y="{}" font-size="0.4" fill="{}">{label}</text>"#,
            y - 0.4,
            cx + 0.7,
            y,
            c.muted
        );
        cx += 4.0;
    }
}

/// Rasterise an SVG to PNG at its own size, with the system's fonts.
pub fn to_png(svg: &str) -> Result<Vec<u8>, String> {
    // Loading system fonts is most of the cost; do it once per process.
    static FONTS: std::sync::OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> =
        std::sync::OnceLock::new();
    let opt = resvg::usvg::Options {
        fontdb: FONTS
            .get_or_init(|| {
                let mut db = resvg::usvg::fontdb::Database::new();
                db.load_system_fonts();
                std::sync::Arc::new(db)
            })
            .clone(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height())
        .ok_or_else(|| "image too large".to_string())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::default(),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Rust palette matches the viewer's.
    #[test]
    fn palette_matches_the_viewer() {
        let ts = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../viewer/src/palette.ts"),
        )
        .unwrap();
        let (light, dark) = ts.split_once("dark: {").unwrap();
        for (theme, src) in [(&LIGHT, light), (&DARK, dark)] {
            for col in theme.arch.iter().chain([
                &theme.bg,
                &theme.surface,
                &theme.fg,
                &theme.region,
                &theme.region_stroke,
                &theme.edge,
            ]) {
                assert!(
                    src.contains(&format!("\"{col}\"")),
                    "{col} not in palette.ts"
                );
            }
        }
    }

    #[test]
    fn long_names_wrap_on_tall_cards() {
        assert_eq!(label_lines("checkout", 1.5, true), vec!["checkout"]);
        assert_eq!(
            label_lines("checkout-service", 1.5, true),
            vec!["checkout", "service"]
        );
        assert_eq!(
            label_lines("checkout-service", 1.5, false),
            vec!["checkou…"]
        );
        assert_eq!(
            label_lines("abcdefghijklmnopqrstuvwxyz", 1.5, true),
            vec!["abcdefg…"]
        );
        assert_eq!(
            label_lines("payments-reconciliation-worker", 1.5, true),
            vec!["payments", "reconci…"]
        );
    }

    #[test]
    fn draws_parts_and_marks() {
        use rosetta_ir::{Id, Kind, Node};
        let mut g = Graph::default();
        let mut n = Node::new(Id::parse("svc:api").unwrap(), Kind::Service, "API <x>");
        n.domain = Some("shop".into());
        g.nodes.push(n);
        let l = rosetta_layout::logical(&g, &Default::default(), None);
        let mut o = Options {
            title: Some("Shop".into()),
            ..Default::default()
        };
        o.marks.insert("svc:api".into(), Mark::Added);
        let svg = map_svg(&l, &g, &o);
        assert!(svg.contains("API &lt;x&gt;"));
        assert!(svg.contains(LIGHT.added));
        let png = to_png(&svg).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
}
