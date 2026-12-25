use std::collections::BTreeMap;
use std::rc::Rc;

use terrazzo::prelude::XSignal;

use super::figure::Figure;
use super::figure::FigureID;

pub struct Figures {
    figures: BTreeMap<FigureID, XSignal<Rc<dyn Figure>>>,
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

    pub fn remove(&mut self, id: FigureID) -> Option<XSignal<Rc<dyn Figure>>> {
        self.figures.remove(&id)
    }
}

impl std::fmt::Debug for Figures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Figures")
            .field("count", &self.figures.len())
            .finish()
    }
}
