fn voicechat_hud(
    game: &mut crate::game::Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
    corners: &mut horizon_client::extras_hud::Corners,
) {
    use horizon_client::extras::Corner;
    use voice_chat::engine as vc;
    if !game.on(vc::ID) {
        return;
    }
    if game.native_corner_shown(Corner::TopLeft) {
        if let Some(group) = vc::hud_group() {
            let icon = group
                .icon
                .filter(|&name| game.gui_sprite_pixels(name).is_some());
            let icon_w = if icon.is_some() { 12.0 } else { 0.0 };
            let w = icon_w + game.native_text_width(batch, &group.text) + 4.0;
            let (x, y) = corners.place(Corner::TopLeft, w, 12.0);
            game.native_fill(batch, [x, y, w, 12.0], 0x9000_0000);
            if let Some(name) = icon {
                game.native_sprite(
                    batch,
                    name,
                    [0.0, 0.0, 16.0, 16.0],
                    [x + 1.0, y + 1.0, 10.0, 10.0],
                    None,
                );
            }
            game.native_text(
                batch,
                &group.text,
                [x + icon_w + 2.0, y + 2.0],
                group.rgb | 0xFF00_0000,
                true,
            );
        }
    }
    if !game.native_corner_shown(Corner::BottomLeft) {
        return;
    }
    for line in vc::hud() {
        let icon = line
            .icon
            .filter(|&name| game.gui_sprite_pixels(name).is_some());
        let icon_w = if icon.is_some() { 12.0 } else { 0.0 };
        let w = icon_w + game.native_text_width(batch, &line.text) + 4.0;
        let (x, y) = corners.place(Corner::BottomLeft, w, 12.0);
        game.native_fill(batch, [x, y, w, 12.0], 0x9000_0000);
        if let Some(name) = icon {
            game.native_sprite(
                batch,
                name,
                [0.0, 0.0, 16.0, 16.0],
                [x + 1.0, y + 1.0, 10.0, 10.0],
                None,
            );
        }
        game.native_text(
            batch,
            &line.text,
            [x + icon_w + 2.0, y + 2.0],
            line.rgb | 0xFF00_0000,
            true,
        );
    }
}
