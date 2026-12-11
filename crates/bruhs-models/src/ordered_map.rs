//! A small map that keeps insertion order.
//!
//! Replaces `indexmap::IndexMap` (indexmap 2) for the few short maps whose
//! order users see and save, such as a provider's environment rows. It
//! behaves like `IndexMap` where the app relies on it:
//!
//! - inserting an existing key replaces the value in place, so the key
//!   keeps its first position;
//! - equality ignores order (same keys with equal values), as `IndexMap`'s
//!   does; compare [`OrderedMap::as_slice`] for an order-sensitive check;
//! - serde writes a map in order and reads one in order, a repeated key
//!   keeping its first position and its last value.
//!
//! Entries live in one `Vec`, so lookups are linear: meant for tens of
//! entries, not thousands.

use std::borrow::Borrow;
use std::fmt;
use std::marker::PhantomData;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Key-value pairs in insertion order with unique keys.
#[derive(Clone)]
pub struct OrderedMap<K, V> {
    entries: Vec<(K, V)>,
}

impl<K, V> Default for OrderedMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> OrderedMap<K, V> {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
    /// The entries in order.
    pub fn as_slice(&self) -> &[(K, V)] {
        &self.entries
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> + ExactSizeIterator {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn iter_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = (&K, &mut V)> + ExactSizeIterator {
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator {
        self.entries.iter().map(|(k, _)| k)
    }
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> + ExactSizeIterator {
        self.entries.iter().map(|(_, v)| v)
    }
    /// The entry at `index`, in order.
    pub fn get_index(&self, index: usize) -> Option<(&K, &V)> {
        self.entries.get(index).map(|(k, v)| (k, v))
    }
    /// Swaps the positions of two entries. Panics when either is out of
    /// bounds.
    pub fn swap_indices(&mut self, a: usize, b: usize) {
        self.entries.swap(a, b);
    }
    /// Keeps the entries `keep` returns true for, in order.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        self.entries.retain_mut(|(k, v)| keep(k, v));
    }
}

impl<K: Eq, V> OrderedMap<K, V> {
    fn position<Q>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        self.entries.iter().position(|(k, _)| k.borrow() == key)
    }
    /// Sets `key`'s value and returns the old one. A new key goes last; an
    /// existing one keeps its position.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        match self.position(&key) {
            Some(index) => Some(std::mem::replace(&mut self.entries[index].1, value)),
            None => {
                self.entries.push((key, value));
                None
            }
        }
    }
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        self.position(key).map(|index| &self.entries[index].1)
    }
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        self.position(key).map(|index| &mut self.entries[index].1)
    }
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        self.position(key).is_some()
    }
    /// Removes `key`, keeping the order of the rest.
    pub fn shift_remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        self.position(key).map(|index| self.entries.remove(index).1)
    }
}

/// `map[key]`, panicking when `key` is absent (like `IndexMap`).
impl<K, V, Q> std::ops::Index<&Q> for OrderedMap<K, V>
where
    K: Eq + Borrow<Q>,
    Q: Eq + ?Sized,
{
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("OrderedMap: key not found")
    }
}

/// Same keys with equal values, in any order (like `IndexMap`).
impl<K: Eq, V: PartialEq> PartialEq for OrderedMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

impl<K: Eq, V: Eq> Eq for OrderedMap<K, V> {}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for OrderedMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K: Eq, V> FromIterator<(K, V)> for OrderedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut map = Self::new();
        map.extend(iter);
        map
    }
}

impl<K: Eq, V> Extend<(K, V)> for OrderedMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

impl<K: Eq, V, const N: usize> From<[(K, V); N]> for OrderedMap<K, V> {
    fn from(entries: [(K, V); N]) -> Self {
        entries.into_iter().collect()
    }
}

impl<K, V> IntoIterator for OrderedMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<'a, K, V> IntoIterator for &'a OrderedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = std::iter::Map<std::slice::Iter<'a, (K, V)>, fn(&'a (K, V)) -> (&'a K, &'a V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter().map(|(k, v)| (k, v))
    }
}

impl<K: Serialize, V: Serialize> Serialize for OrderedMap<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (k, v) in &self.entries {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

impl<'de, K: Deserialize<'de> + Eq, V: Deserialize<'de>> Deserialize<'de> for OrderedMap<K, V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MapVisitor<K, V>(PhantomData<(K, V)>);

        impl<'de, K: Deserialize<'de> + Eq, V: Deserialize<'de>> Visitor<'de> for MapVisitor<K, V> {
            type Value = OrderedMap<K, V>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                // The hint comes from the input: cap it rather than trust it.
                let mut map = OrderedMap::with_capacity(access.size_hint().unwrap_or(0).min(4096));
                while let Some((k, v)) = access.next_entry()? {
                    map.insert(k, v);
                }
                Ok(map)
            }
        }

        deserializer.deserialize_map(MapVisitor(PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_keeps_first_position_and_replaces_value() {
        let mut map = OrderedMap::new();
        assert_eq!(map.insert("b", 1), None);
        assert_eq!(map.insert("a", 2), None);
        assert_eq!(map.insert("b", 3), Some(1));
        assert_eq!(map.as_slice(), [("b", 3), ("a", 2)]);
        assert_eq!(map.get("a"), Some(&2));
        assert_eq!(map["b"], 3);
        assert!(map.contains_key("b"));
        assert_eq!(map.keys().copied().collect::<Vec<_>>(), ["b", "a"]);
    }

    #[test]
    fn removal_swaps_and_retain_keep_order() {
        let mut map: OrderedMap<_, _> = [("a", 1), ("b", 2), ("c", 3), ("d", 4)].into();
        assert_eq!(map.shift_remove("b"), Some(2));
        assert_eq!(map.shift_remove("x"), None);
        assert_eq!(map.as_slice(), [("a", 1), ("c", 3), ("d", 4)]);
        map.swap_indices(0, 2);
        assert_eq!(map.as_slice(), [("d", 4), ("c", 3), ("a", 1)]);
        map.retain(|_, v| *v != 3);
        assert_eq!(map.as_slice(), [("d", 4), ("a", 1)]);
        if let Some(v) = map.get_mut("a") {
            *v = 9;
        }
        assert_eq!(map.get_index(1), Some((&"a", &9)));
        map.clear();
        assert!(map.is_empty());
    }

    #[test]
    fn equality_ignores_order_like_indexmap() {
        let a: OrderedMap<_, _> = [("x", 1), ("y", 2)].into();
        let b: OrderedMap<_, _> = [("y", 2), ("x", 1)].into();
        let c: OrderedMap<_, _> = [("x", 1), ("y", 3)].into();
        assert_eq!(a, b);
        assert_ne!(a.as_slice(), b.as_slice());
        assert_ne!(a, c);
        assert_ne!(a, OrderedMap::from([("x", 1)]));
        assert_eq!(format!("{a:?}"), r#"{"x": 1, "y": 2}"#);
    }

    #[test]
    fn json_keeps_order_and_repeated_keys_keep_first_position() {
        let map: OrderedMap<String, u8> =
            serde_json::from_str(r#"{"z":1,"a":2,"z":3,"m":4}"#).unwrap();
        let entries: Vec<_> = map.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(entries, [("z", 3), ("a", 2), ("m", 4)]);
        assert_eq!(
            serde_json::to_string(&map).unwrap(),
            r#"{"z":3,"a":2,"m":4}"#
        );
        assert!(serde_json::from_str::<OrderedMap<String, u8>>("[]").is_err());
        let empty: OrderedMap<String, u8> = serde_json::from_str("{}").unwrap();
        assert!(empty.is_empty());
    }
}
