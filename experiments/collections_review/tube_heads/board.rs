//! Indexed minima for the independent Rust scheduling measurement.
//! The ordering keys are rank and tie. The slot is only a back link.
pub type Head = (i64, u64, usize);
pub type Heads = [Option<Head>; 3];

pub fn before(a: Head, b: Head) -> bool {
    (a.0, a.1) < (b.0, b.1)
}

#[derive(Default)]
pub struct Queue {
    items: Vec<Head>,
    places: Vec<usize>,
}

impl Queue {
    pub fn grow(&mut self, n: usize) -> Option<()> {
        if n < self.places.len() {
            return None;
        }
        while n > self.places.len() {
            self.places.push(usize::MAX);
        }
        Some(())
    }

    fn exchange(&mut self, a: usize, b: usize) {
        self.items.swap(a, b);
        self.places[self.items[a].2] = a;
        self.places[self.items[b].2] = b;
    }

    fn rise(&mut self, mut i: usize) {
        while i > 0 {
            let parent = (i - 1) / 2;
            if !before(self.items[i], self.items[parent]) {
                break;
            }
            self.exchange(i, parent);
            i = parent;
        }
    }

    fn sink(&mut self, mut i: usize) {
        let n = self.items.len();
        while i < n / 2 {
            let mut j = 2 * i + 1;
            if j + 1 < n && before(self.items[j + 1], self.items[j]) {
                j += 1;
            }
            if !before(self.items[j], self.items[i]) {
                break;
            }
            self.exchange(i, j);
            i = j;
        }
    }

    pub fn set(&mut self, slot: usize, next: Option<Head>) -> Option<()> {
        if next.is_some_and(|h| h.2 != slot) {
            return None;
        }
        let at = *self.places.get(slot)?;
        if at != usize::MAX {
            let prev = *self.items.get(at)?;
            if prev.2 != slot {
                return None;
            }
            if next == Some(prev) {
                return Some(());
            }
            self.items.swap_remove(at);
            self.places[slot] = usize::MAX;
            if at < self.items.len() {
                self.places[self.items[at].2] = at;
                self.rise(at);
                self.sink(at);
            }
        }
        if let Some(h) = next {
            self.places[slot] = self.items.len();
            self.items.push(h);
            self.rise(self.items.len() - 1);
        }
        Some(())
    }

    pub fn least(&self) -> Option<Option<Head>> {
        if self
            .items
            .first()
            .is_some_and(|h| self.places.get(h.2) != Some(&0))
        {
            return None;
        }
        Some(self.items.first().copied())
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn changes_match_an_ordered_set_at_every_step() {
        let mut state = 0x49bcc8a0d4u64;
        for n in [1, 2, 3, 5, 16, 63, 128] {
            let mut q = Queue::default();
            let mut at = vec![None; n];
            let mut expected = BTreeSet::new();
            for turn in 0..2048 {
                let active = (turn + 1).min(n);
                q.grow(active).unwrap();
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let slot = (state >> 32) as usize % active;
                if let Some(old) = at[slot].take() {
                    assert!(expected.remove(&old));
                }
                if state & 3 != 0 {
                    let h = (
                        ((state >> 7) % 9) as i64 - 4,
                        ((state >> 17) % 3) * n as u64 + slot as u64,
                        slot,
                    );
                    assert!(expected.insert(h));
                    at[slot] = Some(h);
                }
                q.set(slot, at[slot]).unwrap();
                q.set(slot, at[slot]).unwrap();
                assert_eq!(q.least().unwrap(), expected.first().copied());
                assert_eq!(q.count(), expected.len());
                for (i, &h) in q.items.iter().enumerate() {
                    assert_eq!(q.places[h.2], i);
                    assert_eq!(at[h.2], Some(h));
                    if i != 0 {
                        assert!(q.items[(i - 1) / 2] <= h);
                    }
                }
            }
            for h in expected {
                assert_eq!(q.least(), Some(Some(h)));
                q.set(h.2, None).unwrap();
            }
            assert_eq!(q.least(), Some(None));
            assert_eq!(q.places, vec![usize::MAX; n]);
        }
    }

    #[test]
    fn reject_bad_places_and_mismatched_updates() {
        let mut q = Queue::default();
        q.grow(2).unwrap();
        let h = Some((i64::MAX, u64::MAX, 1));
        assert_eq!(q.grow(1), None);
        assert_eq!(q.set(0, h), None);
        assert_eq!(q.set(2, None), None);
        q.set(1, h).unwrap();
        assert_eq!(q.least(), Some(h));
        q.places[0] = 0;
        assert_eq!(q.set(0, None), None);
        q.places[1] = 1;
        assert_eq!(q.least(), None);
        assert_eq!(q.set(1, h), None);
    }
}
