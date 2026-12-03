//! Pages (reference picture 44): a project can hold several drawings, one per page. The page
//! shown is the one drawn, edited and sent to the laser; the others wait in `Document::pages`.
//! The tabs ("Pagina 1"…) and the add / duplicate / delete buttons sit at the right end of the
//! colour palette row, so they take no room from the drawing (the person's concern).

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{Document, Shape};
use eframe::egui::{self, Color32, Sense, Stroke, StrokeKind, vec2};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Page {
    pub name: String,
    /// this page's shapes while another page is shown (empty for the page shown: its shapes are
    /// Document::shapes)
    pub shapes: Vec<Shape>,
}

/// A page without a name of its own: it shows "Pagina 2" in the language in use, numbered by
/// its place. Projects saved before kept that text in the language of the moment: those names
/// ("Pagina 1", "Page 1", "Página 1", "Seite 1") count as no name too, so they follow the language.
fn unnamed(p: &Page) -> bool {
    let n = p.name.trim();
    n.is_empty() || ["Pagina ", "Page ", "Página ", "Seite "].iter().any(|w| n.strip_prefix(w).is_some_and(|d| d.parse::<usize>().is_ok()))
}

pub fn page_name(p: &Page, i: usize) -> String {
    if unnamed(p) { trf("Pagina {}", &[&(i + 1)]) } else { p.name.clone() }
}

impl Document {
    /// Every project has at least one page.
    pub fn ensure_pages(&mut self) {
        if self.pages.is_empty() {
            self.pages.push(Page { name: String::new(), shapes: Vec::new() });
        }
        self.page = self.page.min(self.pages.len() - 1);
    }

    /// Show page `i`: the shown page's shapes go back into it, page `i`'s come out.
    pub fn show_page(&mut self, i: usize) {
        self.ensure_pages();
        if i >= self.pages.len() || i == self.page {
            return;
        }
        let cur = self.page;
        self.pages[cur].shapes = std::mem::take(&mut self.shapes);
        self.shapes = std::mem::take(&mut self.pages[i].shapes);
        self.page = i;
    }
}

impl RayEtch {
    fn after_page_change(&mut self) {
        self.selection.clear();
        self.node_edit = Default::default();
        self.dirty = true;
    }

    pub fn go_to_page(&mut self, i: usize) {
        self.doc.show_page(i);
        self.selection.clear();
        self.node_edit = Default::default();
    }

    /// "+": a new empty page after the shown one, shown.
    pub fn add_page(&mut self) {
        self.checkpoint_now();
        self.doc.ensure_pages();
        let at = self.doc.page + 1;
        self.doc.pages.insert(at, Page { name: String::new(), shapes: Vec::new() });
        // the inserted page sits after the shown one: the shown page's index is unchanged
        self.doc.show_page(at);
        self.after_page_change();
    }

    /// Duplicate: the shown page copied (new ids, same groups) into a new page after it, shown.
    pub fn duplicate_page(&mut self) {
        self.checkpoint_now();
        self.doc.ensure_pages();
        let mut map = std::collections::HashMap::new();
        let mut copy: Vec<Shape> = self.doc.shapes.clone();
        for s in copy.iter_mut() {
            let id = self.doc.alloc_id();
            map.insert(s.id, id);
            s.id = id;
        }
        // groups are ids too: the copies form their own groups
        for s in copy.iter_mut() {
            for g in s.groups.iter_mut() {
                let ng = *map.entry(*g).or_insert_with(|| self.doc.next_id);
                if ng == self.doc.next_id {
                    self.doc.next_id += 1;
                }
                *g = ng;
            }
        }
        let at = self.doc.page + 1;
        // a page with a name of its own gives "Nome (copia)"; an unnamed one an unnamed copy
        let src = &self.doc.pages[self.doc.page];
        let name = if unnamed(src) { String::new() } else { trf("{} (copia)", &[&src.name]) };
        self.doc.pages.insert(at, Page { name, shapes: copy });
        self.doc.show_page(at);
        self.after_page_change();
    }

    /// "−": the shown page goes (a project keeps at least one); the next one is shown.
    pub fn delete_page(&mut self) {
        self.doc.ensure_pages();
        if self.doc.pages.len() < 2 {
            return;
        }
        self.checkpoint_now();
        let cur = self.doc.page;
        let next = if cur + 1 < self.doc.pages.len() { cur + 1 } else { cur - 1 };
        self.doc.show_page(next);
        self.doc.pages.remove(cur);
        if next > cur {
            self.doc.page -= 1;
        }
        self.after_page_change();
    }
}

/// A small page-sheet icon with a sign: "+" add, two sheets duplicate, "−" delete.
fn page_button(ui: &mut egui::Ui, kind: u8, tip: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
    let pal = crate::theme::p();
    let col = if enabled { pal.icon } else { pal.icon.gamma_multiply(0.35) };
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(rect, 4.0, pal.btn_hover);
    }
    p.rect_stroke(rect.shrink(1.0), 4.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
    let c = rect.center();
    let sheet = |off: egui::Vec2| egui::Rect::from_center_size(c + off, vec2(10.0, 13.0));
    if kind == 1 {
        p.rect_stroke(sheet(vec2(-2.0, -2.0)), 1.0, Stroke::new(1.2, col), StrokeKind::Middle);
        p.rect_filled(sheet(vec2(2.0, 2.0)), 1.0, pal.bg);
    }
    let s = sheet(if kind == 1 { vec2(2.0, 2.0) } else { vec2(0.0, 0.0) });
    p.rect_stroke(s, 1.0, Stroke::new(1.2, col), StrokeKind::Middle);
    match kind {
        0 => {
            p.line_segment([s.center() - vec2(3.0, 0.0), s.center() + vec2(3.0, 0.0)], Stroke::new(1.5, col));
            p.line_segment([s.center() - vec2(0.0, 3.0), s.center() + vec2(0.0, 3.0)], Stroke::new(1.5, col));
        }
        2 => {
            p.line_segment([s.center() - vec2(3.0, 0.0), s.center() + vec2(3.0, 0.0)], Stroke::new(1.5, col));
        }
        _ => {}
    }
    enabled && resp.on_hover_text(tip).clicked()
}

/// The page tabs and their buttons, laid out right to left at the end of the palette row.
pub fn page_tabs(app: &mut RayEtch, ui: &mut egui::Ui) {
    if !app.prefs.show_page_tabs {
        return;
    }
    app.doc.ensure_pages();
    let pal = crate::theme::p();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let many = app.doc.pages.len() > 1;
        if page_button(ui, 2, tr("Elimina la pagina corrente"), many) {
            app.delete_page();
        }
        if page_button(ui, 1, tr("Duplica la pagina corrente"), true) {
            app.duplicate_page();
        }
        if page_button(ui, 0, tr("Aggiungi una pagina"), true) {
            app.add_page();
        }
        ui.add_space(6.0);
        // the tabs, last first (right to left), in a strip that scrolls when there are many
        let names: Vec<String> = app.doc.pages.iter().enumerate().map(|(i, p)| page_name(p, i)).collect();
        let mut go: Option<usize> = None;
        egui::ScrollArea::horizontal().id_salt("page_tabs").max_width(420.0).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            // the parent row runs right to left: the tabs themselves read left to right
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, name) in names.iter().enumerate() {
                    let shown = i == app.doc.page;
                    if app.page_rename.as_ref().is_some_and(|r| r.0 == i) {
                        let r = app.page_rename.as_mut().unwrap();
                        let te = ui.add_sized(vec2(110.0, 22.0), egui::TextEdit::singleline(&mut r.1));
                        te.request_focus();
                        let done = te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if done {
                            let (i, n) = app.page_rename.take().unwrap();
                            let n = n.trim().to_string();
                            if !n.is_empty() && n != page_name(&app.doc.pages[i], i) {
                                app.checkpoint_now();
                                app.doc.pages[i].name = n;
                                app.dirty = true;
                            }
                        }
                        continue;
                    }
                    let text = egui::RichText::new(name).size(12.5).color(if shown { pal.text } else { pal.text_dim });
                    let galley_w = ui.fonts_mut(|f| f.layout_no_wrap(name.clone(), egui::FontId::proportional(12.5), Color32::WHITE).size().x);
                    let (rect, resp) = ui.allocate_exact_size(vec2(galley_w + 22.0, 24.0), Sense::click());
                    let p = ui.painter();
                    let fill = if shown { pal.field } else if resp.hovered() { pal.btn_hover } else { pal.bg };
                    p.rect_filled(rect, egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, fill);
                    p.rect_stroke(rect, egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, Stroke::new(1.0, if shown { crate::theme::ACCENT } else { pal.line }), StrokeKind::Inside);
                    p.text(rect.center(), egui::Align2::CENTER_CENTER, text.text(), egui::FontId::proportional(12.5), if shown { pal.text } else { pal.text_dim });
                    let resp = resp.on_hover_text(tr("Fai clic per mostrare la pagina, doppio clic per rinominarla"));
                    if resp.double_clicked() {
                        app.page_rename = Some((i, name.clone()));
                    } else if resp.clicked() && !shown {
                        go = Some(i);
                    }
                }
            });
        });
        if let Some(i) = go {
            app.go_to_page(i);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shapes stay with their page when pages are switched.
    #[test]
    fn pages_keep_their_shapes() {
        let mut d = Document::default();
        d.ensure_pages();
        d.add_shape(Shape::new(0, crate::model::Geometry::Rect { w: 10.0, h: 10.0, radius: 0.0 }, 0, 0.0, 0.0));
        d.pages.push(Page { name: "B".into(), shapes: Vec::new() });
        d.show_page(1);
        assert!(d.shapes.is_empty() && d.pages[0].shapes.len() == 1);
        d.add_shape(Shape::new(0, crate::model::Geometry::Ellipse { rx: 5.0, ry: 5.0 }, 0, 0.0, 0.0));
        d.show_page(0);
        assert_eq!(d.shapes.len(), 1);
        assert!(matches!(d.shapes[0].geom, crate::model::Geometry::Rect { .. }));
        assert_eq!(d.pages[1].shapes.len(), 1);
    }

    /// Tagli / Livelli lists the same rows on every page: a layer used on another page stays.
    #[test]
    fn layers_are_the_same_on_every_page() {
        let mut d = Document::default();
        d.ensure_pages();
        d.add_shape(Shape::new(0, crate::model::Geometry::Rect { w: 10.0, h: 10.0, radius: 0.0 }, 3, 0.0, 0.0));
        d.pages.push(Page { name: "B".into(), shapes: Vec::new() });
        d.show_page(1);
        d.add_shape(Shape::new(0, crate::model::Geometry::Ellipse { rx: 5.0, ry: 5.0 }, 7, 0.0, 0.0));
        // the project's cut order, the same on both pages
        assert_eq!(d.used_layers(), vec![3, 7]);
        assert_eq!(d.cut_rows(), vec![3, 7]);
        d.show_page(0);
        assert_eq!(d.used_layers(), vec![3, 7]);
    }
}
