use std::any::Any;
use std::collections::BTreeMap;

use terrazzo::prelude::XElement;
use terrazzo::prelude::XSignal;

use crate::geometry::state::diagram::Diagram;

use super::id::IdKind;
use super::point::PointID;

pub mod circle;
pub mod line;
pub mod segment;

pub type FigureID = super::id::ID<dyn Figure>;

pub trait Figure: Any + std::fmt::Debug {
    /// Unique ID for the Figure
    fn id(&self) -> FigureID;

    /// Display/grouping label, for example "Line", "Segment", "Circle", or "Rectangle".
    fn kind(&self) -> &'static str;

    /// The diagram owning the Figure.
    fn diagram(&self) -> &Diagram;

    /// List of points that define the Figure
    fn points(&self) -> &[PointID];

    /// Render from current point positions, clipping to the current viewport.
    fn render(&self) -> XElement;
}

impl IdKind for dyn Figure {
    fn kind() -> &'static str {
        "Figure"
    }
}

pub struct Figures {
    figures: BTreeMap<FigureID, XSignal<Box<dyn Figure>>>,
    next_id: FigureID,
}

impl Figures {
    pub const fn new() -> Self {
        Self {
            figures: BTreeMap::new(),
            next_id: FigureID::new(),
        }
    }
}

impl Default for Figures {
    fn default() -> Self {
        Self::new()
    }
}

impl Figures {
    pub fn add<F: Figure>(
        &mut self,
        figure: impl FnOnce(FigureID) -> F,
    ) -> XSignal<Box<dyn Figure>> {
        let id = self.next_id.next();
        let figure: XSignal<Box<dyn Figure>> =
            XSignal::new(format!("Figure:{id}"), Box::new(figure(id)));
        self.figures.insert(id, figure.clone());
        return figure;
    }

    pub fn remove(&mut self, id: FigureID) -> Option<XSignal<Box<dyn Figure>>> {
        self.figures.remove(&id)
    }
}
