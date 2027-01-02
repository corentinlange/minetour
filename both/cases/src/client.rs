//! The client's half: the right click on a case in the inventory, and the
//! tooltip.
use crate::{OPEN, SIZES, size_of};
use mod_api::{
    ClientHost, ContainerMouseInput, ContainerMouseInputPreEvent, Flow, ItemTooltipEvent,
    MenuSlotKind, PayloadBytes, PayloadId, Text,
};

const RIGHT: i32 = 1;

/// A right click with nothing held, on a case in the player's own slots,
/// asks for it to be opened instead of picking it up.
pub fn pressed(host: &mut dyn ClientHost, event: &ContainerMouseInputPreEvent) -> Flow {
    let menu = event.menu;
    if !matches!(
        event.input,
        ContainerMouseInput::Button {
            button: RIGHT,
            pressed: true
        }
    ) || menu.carried(&*host) != Some(None)
    {
        return Flow::Continue;
    }
    let Some(slot) = menu.hovered_slot(&*host) else {
        return Flow::Continue;
    };
    let case = menu.slot(&*host, slot).flatten();
    let kind = menu
        .slot_kinds(&*host)
        .and_then(|kinds| kinds.get(slot).copied());
    let (Some(_), Some(MenuSlotKind::Player(index))) =
        (case.and_then(|stack| size_of(stack.item())), kind)
    else {
        return Flow::Continue;
    };
    let ask = PayloadBytes(vec![index as u8]);
    if let Err(e) = host.send_payload_to_server(&PayloadId(OPEN.into()), ask) {
        log::warn!("cases: not asked to open: {e:?}");
        return Flow::Continue;
    }
    Flow::Cancel
}

/// The game itself lists what is in the case.
pub fn tooltip(event: &mut ItemTooltipEvent<'_>) {
    let Some(size) = size_of(event.stack.item()) else {
        return;
    };
    let mut line = |text: String, colour: &str| {
        let mut text = Text::literal(text);
        text.style.color = Some(colour.to_owned());
        event.lines.push((text, u32::MAX));
    };
    line(format!("{} places", SIZES[size].1), "gray");
    line(
        "Clic droit : l'ouvrir, même dans l'inventaire".into(),
        "dark_gray",
    );
    line(
        "Accroupi + clic droit : poser par terre".into(),
        "dark_gray",
    );
}
