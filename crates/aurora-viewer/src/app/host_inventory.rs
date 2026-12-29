//! Live guards for the remote inventory's personal-tree move preflight.
//! Refresh only on inventory reads, never by scanning the entire tree.
use super::App;
use crate::world::{
    appearance,
    inventory::{FetchState, actions},
};
use std::collections::HashSet;
use uuid::Uuid;

impl App {
    pub(super) fn hosted_inventory_guards(&self) -> HashSet<Uuid> {
        let inv = &self.world.inventory;
        if self.settings.rlva_enabled
            || inv.owner.is_nil()
            || inv.owner != self.world.agent_id
            || self.inventory_ui.pending.is_some()
            || inv.undo.busy()
            || self.world.objects.index_of_uuid(&self.world.agent_id).is_none()
            || !appearance::cof(inv)
                .and_then(|id| inv.folders.get(&id))
                .is_some_and(|folder| folder.state == FetchState::Fetched)
        {
            // A nil guard denies all moves while the avatar or COF loads.
            return HashSet::from([Uuid::nil()]);
        }

        // Desktop actions::move_selection and ui/inventory/delete.rs
        // check the active outfit, attached items and active gestures.
        // Remote moves never detach or deactivate anything automatically.
        let mut worn = crate::ui::appearance::items::worn_items(&self.world);
        worn.extend(self.world.active_gestures.iter().copied());
        worn.extend(appearance::base(inv));
        if let Some(cof) = appearance::cof(inv) {
            // Also cover pending links that have not resolved or attached yet.
            worn.extend(
                appearance::folder_links(inv, cof)
                    .into_iter()
                    .map(|link| link.target)
                    .filter(|id| !id.is_nil()),
            );
        }
        let mut blocked = actions::worn_ancestors(inv, &worn);
        blocked.extend(self.settings.inventory.protected.iter().copied());
        blocked.extend(inv.listing_holds.active.iter().copied());
        blocked.remove(&Uuid::nil());
        blocked
    }
}
