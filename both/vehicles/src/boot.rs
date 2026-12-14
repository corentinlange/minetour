//! The boot, a chest that goes with the vehicle: 27 slots in the car, 54 in
//! the minibus, opened by a right click on the back.
//!
//! What it holds is an attachment of the vehicle's entity, saved with it and
//! never sent to the clients. The vehicle answers `ENTITY_ITEMS` with it, and
//! the chest menu a player opens (`open_menu`) has its slots backed by that
//! handler (`back_mod_menu_slots`): the game moves the stacks itself, in a
//! transaction, so two players with the same boot open take from the same
//! slots and nothing is copied.
use crate::kind::{Kind, Spec};
use mod_api::{
    AttachedItems, AttachmentType, EntityRef, Holder, ITEM_STACKS, ItemResource,
    MenuSlotBackRefusal, MenuSlotPlace, PlayerRef, ServerHost, StackList,
};
use std::sync::{Mutex, MutexGuard};

/// Each vehicle's boot contents.
pub static CONTENTS: AttachmentType<StackList<ItemResource>> = AttachmentType {
    namespace: "vehicles",
    name: "boot",
    default: Vec::new,
    codec: Some(ITEM_STACKS),
    copy_on_death: false,
    sync: false,
};

/// How far from the back of its vehicle a player keeps the boot open.
pub const REACH: f64 = 8.0;

/// A single chest for the car, a double one for the minibus.
pub fn rows(kind: Kind) -> u8 {
    match kind {
        Kind::Car => 3,
        Kind::Minibus => 6,
    }
}

pub fn size(kind: Kind) -> usize {
    usize::from(rows(kind)) * 9
}

/// The menu's title.
pub fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Car => "Coffre de la voiture",
        Kind::Minibus => "Coffre du minibus",
    }
}

/// Whether `door` is the boot (the car's) or the tailgate (the minibus'):
/// the last door.
pub fn is_boot(spec: &Spec, door: usize) -> bool {
    door + 1 == spec.doors.len()
}

/// The middle of the back, in the vehicle's frame: where the boot is
/// reached from and its contents fall when it goes.
pub fn point(spec: &Spec) -> [f64; 3] {
    [0.0, 1.0, -spec.body.length / 2.0]
}

/// The boot of `vehicle` as an item handler. Stacks go up to the item's own
/// stack size, as in a chest.
pub fn handler(vehicle: EntityRef, kind: Kind) -> Option<AttachedItems> {
    AttachedItems::new(
        &CONTENTS,
        Holder::Entity(vehicle.id()),
        size(kind),
        99,
        |_| true,
    )
}

/// Shows the boot of `vehicle` in the slots of `player`'s chest menu
/// `window`: a click there moves what the boot holds. Done again, it shows
/// at once what another menu moved.
pub fn show(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    window: i32,
    vehicle: EntityRef,
    kind: Kind,
) -> Result<(), MenuSlotBackRefusal> {
    let places = (0..size(kind))
        .map(|slot| MenuSlotPlace::EntityItems {
            entity: vehicle,
            slot,
        })
        .collect();
    player.back_mod_menu_slots(host, window, places)
}

/// What a boot holds, slot by slot, without the empty ones.
pub fn held<R: Clone>(list: &StackList<R>) -> Vec<(R, u32)> {
    list.iter()
        .flatten()
        .filter(|(_, amount)| *amount > 0)
        .cloned()
        .collect()
}

/// Someone with a boot open: the player, the window of their menu and the
/// vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewer {
    pub player: u128,
    pub window: i32,
    pub vehicle: u32,
}

/// The boots open. Kept apart from the server's state: `menu_closed` may come
/// while it is locked, during a call to the game.
#[derive(Default)]
pub struct Viewers(Vec<Viewer>);

impl Viewers {
    /// A player has a menu open at a time: a new one replaces the last.
    pub fn opened(&mut self, viewer: Viewer) {
        self.0.retain(|v| v.player != viewer.player);
        self.0.push(viewer);
    }

    /// The menu `window` of `player` closed: the vehicle whose boot it was.
    pub fn closed(&mut self, player: u128, window: i32) -> Option<u32> {
        let i = self
            .0
            .iter()
            .position(|v| v.player == player && v.window == window)?;
        Some(self.0.remove(i).vehicle)
    }

    pub fn all(&self) -> Vec<Viewer> {
        self.0.clone()
    }

    pub fn of(&self, vehicle: u32) -> Vec<Viewer> {
        self.0
            .iter()
            .filter(|v| v.vehicle == vehicle)
            .copied()
            .collect()
    }

    /// Everyone with this vehicle's boot open, forgotten.
    pub fn take(&mut self, vehicle: u32) -> Vec<Viewer> {
        let gone = self.of(vehicle);
        self.0.retain(|v| v.vehicle != vehicle);
        gone
    }
}

static VIEWERS: Mutex<Viewers> = Mutex::new(Viewers(Vec::new()));

/// Never kept locked across a call to the game.
pub fn viewers() -> MutexGuard<'static, Viewers> {
    VIEWERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Closes `viewer`'s menu, if it is still the boot's.
pub fn close(host: &mut dyn ServerHost, viewer: Viewer) {
    if host.menu(viewer.player, viewer.window).is_some() {
        host.close_menu(viewer.player);
    }
}

/// The vehicle goes (picked up, killed): the menus on its boot close first,
/// then what it held falls at its back, as a chest minecart's does.
pub fn empty_out(host: &mut dyn ServerHost, vehicle: EntityRef, kind: Kind) {
    let open = viewers().take(vehicle.id());
    for viewer in open {
        close(host, viewer);
    }
    let (Some(level), Some(pos), Some(rot)) = (
        vehicle.level(&*host),
        vehicle.position(&*host),
        vehicle.rotation(&*host),
    ) else {
        return;
    };
    let back = crate::seats::to_world(point(kind.spec()), f64::from(rot[0]));
    let at = [pos[0] + back[0], pos[1] + back[1], pos[2] + back[2]];
    // Taken out before it falls: a stack can only be in one of the two.
    let list = match CONTENTS.remove(host, Holder::Entity(vehicle.id())) {
        Ok(Some(list)) => list,
        Ok(None) => return,
        Err(e) => {
            log::warn!("vehicles: emptying a boot: {e:?}");
            return;
        }
    };
    for (item, amount) in held(&list) {
        let Some(stack) = item.to_stack(amount) else {
            continue;
        };
        if let Err(e) = level.spawn_item(host, at[0], at[1], at[2], stack, 10) {
            log::warn!("vehicles: dropping a boot's stack: {e:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::{self, Aim, Ray};

    #[test]
    fn a_single_chest_for_the_car_a_double_one_for_the_minibus() {
        assert_eq!(size(Kind::Car), 27);
        assert_eq!(size(Kind::Minibus), 54);
        assert_eq!(title(Kind::Car), "Coffre de la voiture");
        assert_eq!(title(Kind::Minibus), "Coffre du minibus");
        assert_eq!(Kind::Car.spec().doors[4].name, "Coffre");
        assert_eq!(Kind::Minibus.spec().doors[3].name, "Hayon");
    }

    /// A look from `eye` towards `at`, in the vehicle's frame.
    fn look(eye: [f64; 3], at: [f64; 3]) -> Ray {
        let d = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        Ray {
            from: eye,
            dir: [d[0] / len, d[1] / len, d[2] / len],
        }
    }

    #[test]
    fn a_click_on_the_back_is_on_the_boot() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            let none = vec![false; spec.seats.len()];
            let behind = -spec.body.length / 2.0 - 2.0;
            let back = look([0.3, 1.6, behind], point(spec));
            // Sneaking or not, the boot shut or open (someone has it open).
            for (sneaking, open) in [(false, false), (true, false), (false, true)] {
                let mut doors = vec![false; spec.doors.len()];
                doors[spec.doors.len() - 1] = open;
                let Some((Aim::Door(door), _)) = seats::aim(spec, &none, &doors, &back, sneaking)
                else {
                    panic!("{kind:?}: the back missed");
                };
                assert!(is_boot(spec, door), "{kind:?}");
            }
            // The boot is reached from where its contents fall.
            let p = point(spec);
            let area = spec.doors[spec.doors.len() - 1].area;
            assert!(p[0] > area[0] && p[0] < area[3]);
            assert!(p[1] > area[1] && p[1] < area[4]);
            assert!((p[2] - area[2]).abs() < 0.6, "{kind:?}");
            // A side door is not the boot.
            assert!(!is_boot(spec, 0));
        }
    }

    #[test]
    fn it_is_saved_with_the_vehicle_and_never_sent() {
        assert!(!CONTENTS.sync && !CONTENTS.copy_on_death);
        let codec = CONTENTS.codec.as_ref().expect("a codec, to be saved");
        let saved = (codec.encode)(&Vec::new()).expect("an empty boot saves");
        assert_eq!((codec.decode)(&saved).map(|list| list.len()), Ok(0));
        // A vehicle saved before it had a boot.
        assert_eq!(
            (codec.decode)(&mod_api::Compound::new()).map(|list| list.len()),
            Ok(0)
        );
    }

    #[test]
    fn its_contents_fall_without_the_empty_slots() {
        let list: StackList<&str> = vec![
            Some(("diamond", 3)),
            None,
            Some(("stone", 64)),
            Some(("air", 0)),
        ];
        assert_eq!(held(&list), vec![("diamond", 3), ("stone", 64)]);
        assert!(held::<&str>(&Vec::new()).is_empty());
    }

    #[test]
    fn viewers_come_and_go() {
        let mut v = Viewers::default();
        let a = Viewer {
            player: 1,
            window: 4,
            vehicle: 10,
        };
        let b = Viewer {
            player: 2,
            window: 7,
            vehicle: 10,
        };
        let c = Viewer {
            player: 3,
            window: 2,
            vehicle: 11,
        };
        v.opened(a);
        v.opened(b);
        v.opened(c);
        assert_eq!(v.of(10), vec![a, b]);
        // Another window of the same player is not that boot.
        assert_eq!(v.closed(1, 5), None);
        assert_eq!(v.closed(1, 4), Some(10));
        assert_eq!(v.of(10), vec![b]);
        // A player opening another boot leaves the first.
        let b2 = Viewer {
            window: 8,
            vehicle: 11,
            ..b
        };
        v.opened(b2);
        assert!(v.of(10).is_empty());
        // The vehicle goes: everyone on it is closed.
        assert_eq!(v.take(11), vec![c, b2]);
        assert!(v.all().is_empty());
    }
}
