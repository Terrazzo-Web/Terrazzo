use std::collections::BTreeMap;
use std::rc::Rc;

use terrazzo::prelude::XSignal;

use super::diagram::Diagram;
use super::figure::Figure;
use super::figure::FigureID;
use super::figure::FigureStyle;

pub struct Figures {
    figures: BTreeMap<FigureID, XSignal<Rc<dyn Figure>>>,
    next_id: FigureID,
    pub styles: XSignal<BTreeMap<String, XSignal<FigureStyle>>>,
}

impl Figures {
    pub fn new() -> Self {
        Self {
            figures: BTreeMap::new(),
            next_id: FigureID::new(),
            styles: XSignal::new("named-figure-styles", BTreeMap::new()),
        }
    }
}

impl Default for Figures {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for Figures {
    type Target = BTreeMap<FigureID, XSignal<Rc<dyn Figure>>>;

    fn deref(&self) -> &Self::Target {
        &self.figures
    }
}

impl std::ops::DerefMut for Figures {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.figures
    }
}

impl Figures {
    pub fn add<F: Figure>(
        &mut self,
        figure: impl FnOnce(FigureID) -> F,
    ) -> XSignal<Rc<dyn Figure>> {
        let id = self.next_id.next();
        let figure: XSignal<Rc<dyn Figure>> =
            XSignal::new(format!("Figure:{id}"), Rc::new(figure(id)));
        self.figures.insert(id, figure.clone());
        return figure;
    }
}

impl std::fmt::Debug for Figures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Figures")
            .field("count", &self.figures.len())
            .finish()
    }
}

impl Diagram {
    /// A named style shares its signal; an empty name detaches a private copy.
    pub fn set_figure_style(&self, figure: &dyn Figure, name: &str) {
        let name = name.trim();
        let mut current = figure
            .appearance()
            .get_value_untracked()
            .get_value_untracked();
        if current.name == name {
            return;
        }
        let styles = self.figures.get_value_untracked().borrow().styles.clone();
        let mut named = styles.get_value_untracked();
        current.name = name.to_owned();
        let appearance = if name.is_empty() {
            XSignal::new(format!("figure-style:{}", figure.id()), current)
        } else {
            named
                .entry(name.to_owned())
                .or_insert_with(|| XSignal::new(format!("figure-style:{name}"), current))
                .clone()
        };
        figure.appearance().force(appearance);
        styles.force(named);
    }

    /// Renaming a saved style preserves the signal shared by its figures.
    pub fn rename_style(&self, appearance: &XSignal<FigureStyle>, name: &str) {
        let name = name.trim();
        let mut current = appearance.get_value_untracked();
        if name.is_empty() || current.name == name {
            return;
        }
        let styles = self.figures.get_value_untracked().borrow().styles.clone();
        let mut named = styles.get_value_untracked();
        if named.contains_key(name) {
            return;
        }
        named.remove(&current.name);
        current.name = name.to_owned();
        appearance.set(current);
        named.insert(name.to_owned(), appearance.clone());
        styles.force(named);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::state::figure::segment::Segment;
    use crate::geometry::state::point::Position;

    #[test]
    fn named_styles_share_updates_and_can_be_detached_or_renamed() {
        let diagram = Rc::new(Diagram::new());
        let a = diagram.add_point(Position::default(), None);
        let b = diagram.add_point(Position { x: 100.0, y: 0.0 }, None);
        let first = diagram
            .add_figure(|id| Segment::new(id, diagram.clone(), a.clone(), b.clone()))
            .get_value_untracked();
        let second = diagram
            .add_figure(|id| Segment::new(id, diagram.clone(), a, b))
            .get_value_untracked();
        first.appearance().get_value_untracked().update(|style| {
            let mut style = style.clone();
            style.line_color = "red".into();
            Some(style)
        });
        diagram.set_figure_style(first.as_ref(), "  Shared  ");
        diagram.set_figure_style(second.as_ref(), "Shared");
        let styles = diagram
            .figures
            .get_value_untracked()
            .borrow()
            .styles
            .clone();
        let saved = styles.get_value_untracked()["Shared"].clone();
        assert_eq!(
            second
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .line_color,
            "red"
        );
        // Both directions use the actual saved signal, not copied values.
        second.appearance().get_value_untracked().update(|style| {
            let mut style = style.clone();
            style.thickness = "4".into();
            Some(style)
        });
        assert_eq!(saved.get_value_untracked().thickness, "4");
        assert_eq!(
            first
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .thickness,
            "4"
        );
        diagram.rename_style(&saved, "Renamed");
        assert!(!styles.get_value_untracked().contains_key("Shared"));
        assert!(styles.get_value_untracked().contains_key("Renamed"));
        assert_eq!(
            first
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .name,
            "Renamed"
        );
        assert_eq!(
            second
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .name,
            "Renamed"
        );
        diagram.set_figure_style(second.as_ref(), "");
        saved.update(|style| {
            let mut style = style.clone();
            style.line_color = "blue".into();
            Some(style)
        });
        assert_eq!(
            first
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .line_color,
            "blue"
        );
        let detached = second
            .appearance()
            .get_value_untracked()
            .get_value_untracked();
        assert!(detached.name.is_empty());
        assert_eq!(detached.line_color, "red");
        assert_eq!(detached.thickness, "4");
        diagram.set_figure_style(first.as_ref(), "Another");
        assert_eq!(styles.get_value_untracked().len(), 2);
        assert_eq!(
            styles.get_value_untracked()["Another"]
                .get_value_untracked()
                .line_color,
            "blue"
        );
        diagram.remove_figure(first.id());
        assert_eq!(styles.get_value_untracked().len(), 2);
    }
}
