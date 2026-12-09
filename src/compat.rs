//! A bridge to the handle API of the newer game builds: keys and the inventory are reached through handles there
//! (`vanilla_key_mapping`, `mod_key_mapping`, `PlayerRef::with_inventory`). These helpers offer the old name-based
//! calls with the same behaviour, so the rest of the mod reads as before. (After Sunrise Tweaks' `compat.rs`.)

use mod_api::*;

/// The key calls as they were on the client host, by name rather than through handles.
pub trait InputCompat {
    /// Whether the key a vanilla mapping (`key.attack`, `key.use`…) is bound to is really held (`Ok(Some(..))` as
    /// before).
    fn mapping_physical_down(&self, name: &str) -> Result<Option<bool>, MappingError>;
    /// Takes one click of one of the mod's own keys.
    fn consume_click(&mut self, owner: &str, id: &str) -> bool;
    /// Whether one of the mod's own keys is held.
    fn is_down(&self, owner: &str, id: &str) -> bool;
}

impl InputCompat for dyn ClientHost + '_ {
    fn mapping_physical_down(&self, name: &str) -> Result<Option<bool>, MappingError> {
        let mapping = self.vanilla_key_mapping(name)?;
        mapping.physical_down(self).map(Some)
    }

    fn consume_click(&mut self, owner: &str, id: &str) -> bool {
        match self.mod_key_mapping(owner, id) {
            Ok(mapping) => mapping.consume_click(self).unwrap_or(false),
            Err(_) => false,
        }
    }

    fn is_down(&self, owner: &str, id: &str) -> bool {
        self.mod_key_mapping(owner, id).and_then(|m| m.is_down(self)).unwrap_or(false)
    }
}

/// The inventory as before: a list of the filled slots (slot, stack), and nothing at all when a stack in it can't be
/// read (the server then reads the inventory menu slot by slot).
pub trait InventoryCompat {
    fn inventory_slots(self, host: &dyn Host) -> Option<Vec<(u32, ItemStack)>>;
}

impl InventoryCompat for PlayerRef {
    fn inventory_slots(self, host: &dyn Host) -> Option<Vec<(u32, ItemStack)>> {
        self.with_inventory(host, |view| {
            view.iter().map(|(slot, stack)| stack.project().map(|stack| (slot, stack))).collect::<Option<Vec<_>>>()
        })
        .flatten()
    }
}

/// `LevelRef::clip` as it was before build 814d486: the hit, or nothing (a miss, or a ray into unloaded chunks).
/// Block shapes are read with the empty collision context, as the old call did.
pub trait ClipCompat {
    fn clip_old(self, host: &dyn Host, from: [f64; 3], to: [f64; 3], block: ClipBlock, fluid: ClipFluid) -> Option<ClipHit>;
}

impl ClipCompat for LevelRef {
    fn clip_old(self, host: &dyn Host, from: [f64; 3], to: [f64; 3], block: ClipBlock, fluid: ClipFluid) -> Option<ClipHit> {
        match self.clip(host, from, to, block, fluid, CollisionContext::Empty) {
            Ok(ClipOutcome::Hit(hit)) => Some(hit),
            _ => None,
        }
    }
}
