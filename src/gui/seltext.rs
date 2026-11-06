//! Testo selezionabile col mouse: iced 0.14 non ce l'ha, e `rich_text` non
//! espone il paragrafo. Trascinando si seleziona (dentro questo testo solo),
//! Ctrl+C o Ctrl+Ins copiano, un click fuori toglie la selezione. Un click
//! senza trascinare resta del messaggio: seleziona, doppio click risponde.

use iced::advanced::graphics::text::cosmic_text::Cursor;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Alignment, Difference, LineHeight, Paragraph as _, Shaping, Span, Wrapping};
use iced::advanced::widget::{self, tree, Tree, Widget};
use iced::advanced::{clipboard, mouse, renderer, Clipboard, Renderer as _, Shell, Text};
use iced::advanced::mouse::click::{Click, Kind as ClickKind};
use iced::advanced::text::Renderer as _;
use iced::{alignment, keyboard, Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};

/// oltre questi pixel il click diventa un trascinamento
const DRAG_PX: f32 = 3.0;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

pub struct SelText<'a, M> {
    spans: Vec<Span<'a, String>>,
    size: f32,
    color: Color,
    selection: Color,
    on_link: fn(String) -> M,
    on_click: Option<M>,
    on_double_click: Option<M>,
}

impl<'a, M> SelText<'a, M> {
    pub fn new(spans: Vec<Span<'a, String>>, size: f32, color: Color, selection: Color, on_link: fn(String) -> M) -> Self {
        Self { spans, size, color, selection, on_link, on_click: None, on_double_click: None }
    }

    /// Cosa fanno click e doppio click senza trascinare.
    pub fn on_clicks(mut self, click: M, double: M) -> Self {
        self.on_click = Some(click);
        self.on_double_click = Some(double);
        self
    }
}

#[derive(Default)]
struct State {
    spans: Vec<Span<'static, String>>,
    paragraph: Paragraph,
    /// dove è iniziata la selezione e dov'è ora il capo mobile
    anchor: Option<Cursor>,
    head: Option<Cursor>,
    /// tasto premuto qui: dove, e se è già un trascinamento
    pressed: Option<Point>,
    dragged: bool,
    link_pressed: Option<usize>,
    last_click: Option<Click>,
}

impl State {
    /// I due capi della selezione in ordine, se non è vuota.
    fn range(&self) -> Option<(Cursor, Cursor)> {
        let (a, b) = (self.anchor?, self.head?);
        (a != b).then(|| if a < b { (a, b) } else { (b, a) })
    }

    fn hit(&self, at: Point, bounds: Rectangle) -> Option<Cursor> {
        let x = (at.x - bounds.x).clamp(0.0, bounds.width);
        let y = (at.y - bounds.y).clamp(0.0, (bounds.height - 1.0).max(0.0));
        let c = self.paragraph.buffer().hit(x, y)?;
        Some(Cursor::new(c.line, c.index))
    }

    fn selected_text(&self) -> Option<String> {
        let (from, to) = self.range()?;
        let lines = &self.paragraph.buffer().lines;
        let mut out = String::new();
        for i in from.line..=to.line {
            let line = lines.get(i)?.text();
            let start = if i == from.line { from.index } else { 0 };
            let end = if i == to.line { to.index } else { line.len() };
            out.push_str(line.get(start..end)?);
            if i != to.line {
                out.push('\n');
            }
        }
        Some(out)
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for SelText<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        layout::sized(limits, Length::Shrink, Length::Shrink, |limits| {
            let bounds = limits.max();
            let size = Pixels(self.size);
            let font = renderer.default_font();
            // `Text` col contenuto scelto: gli span per costruire, niente per confrontare
            macro_rules! with {
                ($content:expr) => {
                    Text {
                        content: $content,
                        bounds,
                        size,
                        line_height: LineHeight::default(),
                        font,
                        align_x: Alignment::Default,
                        align_y: alignment::Vertical::Top,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::WordOrGlyph,
                    }
                };
            }
            if state.spans != self.spans {
                state.paragraph = Paragraph::with_spans(with!(self.spans.as_slice()));
                state.spans = self.spans.iter().cloned().map(Span::to_static).collect();
                // la posizione nell'albero può passare a un altro messaggio
                state.anchor = None;
                state.head = None;
                state.pressed = None;
            } else {
                match state.paragraph.compare(with!(())) {
                    Difference::None => {}
                    Difference::Bounds => state.paragraph.resize(bounds),
                    Difference::Shape => state.paragraph = Paragraph::with_spans(with!(self.spans.as_slice())),
                }
            }
            state.paragraph.min_bounds()
        })
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_over(bounds) else {
                    if state.anchor.take().is_some() {
                        state.head = None;
                        shell.request_redraw();
                    }
                    return;
                };
                let click = Click::new(at, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                state.anchor = state.hit(at, bounds);
                state.head = state.anchor;
                state.pressed = Some(at);
                state.dragged = false;
                state.link_pressed = link_at(state, &self.spans, at - Vector::new(bounds.x, bounds.y));
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(start), Some(at)) = (state.pressed, cursor.position()) else {
                    return;
                };
                state.dragged |= at.distance(start) > DRAG_PX;
                if state.dragged {
                    state.head = state.hit(at, bounds);
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.pressed.take().is_none() {
                    return;
                }
                let link = state.link_pressed.take();
                if std::mem::take(&mut state.dragged) {
                    if let Some(selected) = state.selected_text() {
                        // su Linux il tasto centrale incolla la selezione
                        clipboard.write(clipboard::Kind::Primary, selected);
                    }
                    return;
                }
                let hovered = cursor.position_in(bounds).and_then(|at| link_at(state, &self.spans, at));
                let url = link.filter(|l| hovered == Some(*l)).and_then(|l| self.spans[l].link.clone());
                let double = state.last_click.is_some_and(|c| c.kind() == ClickKind::Double);
                let message = match url {
                    Some(url) => Some((self.on_link)(url)),
                    None if double => self.on_double_click.clone(),
                    None => self.on_click.clone(),
                };
                if let Some(message) = message {
                    shell.publish(message);
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                // SUPER+C su Omarchy arriva come Ctrl+Ins
                let copy = (modifiers.command() && key.as_ref() == keyboard::Key::Character("c"))
                    || (modifiers.control() && key.as_ref() == keyboard::Key::Named(keyboard::key::Named::Insert));
                if !copy {
                    return;
                }
                if let Some(selected) = state.selected_text() {
                    clipboard.write(clipboard::Kind::Standard, selected);
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        match cursor.position_in(layout.bounds()) {
            _ if state.dragged => mouse::Interaction::Text,
            Some(at) if link_at(state, &self.spans, at).is_some() => mouse::Interaction::Pointer,
            Some(_) => mouse::Interaction::Text,
            None => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let origin = bounds.position() - Point::ORIGIN;
        if let Some((from, to)) = state.range() {
            for run in state.paragraph.buffer().layout_runs() {
                if let Some((x, width)) = run.highlight(from, to) {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle::new(Point::new(x, run.line_top) + origin, Size::new(width, run.line_height)),
                            ..Default::default()
                        },
                        self.selection,
                    );
                }
            }
        }
        for (i, span) in self.spans.iter().enumerate().filter(|(_, s)| s.underline) {
            let color = span.color.unwrap_or(self.color);
            let line_height = LineHeight::default().to_absolute(Pixels(self.size)).0;
            let baseline = Vector::new(0.0, self.size + (line_height - self.size) / 2.0 - self.size * 0.08);
            for region in state.paragraph.span_bounds(i) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(region.position() + origin + baseline, Size::new(region.width, 1.0)),
                        ..Default::default()
                    },
                    color,
                );
            }
        }
        widget::text::draw(
            renderer,
            defaults,
            bounds,
            &state.paragraph,
            widget::text::Style { color: Some(self.color) },
            viewport,
        );
    }
}

/// Lo span con un link sotto il punto, relativo al testo.
fn link_at(state: &State, spans: &[Span<'_, String>], at: Point) -> Option<usize> {
    state.paragraph.hit_span(at).filter(|i| spans.get(*i).is_some_and(|s| s.link.is_some()))
}

impl<'a, M: Clone + 'a> From<SelText<'a, M>> for Element<'a, M> {
    fn from(t: SelText<'a, M>) -> Self {
        Element::new(t)
    }
}
