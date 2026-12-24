/// Stable identity of one figure instance, including overlapping duplicates.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FigureID(u64);
