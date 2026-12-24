//! Un pezzetto di interfaccia che ne apre un altro sopra tutto il resto,
//! agganciato a sé: la barra delle reazioni che esce dal pulsantino accanto
//! al messaggio. Non occupa spazio, quindi la cronologia non si sposta.

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme, Vector};

type Rend = iced::Renderer;

pub struct Popover<'a, M> {
    base: Element<'a, M>,
    popup: Option<Element<'a, M>>,
    /// il popup si allarga verso sinistra (bordi destri allineati)
    leftward: bool,
}

/// `popup` compare sopra `base` e lo copre: chi ci stava col mouse si
/// ritrova dentro il popup.
pub fn popover<'a, M: 'a>(
    base: impl Into<Element<'a, M>>,
    popup: Option<Element<'a, M>>,
    leftward: bool,
) -> Element<'a, M> {
    Element::new(Popover { base: base.into(), popup, leftward })
}

/// Dove va il popup: centrato in verticale su `anchor`, a filo di un suo
/// lato, e sempre dentro `view`.
fn place(anchor: Rectangle, size: Size, view: Rectangle, leftward: bool) -> Point {
    let x = if leftward { anchor.x + anchor.width - size.width } else { anchor.x };
    let y = anchor.center_y() - size.height / 2.0;
    let fit = |v: f32, lo: f32, room: f32| v.min(lo + room.max(0.0)).max(lo);
    Point::new(
        fit(x, view.x, view.width - size.width),
        fit(y, view.y, view.height - size.height),
    )
}

impl<M> Widget<M, Theme, Rend> for Popover<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        std::iter::once(&self.base).chain(&self.popup).map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let all: Vec<&Element<'_, M>> = std::iter::once(&self.base).chain(&self.popup).collect();
        tree.diff_children(&all);
    }

    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Rend, limits: &layout::Limits) -> layout::Node {
        self.base.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Rend, op: &mut dyn Operation) {
        self.base.as_widget_mut().operate(&mut tree.children[0], layout, renderer, op);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Rend,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.base
            .as_widget_mut()
            .update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Rend,
    ) -> mouse::Interaction {
        self.base.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Rend,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.base.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Rend,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Rend>> {
        match &mut self.popup {
            Some(popup) => Some(overlay::Element::new(Box::new(Popup {
                popup,
                tree: &mut tree.children[1],
                anchor: layout.bounds() + translation,
                viewport: *viewport,
                leftward: self.leftward,
            }))),
            None => self.base.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation),
        }
    }
}

struct Popup<'a, 'b, M> {
    popup: &'a mut Element<'b, M>,
    tree: &'a mut Tree,
    anchor: Rectangle,
    viewport: Rectangle,
    leftward: bool,
}

impl<M> overlay::Overlay<M, Theme, Rend> for Popup<'_, '_, M> {
    fn layout(&mut self, renderer: &Rend, bounds: Size) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, bounds);
        let node = self.popup.as_widget_mut().layout(self.tree, renderer, &limits);
        let at = place(self.anchor, node.size(), self.viewport, self.leftward);
        node.move_to(at)
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Rend, op: &mut dyn Operation) {
        self.popup.as_widget_mut().operate(self.tree, layout, renderer, op);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Rend,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        let bounds = layout.bounds();
        self.popup
            .as_widget_mut()
            .update(self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds);
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Rend) -> mouse::Interaction {
        self.popup
            .as_widget()
            .mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
    }

    fn draw(
        &self,
        renderer: &mut Rend,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.popup
            .as_widget()
            .draw(self.tree, renderer, theme, style, layout, cursor, &layout.bounds());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_popup_copre_il_pulsante_e_resta_nella_vista() {
        let view = Rectangle { x: 100.0, y: 50.0, width: 400.0, height: 300.0 };
        let size = Size::new(280.0, 34.0);
        // (x del pulsante, verso): a destra, a sinistra, e contro i due bordi
        for (x, leftward) in [(110.0, false), (460.0, true), (460.0, false), (110.0, true)] {
            let anchor = Rectangle { x, y: 52.0, width: 26.0, height: 26.0 };
            let at = place(anchor, size, view, leftward);
            let popup = Rectangle::new(at, size);
            assert!(popup.is_within(&view), "fuori dalla vista: {popup:?}");
            assert!(popup.contains(anchor.center()), "non copre il pulsante: {popup:?}");
        }
    }
}
