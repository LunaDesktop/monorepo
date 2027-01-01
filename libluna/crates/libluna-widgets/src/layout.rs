//! `layout` — two-pass layout (`measure` → `allocate`) in the retained model.
//!
//! Instead of manually computing rectangles (as in `luna-demo`), the application builds a **tree**
//! of [`Node`]s (stacks, insets, leaves), and the engine:
//!
//! 1. **measures** them ([`Node::measure`]) against [`Constraints`] (min/max) — how much space
//!    the subtree wants (text is measured with the real font via [`LayoutCtx::text`]),
//! 2. **allocates** ([`Node::allocate`]) within the given rect — children share the space,
//!    [`Node::Expanded`]/[`Node::Spacer`] absorb the excess along the stack axis.
//!
//! [`Node::allocate`] writes the **leaf** rects in DFS order; the application maps them to
//! specific widgets (the same as before: `paint` takes a rect).
//!
//! ```
//! use libluna_core::{Rect, Size, Insets, Theme};
//! use libluna_render::TextEngine;
//! use libluna_widgets::layout::{Layout, LayoutCtx, Node};
//!
//! let theme = Theme::light();
//! let text = TextEngine::system();
//! let ctx = LayoutCtx { theme: &theme, text: &text };
//! let tree = Node::padding(
//!     Insets::splat(12.0),
//!     Node::vbox(vec![
//!         Node::fixed(0.0, 40.0),
//!         Node::spacer(),
//!         Node::fixed(0.0, 32.0),
//!     ])
//!     .gap(8.0),
//! );
//! let rects = Layout::new(tree).fit(Rect::from_size(Size::new(320.0, 240.0)), &ctx);
//! assert_eq!(rects.len(), 3);
//! ```

use libluna_core::style::FontStyle;
use libluna_core::{Insets, Rect, Size, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;

/// Measurement constraints: allowed size range (min/max).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraints {
    pub min: Size,
    pub max: Size,
}

impl Constraints {
    /// Loose: zero minimum, given maximum (typical for a stack child).
    pub const fn loose(max: Size) -> Self {
        Self {
            min: Size::ZERO,
            max,
        }
    }

    /// Tight: forced dimension (`min == max`).
    pub const fn tight(size: Size) -> Self {
        Self {
            min: size,
            max: size,
        }
    }

    /// Unbounded (maximum = infinity).
    pub fn unconstrained() -> Self {
        Self {
            min: Size::ZERO,
            max: Size::new(f64::INFINITY, f64::INFINITY),
        }
    }

    /// Shrinks the bounds by margins (e.g. for a [`Node::Padding`] child).
    pub fn deflate(&self, insets: Insets) -> Constraints {
        Constraints {
            min: Size::new(
                (self.min.width - insets.horizontal()).max(0.0),
                (self.min.height - insets.vertical()).max(0.0),
            ),
            max: Size::new(
                (self.max.width - insets.horizontal()).max(0.0),
                (self.max.height - insets.vertical()).max(0.0),
            ),
        }
    }

    /// Clamps the size to the allowed range.
    pub fn constrain(&self, size: Size) -> Size {
        Size::new(
            size.width.clamp(self.min.width, self.max.width),
            size.height.clamp(self.min.height, self.max.height),
        )
    }
}

/// Layout context: theme (spacing) and text engine (string measurement).
pub struct LayoutCtx<'a> {
    pub theme: &'a Theme,
    pub text: &'a dyn TextLayout,
}

/// Stack: list of children along an axis + gap between them.
#[derive(Debug, Clone)]
pub struct Stack {
    pub children: Vec<Node>,
    pub gap: f64,
}

/// Layout tree node.
#[derive(Debug, Clone)]
pub enum Node {
    /// Leaf with a given size (measurement hint; on a stack the cross axis is stretched).
    Fixed(Size),
    /// Text leaf (measured with the real font).
    Label { text: String, style: FontStyle },
    /// Stretchable spacer (absorbs excess along the stack axis).
    Spacer,
    /// Vertical stack (children one below another).
    VBox(Stack),
    /// Horizontal stack (children one after another).
    HBox(Stack),
    /// Inset around a child.
    Padding { insets: Insets, child: Box<Node> },
    /// Child that takes the excess along the stack axis.
    Expanded(Box<Node>),
    /// Child with its natural size, centered in the allocated rect.
    Center(Box<Node>),
}

impl Node {
    pub fn fixed(width: f64, height: f64) -> Self {
        Node::Fixed(Size::new(width, height))
    }

    pub fn label(text: impl Into<String>, style: FontStyle) -> Self {
        Node::Label {
            text: text.into(),
            style,
        }
    }

    pub fn spacer() -> Self {
        Node::Spacer
    }

    pub fn vbox(children: Vec<Node>) -> Self {
        Node::VBox(Stack { children, gap: 0.0 })
    }

    pub fn hbox(children: Vec<Node>) -> Self {
        Node::HBox(Stack { children, gap: 0.0 })
    }

    pub fn padding(insets: Insets, child: Node) -> Self {
        Node::Padding {
            insets,
            child: Box::new(child),
        }
    }

    pub fn expanded(child: Node) -> Self {
        Node::Expanded(Box::new(child))
    }

    pub fn center(child: Node) -> Self {
        Node::Center(Box::new(child))
    }

    /// Sets the stack gap (for [`Node::VBox`]/[`Node::HBox`]; no effect otherwise).
    pub fn gap(mut self, gap: f64) -> Self {
        match &mut self {
            Node::VBox(stack) | Node::HBox(stack) => stack.gap = gap,
            _ => {}
        }
        self
    }

    /// Wraps a node in an inset.
    pub fn padded(self, insets: Insets) -> Self {
        Node::padding(insets, self)
    }

    fn is_flexible(&self) -> bool {
        matches!(self, Node::Spacer | Node::Expanded(_))
    }

    /// Natural size of the subtree for the given constraints.
    pub fn measure(&self, c: Constraints, ctx: &LayoutCtx) -> Size {
        let size = match self {
            Node::Fixed(s) => *s,
            Node::Label { text, style } => {
                let w = ctx.text.measure(text, style.size, style.weight).width;
                Size::new(w, style.line_height)
            }
            Node::Spacer => Size::ZERO,
            Node::VBox(stack) => stack_size(stack, c, ctx, true),
            Node::HBox(stack) => stack_size(stack, c, ctx, false),
            Node::Padding { insets, child } => {
                let inner = child.measure(c.deflate(*insets), ctx);
                Size::new(
                    inner.width + insets.horizontal(),
                    inner.height + insets.vertical(),
                )
            }
            Node::Expanded(child) | Node::Center(child) => child.measure(c, ctx),
        };
        c.constrain(size)
    }

    /// Visits the subtree leaves with their rects (DFS order).
    ///
    /// Convenient for drawing: for each leaf you know *which* node it is and *where* it lies.
    /// Precomputes natural sizes in a single bottom-up pass so nested labels are measured
    /// once instead of `O(depth)` times.
    pub fn visit(&self, rect: Rect, ctx: &LayoutCtx, f: &mut impl FnMut(&Node, Rect)) {
        let mut sizes = Vec::new();
        self.measure_unconstrained(ctx, &mut sizes);
        let mut cursor = 0usize;
        self.visit_cached(rect, ctx, &sizes, &mut cursor, f);
    }

    fn measure_unconstrained(&self, ctx: &LayoutCtx, out: &mut Vec<Size>) -> Size {
        let idx = out.len();
        out.push(Size::ZERO);
        let size = match self {
            Node::Fixed(s) => *s,
            Node::Label { text, style } => {
                let w = ctx.text.measure(text, style.size, style.weight).width;
                Size::new(w, style.line_height)
            }
            Node::Spacer => Size::ZERO,
            Node::VBox(stack) => stack_size_unconstrained(stack, ctx, true, out),
            Node::HBox(stack) => stack_size_unconstrained(stack, ctx, false, out),
            Node::Padding { insets, child } => {
                let inner = child.measure_unconstrained(ctx, out);
                Size::new(
                    inner.width + insets.horizontal(),
                    inner.height + insets.vertical(),
                )
            }
            Node::Expanded(child) | Node::Center(child) => child.measure_unconstrained(ctx, out),
        };
        out[idx] = size;
        size
    }

    fn subtree_node_count(&self) -> usize {
        match self {
            Node::Fixed(_) | Node::Label { .. } | Node::Spacer => 1,
            Node::Padding { child, .. } | Node::Expanded(child) | Node::Center(child) => {
                1 + child.subtree_node_count()
            }
            Node::VBox(stack) | Node::HBox(stack) => {
                1 + stack
                    .children
                    .iter()
                    .map(Node::subtree_node_count)
                    .sum::<usize>()
            }
        }
    }

    fn visit_cached(
        &self,
        rect: Rect,
        ctx: &LayoutCtx,
        sizes: &[Size],
        cursor: &mut usize,
        f: &mut impl FnMut(&Node, Rect),
    ) {
        *cursor += 1;
        match self {
            Node::Fixed(_) | Node::Label { .. } | Node::Spacer => f(self, rect),
            Node::Padding { insets, child } => {
                child.visit_cached(rect.deflate(*insets), ctx, sizes, cursor, f)
            }
            Node::Expanded(child) => child.visit_cached(rect, ctx, sizes, cursor, f),
            Node::Center(child) => {
                let child_nat = sizes[*cursor];
                let natural =
                    if child_nat.width <= rect.width() && child_nat.height <= rect.height() {
                        child_nat
                    } else {
                        child.measure(Constraints::loose(rect.size), ctx)
                    };
                let w = natural.width.min(rect.width());
                let h = natural.height.min(rect.height());
                let child_rect = Rect::from_xywh(
                    rect.x() + (rect.width() - w) / 2.0,
                    rect.y() + (rect.height() - h) / 2.0,
                    w,
                    h,
                );
                child.visit_cached(child_rect, ctx, sizes, cursor, f);
            }
            Node::VBox(stack) => visit_stack_cached(stack, rect, ctx, sizes, cursor, f, true),
            Node::HBox(stack) => visit_stack_cached(stack, rect, ctx, sizes, cursor, f, false),
        }
    }

    /// Allocates the subtree in `rect`, writing leaf rects (DFS) to `out`.
    pub fn allocate(&self, rect: Rect, ctx: &LayoutCtx, out: &mut Vec<Rect>) {
        self.visit(rect, ctx, &mut |_node, r| out.push(r));
    }
}

fn stack_size(stack: &Stack, c: Constraints, ctx: &LayoutCtx, vertical: bool) -> Size {
    let child_c = Constraints::loose(c.max);
    let mut cross: f64 = 0.0;
    let mut main: f64 = 0.0;
    for (i, ch) in stack.children.iter().enumerate() {
        let s = ch.measure(child_c, ctx);
        let (m, cr) = if vertical {
            (s.height, s.width)
        } else {
            (s.width, s.height)
        };
        main += m;
        cross = cross.max(cr);
        if i + 1 < stack.children.len() {
            main += stack.gap;
        }
    }
    if vertical {
        Size::new(cross, main)
    } else {
        Size::new(main, cross)
    }
}

fn stack_size_unconstrained(
    stack: &Stack,
    ctx: &LayoutCtx,
    vertical: bool,
    out: &mut Vec<Size>,
) -> Size {
    let mut cross: f64 = 0.0;
    let mut main: f64 = 0.0;
    for (i, ch) in stack.children.iter().enumerate() {
        let s = ch.measure_unconstrained(ctx, out);
        let (m, cr) = if vertical {
            (s.height, s.width)
        } else {
            (s.width, s.height)
        };
        main += m;
        cross = cross.max(cr);
        if i + 1 < stack.children.len() {
            main += stack.gap;
        }
    }
    if vertical {
        Size::new(cross, main)
    } else {
        Size::new(main, cross)
    }
}

fn visit_stack_cached(
    stack: &Stack,
    rect: Rect,
    ctx: &LayoutCtx,
    sizes: &[Size],
    cursor: &mut usize,
    f: &mut impl FnMut(&Node, Rect),
    vertical: bool,
) {
    let n = stack.children.len();
    if n == 0 {
        return;
    }
    let meas_c = Constraints::loose(rect.size);
    let mut child_idx = *cursor;
    let mut naturals: Vec<Size> = Vec::with_capacity(n);
    for ch in &stack.children {
        let nat = sizes[child_idx];
        let resolved = if nat.width <= rect.width() && nat.height <= rect.height() {
            nat
        } else {
            ch.measure(meas_c, ctx)
        };
        naturals.push(resolved);
        child_idx += ch.subtree_node_count();
    }

    let (avail, cross) = if vertical {
        (rect.height(), rect.width())
    } else {
        (rect.width(), rect.height())
    };

    let gap_total = stack.gap * (n as f64 - 1.0);
    let used: f64 = naturals
        .iter()
        .map(|s| if vertical { s.height } else { s.width })
        .sum::<f64>()
        + gap_total;
    let extra = (avail - used).max(0.0);
    let flex_count = stack.children.iter().filter(|c| c.is_flexible()).count() as f64;
    let bonus = if flex_count > 0.0 {
        extra / flex_count
    } else {
        0.0
    };

    let mut pos = if vertical { rect.y() } else { rect.x() };
    for (i, ch) in stack.children.iter().enumerate() {
        let natural_main = if vertical {
            naturals[i].height
        } else {
            naturals[i].width
        };
        let main = natural_main + if ch.is_flexible() { bonus } else { 0.0 };
        let child_rect = if vertical {
            Rect::from_xywh(rect.x(), pos, cross, main)
        } else {
            Rect::from_xywh(pos, rect.y(), main, cross)
        };
        ch.visit_cached(child_rect, ctx, sizes, cursor, f);
        pos += main + stack.gap;
    }
}

/// Ready layout (tree root) — convenient entry point for applications.
#[derive(Debug, Clone)]
pub struct Layout {
    root: Node,
}

impl Layout {
    pub fn new(root: Node) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    /// Desired tree size for the given constraints (`measure` pass).
    pub fn desired_size(&self, c: Constraints, ctx: &LayoutCtx) -> Size {
        self.root.measure(c, ctx)
    }

    /// Single-pass bottom-up measurement + top-down allocation in `rect`.
    /// Returns leaf rects in DFS order.
    pub fn fit(&self, rect: Rect, ctx: &LayoutCtx) -> Vec<Rect> {
        let mut out = Vec::new();
        self.root.allocate(rect, ctx, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        Theme::light()
    }

    #[test]
    fn constraints_clamp() {
        let c = Constraints::loose(Size::new(100.0, 50.0));
        assert_eq!(c.constrain(Size::new(200.0, 10.0)), Size::new(100.0, 10.0));
        let t = Constraints::tight(Size::new(40.0, 40.0));
        assert_eq!(t.constrain(Size::new(0.0, 0.0)), Size::new(40.0, 40.0));
    }

    #[test]
    fn vbox_stacks_with_gap_and_stretches_cross_axis() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::vbox(vec![Node::fixed(10.0, 20.0), Node::fixed(10.0, 30.0)]).gap(5.0);
        let rect = Rect::from_xywh(0.0, 0.0, 100.0, 200.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], Rect::from_xywh(0.0, 0.0, 100.0, 20.0));
        assert_eq!(out[1], Rect::from_xywh(0.0, 25.0, 100.0, 30.0));
    }

    #[test]
    fn spacer_absorbs_extra_in_hbox() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::hbox(vec![
            Node::fixed(10.0, 10.0),
            Node::spacer(),
            Node::fixed(10.0, 10.0),
        ]);
        let rect = Rect::from_xywh(0.0, 0.0, 100.0, 10.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out[0], Rect::from_xywh(0.0, 0.0, 10.0, 10.0));
        assert_eq!(out[1], Rect::from_xywh(10.0, 0.0, 80.0, 10.0));
        assert_eq!(out[2], Rect::from_xywh(90.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn expanded_grows_along_main_axis() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::vbox(vec![
            Node::fixed(0.0, 10.0),
            Node::expanded(Node::fixed(0.0, 10.0)),
        ]);
        let rect = Rect::from_xywh(0.0, 0.0, 50.0, 100.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out[0], Rect::from_xywh(0.0, 0.0, 50.0, 10.0));
        assert_eq!(out[1], Rect::from_xywh(0.0, 10.0, 50.0, 90.0));
    }

    #[test]
    fn padding_insets_child() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::padding(
            Insets::splat(5.0),
            Node::vbox(vec![Node::fixed(0.0, 10.0), Node::fixed(0.0, 10.0)]),
        );
        let rect = Rect::from_xywh(0.0, 0.0, 100.0, 100.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out[0], Rect::from_xywh(5.0, 5.0, 90.0, 10.0));
        assert_eq!(out[1], Rect::from_xywh(5.0, 15.0, 90.0, 10.0));
    }

    #[test]
    fn center_keeps_natural_size() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::center(Node::fixed(40.0, 24.0));
        let rect = Rect::from_xywh(0.0, 0.0, 100.0, 60.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out[0], Rect::from_xywh(30.0, 18.0, 40.0, 24.0));
    }

    #[test]
    fn label_measures_text() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::label("Przykładowy napis", theme.typography.body);
        let size = node.measure(Constraints::unconstrained(), &ctx);
        assert!(size.width > 0.0);
        assert_eq!(size.height, theme.typography.body.line_height);
    }

    #[test]
    fn fit_collects_leaf_rects() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let tree = Node::padding(
            Insets::splat(12.0),
            Node::vbox(vec![
                Node::fixed(0.0, 40.0),
                Node::spacer(),
                Node::fixed(0.0, 32.0),
            ])
            .gap(8.0),
        );
        let rects = Layout::new(tree).fit(Rect::from_size(Size::new(320.0, 240.0)), &ctx);
        assert_eq!(rects.len(), 3);
        // Ostatni liść dotyka dolnej krawędzi wewnątrz wcięcia.
        assert!((rects[2].bottom() - (240.0 - 12.0)).abs() < 1e-9);
    }

    #[test]
    fn constraints_deflate_clamps_to_zero() {
        let c = Constraints::loose(Size::new(20.0, 10.0));
        let inner = c.deflate(Insets::splat(50.0));
        assert_eq!(inner.min, Size::ZERO);
        assert_eq!(inner.max, Size::ZERO);
    }

    #[test]
    fn empty_stack_measures_and_allocates_nothing() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::vbox(Vec::new()).gap(8.0);
        assert_eq!(node.measure(Constraints::unconstrained(), &ctx), Size::ZERO);
        let mut out = Vec::new();
        node.allocate(Rect::from_xywh(0.0, 0.0, 100.0, 100.0), &ctx, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn multiple_flexible_children_share_extra_space() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::vbox(vec![
            Node::spacer(),
            Node::fixed(0.0, 20.0),
            Node::expanded(Node::fixed(0.0, 10.0)),
        ]);
        let rect = Rect::from_xywh(0.0, 0.0, 50.0, 100.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        // Naturalna wysokość 30, nadmiar 70 dzielony po 35 na elastyczne dzieci.
        assert_eq!(out[0], Rect::from_xywh(0.0, 0.0, 50.0, 35.0));
        assert_eq!(out[1], Rect::from_xywh(0.0, 35.0, 50.0, 20.0));
        assert_eq!(out[2], Rect::from_xywh(0.0, 55.0, 50.0, 45.0));
    }

    #[test]
    fn hbox_gap_stretches_cross_axis() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::hbox(vec![Node::fixed(20.0, 10.0), Node::fixed(30.0, 12.0)]).gap(4.0);
        let rect = Rect::from_xywh(0.0, 0.0, 100.0, 40.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out[0], Rect::from_xywh(0.0, 0.0, 20.0, 40.0));
        assert_eq!(out[1], Rect::from_xywh(24.0, 0.0, 30.0, 40.0));
    }

    #[test]
    fn desired_size_matches_measure_and_nested_padding() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let tree = Layout::new(Node::padding(
            Insets::splat(6.0),
            Node::hbox(vec![Node::fixed(10.0, 8.0), Node::fixed(20.0, 12.0)]).gap(2.0),
        ));
        let c = Constraints::loose(Size::new(100.0, 100.0));
        let size = tree.desired_size(c, &ctx);
        assert_eq!(size, Size::new(10.0 + 2.0 + 20.0 + 12.0, 12.0 + 12.0));
        let rects = tree.fit(Rect::from_size(Size::new(100.0, 100.0)), &ctx);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0], Rect::from_xywh(6.0, 6.0, 10.0, 88.0));
    }

    #[test]
    fn center_clamps_oversized_child_to_available_rect() {
        let theme = theme();
        let text = TextEngine::system();
        let ctx = LayoutCtx {
            theme: &theme,
            text: &text,
        };
        let node = Node::center(Node::fixed(80.0, 80.0));
        let rect = Rect::from_xywh(10.0, 20.0, 40.0, 30.0);
        let mut out = Vec::new();
        node.allocate(rect, &ctx, &mut out);
        assert_eq!(out[0], Rect::from_xywh(10.0, 20.0, 40.0, 30.0));
    }
}
