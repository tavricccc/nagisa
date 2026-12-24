//! 跨幀記住算過的東西：這一幀沒用到的就丟掉，所以不會越積越多。
use eframe::egui::{self, cache::CacheTrait, util::hash};
use std::any::Any;
use std::collections::HashMap;
use std::hash::Hash;

struct Memo<V> {
    frame: u32,
    kept: HashMap<u64, (u32, V)>,
}

impl<V> Default for Memo<V> {
    fn default() -> Self {
        Self { frame: 0, kept: HashMap::new() }
    }
}

impl<V: Send + Sync + 'static> CacheTrait for Memo<V> {
    fn update(&mut self) {
        let now = self.frame;
        self.kept.retain(|_, (used, _)| *used == now);
        self.frame = now.wrapping_add(1);
    }

    fn len(&self) -> usize {
        self.kept.len()
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// `key` 和上一幀一樣就直接拿上次的結果。`key` 要包含所有會影響結果的東西。
pub fn memo<V: Clone + Send + Sync + 'static>(ctx: &egui::Context, key: impl Hash, make: impl FnOnce() -> V) -> V {
    // 不同用途就算結果型別一樣也不能撞在一起，所以由呼叫端在 key 裡放名稱。
    let key = hash(key);
    let found = ctx.memory_mut(|m| {
        let memo = m.caches.cache::<Memo<V>>();
        let frame = memo.frame;
        memo.kept.get_mut(&key).map(|(used, value)| {
            *used = frame;
            value.clone()
        })
    });
    // 計算時不能鎖著 egui 的記憶體：排版本身也要用到它。
    found.unwrap_or_else(|| {
        let value = make();
        ctx.memory_mut(|m| {
            let memo = m.caches.cache::<Memo<V>>();
            memo.kept.insert(key, (memo.frame, value.clone()));
        });
        value
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_across_frames_and_forgets_what_is_unused() {
        let ctx = egui::Context::default();
        let mut made = 0;
        let mut frame = |key: Option<u32>| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                if let Some(k) = key {
                    assert_eq!(memo(ctx, ("t", k), || { made += 1; k * 2 }), k * 2);
                }
            });
        };
        frame(Some(1));
        frame(Some(1));
        frame(Some(2));
        frame(None);
        frame(Some(2));
        assert_eq!(made, 3, "1、2，以及隔了一幀沒用後重算的 2");
        assert_eq!(ctx.memory_mut(|m| m.caches.cache::<Memo<u32>>().len()), 1);
    }
}
