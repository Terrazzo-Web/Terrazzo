use terrazzo::prelude::XSignal;

use super::super::figure::figure_id::FigureID;

#[derive(Clone, Debug)]
pub(super) struct FigureSignal {
    pub(super) id: FigureID,
    pub(super) revision: XSignal<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FigureRow {
    pub(super) id: FigureID,
    pub(super) kind: &'static str,
    pub(super) details: Option<String>,
}
