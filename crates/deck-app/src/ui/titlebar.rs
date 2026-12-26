//! Window without the system's title bar: the top of the interface moves the window and holds the
//! minimise, maximise and close buttons, and the edges resize it.
//!
//! Fenêtre sans la barre de titre du système : le haut de l'interface déplace la fenêtre et porte
//! les boutons réduire, agrandir et fermer, et les bords la redimensionnent.

use eframe::egui::{
    Color32, Context, CursorIcon, Id, PointerButton, Pos2, Rect, ResizeDirection, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportCommand,
};

use super::theme::Palette;

/// Only on Windows: macOS and Linux keep the bar their users expect.
///
/// Seulement sous Windows : macOS et Linux gardent la barre que leurs utilisateurs attendent.
pub const OURS: bool = cfg!(windows);
/// Room taken by the buttons in the top right corner of the window.
///
/// Place prise par les boutons dans le coin en haut à droite de la fenêtre.
pub const BUTTONS: Vec2 = Vec2::new(3.0 * BUTTON.x, BUTTON.y);

/// Size of one button, as in the Windows title bar / Taille d'un bouton, comme dans la barre de titre de Windows.
const BUTTON: Vec2 = Vec2::new(46.0, 32.0);
/// Thickness of the edges that resize the window (thinner beside the buttons), and length of its corners.
///
/// Épaisseur des bords qui redimensionnent la fenêtre (plus fins à côté des boutons), et longueur de ses coins.
const EDGE: f32 = 6.0;
const EDGE_BY_BUTTONS: f32 = 3.0;
const CORNER: f32 = 14.0;
/// Not reachable with the Tab key, like the system's own bar / Hors de portée de la touche Tab, comme la barre du système.
const CLICK_OR_DRAG: Sense = Sense::CLICK.union(Sense::DRAG);

fn maximized(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Area by which the window is moved (double click: maximise or restore). To be added before the
/// widgets it holds, so that they keep their clicks.
///
/// Zone par laquelle on déplace la fenêtre (double clic : agrandir ou rétablir). À ajouter avant les
/// éléments qu'elle contient, pour qu'ils gardent leurs clics.
pub fn drag_area(ui: &mut Ui, rect: Rect) {
    let resp = ui.interact(rect, Id::unique("title_bar"), CLICK_OR_DRAG);
    if resp.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized(ui.ctx())));
    } else if resp.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Minimise, maximise and close buttons, in the top right corner of the window. To be added last:
/// only a thin strip along the edges is left to resize the window, and none when it is maximised, so
/// the mouse can be thrown into the corner to close it.
///
/// Boutons réduire, agrandir et fermer, dans le coin en haut à droite de la fenêtre. À ajouter en
/// dernier : ils ne laissent qu'une fine bande le long des bords pour redimensionner la fenêtre, et
/// aucune quand elle est agrandie : on peut alors lancer la souris dans le coin pour la fermer.
pub fn buttons(ui: &mut Ui, p: &Palette, window: Rect) {
    let maximized = maximized(ui.ctx());
    let edge = if maximized { 0.0 } else { EDGE_BY_BUTTONS };
    let reach = Rect::from_min_max(Pos2::new(window.left(), window.top() + edge), Pos2::new(window.right() - edge, window.bottom()));
    for i in 0..3 {
        let rect = Rect::from_min_size(window.right_top() - Vec2::new((i + 1) as f32 * BUTTON.x, 0.0), BUTTON);
        let hit = rect.intersect(reach);
        // "Or drag": moving the mouse while pressing a button must not move the window.
        // « Ou glisser » : bouger la souris en appuyant sur un bouton ne doit pas déplacer la fenêtre.
        let resp = ui.interact(hit, Id::unique(("window_button", i)), CLICK_OR_DRAG);
        let (down, hovered) = (resp.is_pointer_button_down_on(), resp.hovered());
        let fill = match i {
            0 if down => Color32::from_rgb(160, 36, 28),
            0 if hovered => Color32::from_rgb(200, 44, 36),
            _ if down => Color32::from_white_alpha(34),
            _ if hovered => Color32::from_white_alpha(20),
            _ => Color32::TRANSPARENT,
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        let stroke = Stroke::new(1.0, if hovered || down { p.text } else { p.text_dim });
        let sign = Rect::from_center_size(rect.center(), Vec2::splat(10.0));
        match i {
            0 => {
                painter.line_segment([sign.left_top(), sign.right_bottom()], stroke);
                painter.line_segment([sign.right_top(), sign.left_bottom()], stroke);
            }
            1 if maximized => {
                // A window in front of another / Une fenêtre devant une autre.
                let front = Rect::from_min_max(sign.min + Vec2::new(0.0, 2.0), sign.max - Vec2::new(2.0, 0.0));
                painter.rect_stroke(front, 1.0, stroke, StrokeKind::Inside);
                let back = [front.left_top() + Vec2::new(2.5, -1.5), sign.right_top() + Vec2::new(-0.5, 0.5), front.right_bottom() + Vec2::new(1.5, -2.5)];
                painter.line(back.to_vec(), stroke);
            }
            1 => {
                painter.rect_stroke(sign, 1.0, stroke, StrokeKind::Inside);
            }
            _ => {
                painter.hline(sign.x_range(), rect.center().y + 0.5, stroke);
            }
        }
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(match i {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Maximized(!maximized),
                _ => ViewportCommand::Minimized(true),
            });
        }
    }
}

/// Edges and corners that resize the window. To be added on top of everything else, except the buttons.
///
/// Bords et coins qui redimensionnent la fenêtre. À ajouter par-dessus tout le reste, sauf les boutons.
pub fn resize_edges(ui: &mut Ui, window: Rect) {
    if maximized(ui.ctx()) {
        return;
    }
    let (l, t, r, b) = (window.left(), window.top(), window.right(), window.bottom());
    let zone = |x0, y0, x1, y1| Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
    use {CursorIcon as C, ResizeDirection as D};
    for (dir, rect, cursor) in [
        (D::North, zone(l, t, r, t + EDGE), C::ResizeVertical),
        (D::South, zone(l, b - EDGE, r, b), C::ResizeVertical),
        (D::West, zone(l, t, l + EDGE, b), C::ResizeHorizontal),
        (D::East, zone(r - EDGE, t, r, b), C::ResizeHorizontal),
        (D::NorthWest, zone(l, t, l + CORNER, t + CORNER), C::ResizeNwSe),
        (D::NorthEast, zone(r - CORNER, t, r, t + CORNER), C::ResizeNeSw),
        (D::SouthWest, zone(l, b - CORNER, l + CORNER, b), C::ResizeNeSw),
        (D::SouthEast, zone(r - CORNER, b - CORNER, r, b), C::ResizeNwSe),
    ] {
        let resp = ui.interact(rect, Id::unique(("window_edge", dir as u8)), Sense::DRAG);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if resp.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}
