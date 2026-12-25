use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ID<K: IdKind + ?Sized>(u64, PhantomData<Box<K>>);

impl<K: IdKind + ?Sized> ID<K> {
    pub fn next(&mut self) -> Self {
        self.0 += 1;
        *self
    }
}

impl<K: IdKind + ?Sized> std::fmt::Display for ID<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", K::kind(), self.0)
    }
}

pub trait IdKind {
    fn kind() -> &'static str;
}
