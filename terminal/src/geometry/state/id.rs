use std::marker::PhantomData;

pub struct ID<K: IdKind + ?Sized>(u64, PhantomData<Box<K>>);

impl<K: IdKind + ?Sized> ID<K> {
    pub const fn new() -> Self {
        Self(0, PhantomData)
    }

    pub const fn number(self) -> u64 {
        self.0
    }

    pub fn next(&mut self) -> Self {
        self.0 += 1;
        *self
    }
}

impl<K: IdKind + ?Sized> Default for ID<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: IdKind + ?Sized> Clone for ID<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: IdKind + ?Sized> Copy for ID<K> {}

impl<K: IdKind + ?Sized> std::fmt::Debug for ID<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(K::kind()).field("id", &self.0).finish()
    }
}

impl<K: IdKind + ?Sized> std::fmt::Display for ID<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", K::kind(), self.0)
    }
}

impl<K: IdKind + ?Sized> PartialEq for ID<K> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<K: IdKind + ?Sized> Eq for ID<K> {}

impl<K: IdKind + ?Sized> PartialOrd for ID<K> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<K: IdKind + ?Sized> Ord for ID<K> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        Ord::cmp(&self.0, &other.0)
    }
}

impl<K: IdKind + ?Sized> std::hash::Hash for ID<K> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.0, state);
    }
}

pub trait IdKind {
    fn kind() -> &'static str;
}
