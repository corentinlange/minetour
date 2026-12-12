//! The phone on screen: what to draw where, and what each place does when
//! clicked. Built as a plain list from the phone's state, so drawing and
//! clicking always agree, and it can be tested without a game.
use crate::clock::Local;
use crate::proto::Album;
use std::collections::HashSet;

/// `[x, y, width, height]` in GUI pixels.
pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Home,
    /// `pick` is the player a photo is being chosen for.
    Gallery {
        scroll: usize,
        pick: Option<(u128, String)>,
    },
    Photo {
        id: u32,
        full: bool,
        confirm: bool,
    },
    /// `photo` is the one being sent, if any.
    Contacts {
        photo: Option<u32>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Camera,
    Gallery,
    Contacts,
    Home,
    Back,
    Thumb(u32),
    Prev,
    Next,
    Send,
    Delete,
    Full,
    Contact(u128),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Fill(u32),
    Gradient(u32, u32),
    Text {
        text: String,
        color: u32,
        centred: bool,
    },
    /// A whole dynamic texture of that size.
    Sprite {
        name: String,
        size: [f32; 2],
    },
    /// An item's icon, 16 pixels.
    Item(&'static str),
    /// Clicks and drawing outside `rect` are cut until `Unclip`.
    Clip,
    Unclip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub rect: Rect,
    pub paint: Paint,
    pub click: Option<Click>,
}

/// What the phone shows.
pub struct View<'a> {
    pub album: &'a Album,
    pub page: &'a Page,
    /// The GUI's size.
    pub size: [f32; 2],
    /// 0 hidden below the screen, 1 all the way up.
    pub slide: f32,
    pub now: Local,
    /// Photos with a thumbnail ready.
    pub thumbs: &'a HashSet<u32>,
    /// The photo in the big picture texture.
    pub shown: Option<u32>,
}

pub const THUMB_TEXTURE: &str = "smartphone:thumb";
pub const PHOTO_TEXTURE: &str = "smartphone:photo";
const WHITE: u32 = 0xffff_ffff;
const GREY: u32 = 0xffb8_bcc8;
const RED: u32 = 0xffe5_3935;
const BUTTON: u32 = 0x40ff_ffff;
const HEADER: f32 = 18.0;

pub fn thumb_texture(id: u32) -> String {
    format!("{THUMB_TEXTURE}/{id}")
}

/// Where the phone is: bottom right, the height of the GUI or less.
pub fn phone_rect(size: [f32; 2], slide: f32) -> Rect {
    let height = (size[1] - 24.0).clamp(150.0, 300.0).floor();
    let width = (height * 0.52).floor();
    let x = if size[0] > width + 60.0 {
        size[0] - width - 24.0
    } else {
        ((size[0] - width) / 2.0).floor()
    };
    let up = 1.0 - (1.0 - slide.clamp(0.0, 1.0)).powi(3);
    let y = size[1] - height - 12.0 + ((1.0 - up) * (height + 24.0)).floor();
    [x, y, width, height]
}

/// The screen inside the phone.
pub fn screen_rect(phone: Rect) -> Rect {
    [
        phone[0] + 6.0,
        phone[1] + 18.0,
        phone[2] - 12.0,
        phone[3] - 36.0,
    ]
}

/// How many rows of the gallery fit, and how many there are.
pub fn gallery_rows(screen: Rect, photos: usize) -> (usize, usize) {
    let (_, h) = thumb_size(screen);
    let room = screen[3] - 12.0 - HEADER - 3.0;
    (
        ((room / (h + 3.0)).floor() as usize).max(1),
        photos.div_ceil(2),
    )
}

fn thumb_size(screen: Rect) -> (f32, f32) {
    let w = ((screen[2] - 9.0) / 2.0).floor();
    (w, (w * 9.0 / 16.0).floor())
}

pub fn build(view: &View) -> Vec<Widget> {
    let mut b = Builder::default();
    let phone = phone_rect(view.size, view.slide);
    let screen = screen_rect(phone);
    let [x, y, w, h] = phone;

    // The body, its corners cut by a pixel or two.
    b.fill([x + 2.0, y, w - 4.0, h], 0xff0e_0e11);
    b.fill([x, y + 2.0, w, h - 4.0], 0xff0e_0e11);
    b.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xff1f_2026);
    // Speaker and front camera.
    b.fill([x + w / 2.0 - 12.0, y + 8.0, 24.0, 2.0], 0xff3a_3c44);
    b.fill([x + w / 2.0 + 16.0, y + 7.0, 4.0, 4.0], 0xff2a_2c34);
    // The home button.
    let home = [x + w / 2.0 - 7.0, y + h - 14.0, 14.0, 10.0];
    b.fill(home, 0xff2c_2e36);
    b.fill([home[0] + 2.0, home[1] + 2.0, 10.0, 6.0], 0xff1f_2026);
    b.click(home, Click::Home);

    b.gradient(screen, 0xff23_3e8a, 0xffc0_6e7e);
    b.push(screen, Paint::Clip, None);
    status_bar(&mut b, screen, view);
    let content = [screen[0], screen[1] + 11.0, screen[2], screen[3] - 11.0];
    match view.page {
        Page::Home => home_page(&mut b, content, view),
        Page::Gallery { scroll, pick } => gallery(&mut b, content, view, *scroll, pick),
        Page::Photo { id, confirm, .. } => photo(&mut b, content, view, *id, *confirm),
        Page::Contacts { photo } => contacts(&mut b, content, view, *photo),
    }
    b.push(screen, Paint::Unclip, None);

    if let Page::Photo { id, full: true, .. } = view.page {
        full_screen(&mut b, view, *id);
    }
    b.0
}

fn status_bar(b: &mut Builder, screen: Rect, view: &View) {
    let [x, y, w, _] = screen;
    b.fill([x, y, w, 11.0], 0x5500_0000);
    b.text(
        [x + 3.0, y + 2.0, 40.0, 9.0],
        &view.now.time(),
        WHITE,
        false,
    );
    // Battery.
    b.fill([x + w - 15.0, y + 3.0, 11.0, 5.0], GREY);
    b.fill([x + w - 4.0, y + 4.0, 1.0, 3.0], GREY);
    b.fill([x + w - 14.0, y + 4.0, 7.0, 3.0], 0xff4c_af50);
    let new = view.album.new_photos();
    if new > 0 {
        let label = new.min(99).to_string();
        let width = 6.0 * label.len() as f32 + 3.0;
        let badge = [x + w - 19.0 - width, y + 1.0, width, 9.0];
        b.fill(badge, RED);
        b.text(badge, &label, WHITE, true);
    }
}

fn header(b: &mut Builder, content: Rect, title: &str) {
    let [x, y, w, _] = content;
    let back = [x, y, 18.0, HEADER];
    b.fill([x, y, w, HEADER], 0x3300_0000);
    b.text(back, "<", WHITE, true);
    b.click(back, Click::Back);
    b.text([x + 18.0, y + 5.0, w - 20.0, 9.0], title, WHITE, false);
}

fn home_page(b: &mut Builder, content: Rect, view: &View) {
    let [x, y, w, h] = content;
    b.text([x, y + 16.0, w, 9.0], &view.now.time(), WHITE, true);
    b.text([x, y + 28.0, w, 9.0], &view.now.date(), GREY, true);

    let apps = [
        (Click::Camera, "minecraft:spyglass", 0xfff5_7c00, "Photo"),
        (Click::Gallery, "minecraft:painting", 0xff1e_88e5, "Galerie"),
        (
            Click::Contacts,
            "minecraft:player_head",
            0xff43_a047,
            "Contacts",
        ),
    ];
    let column = w / 3.0;
    let top = y + h - 52.0;
    // The dock behind the apps.
    b.fill([x + 3.0, top - 5.0, w - 6.0, 46.0], 0x3000_0000);
    for (i, (click, item, colour, label)) in apps.into_iter().enumerate() {
        let tile = [
            (x + column * i as f32 + column / 2.0 - 13.0).floor(),
            top,
            26.0,
            26.0,
        ];
        b.fill([tile[0] + 1.0, tile[1], 24.0, 26.0], colour);
        b.fill([tile[0], tile[1] + 1.0, 26.0, 24.0], colour);
        b.push(
            [tile[0] + 5.0, tile[1] + 5.0, 16.0, 16.0],
            Paint::Item(item),
            None,
        );
        let new = view.album.new_photos();
        if click == Click::Gallery && new > 0 {
            let badge = [tile[0] + 19.0, tile[1] - 3.0, 10.0, 10.0];
            b.fill(badge, RED);
            b.text(badge, &new.min(9).to_string(), WHITE, true);
        }
        b.text(
            [x + column * i as f32, top + 29.0, column, 9.0],
            label,
            WHITE,
            true,
        );
        b.click([tile[0] - 4.0, tile[1] - 4.0, 34.0, 44.0], click);
    }
}

fn gallery(
    b: &mut Builder,
    content: Rect,
    view: &View,
    scroll: usize,
    pick: &Option<(u128, String)>,
) {
    let title = match pick {
        Some((_, name)) => format!("Pour {name}"),
        None => format!("Galerie ({})", view.album.photos.len()),
    };
    header(b, content, &title);
    let [x, y, w, _] = content;
    let photos = &view.album.photos;
    if photos.is_empty() {
        b.text([x, y + 50.0, w, 9.0], "Aucune photo.", WHITE, true);
        b.text([x, y + 62.0, w, 9.0], "Ouvre Photo pour", GREY, true);
        b.text([x, y + 72.0, w, 9.0], "en prendre une !", GREY, true);
        return;
    }
    let (tw, th) = thumb_size(content);
    let top = y + HEADER + 3.0;
    for (i, photo) in photos.iter().enumerate().skip(scroll * 2) {
        let row = (i / 2 - scroll) as f32;
        let at = [
            x + 3.0 + (i % 2) as f32 * (tw + 3.0),
            top + row * (th + 3.0),
            tw,
            th,
        ];
        if at[1] > content[1] + content[3] {
            break;
        }
        if view.thumbs.contains(&photo.id) {
            let size = [crate::image::THUMB.0 as f32, crate::image::THUMB.1 as f32];
            b.push(
                at,
                Paint::Sprite {
                    name: thumb_texture(photo.id),
                    size,
                },
                None,
            );
        } else {
            b.fill(at, 0x6000_0000);
            b.text(at, "...", GREY, true);
        }
        if photo.new {
            b.fill([at[0] + tw - 7.0, at[1] + 2.0, 5.0, 5.0], RED);
        }
        b.click(at, Click::Thumb(photo.id));
    }
}

fn photo(b: &mut Builder, content: Rect, view: &View, id: u32, confirm: bool) {
    let album = &view.album.photos;
    let Some(at) = album.iter().position(|p| p.id == id) else {
        header(b, content, "Photo");
        return;
    };
    let entry = &album[at];
    header(b, content, &entry.author);
    let [x, y, w, h] = content;
    let pw = w - 6.0;
    let picture = [x + 3.0, y + HEADER + 4.0, pw, (pw * 9.0 / 16.0).floor()];
    if view.shown == Some(id) {
        let size = [crate::image::PHOTO.0 as f32, crate::image::PHOTO.1 as f32];
        b.push(
            picture,
            Paint::Sprite {
                name: PHOTO_TEXTURE.into(),
                size,
            },
            Some(Click::Full),
        );
    } else {
        b.fill(picture, 0x6000_0000);
        b.text(picture, "Chargement...", GREY, true);
    }
    let mut line = picture[1] + picture[3] + 4.0;
    let when = crate::clock::local(entry.taken).short();
    b.text([x + 3.0, line, w - 6.0, 9.0], &when, GREY, false);
    line += 11.0;
    if !entry.sent_to.is_empty() {
        b.text([x + 3.0, line, w - 6.0, 9.0], "Envoyée à :", GREY, false);
        line += 10.0;
        for name in entry.sent_to.iter().take(3) {
            b.text([x + 6.0, line, w - 9.0, 9.0], name, WHITE, false);
            line += 10.0;
        }
    }

    let bottom = y + h - 20.0;
    let half = ((w - 9.0) / 2.0).floor();
    if at > 0 {
        b.button([x + 3.0, bottom - 18.0, 20.0, 14.0], "<", Click::Prev);
    }
    if at + 1 < album.len() {
        b.button([x + w - 23.0, bottom - 18.0, 20.0, 14.0], ">", Click::Next);
    }
    b.button([x + 3.0, bottom, half, 16.0], "Envoyer", Click::Send);
    let delete = if confirm { "Sûr ?" } else { "Supprimer" };
    b.button([x + 6.0 + half, bottom, half, 16.0], delete, Click::Delete);
}

fn contacts(b: &mut Builder, content: Rect, view: &View, photo: Option<u32>) {
    header(
        b,
        content,
        if photo.is_some() {
            "Envoyer à..."
        } else {
            "Contacts"
        },
    );
    let [x, y, w, _] = content;
    let players = &view.album.players;
    if players.is_empty() {
        b.text([x, y + 50.0, w, 9.0], "Personne d'autre", WHITE, true);
        b.text([x, y + 60.0, w, 9.0], "n'est connecté.", WHITE, true);
        return;
    }
    for (i, (uuid, name)) in players.iter().enumerate() {
        let row = [x + 3.0, y + HEADER + 3.0 + i as f32 * 21.0, w - 6.0, 19.0];
        b.fill(row, 0x3000_0000);
        b.push(
            [row[0] + 2.0, row[1] + 2.0, 16.0, 16.0],
            Paint::Item("minecraft:player_head"),
            None,
        );
        b.text(
            [row[0] + 22.0, row[1] + 6.0, row[2] - 24.0, 9.0],
            name,
            WHITE,
            false,
        );
        b.click(row, Click::Contact(*uuid));
    }
}

fn full_screen(b: &mut Builder, view: &View, id: u32) {
    let [sw, sh] = view.size;
    let all = [0.0, 0.0, sw, sh];
    b.fill(all, 0xee00_0000);
    let width = (sw - 40.0).min((sh - 40.0) * 16.0 / 9.0).floor();
    let height = (width * 9.0 / 16.0).floor();
    let at = [
        ((sw - width) / 2.0).floor(),
        ((sh - height) / 2.0).floor(),
        width,
        height,
    ];
    if view.shown == Some(id) {
        let size = [crate::image::PHOTO.0 as f32, crate::image::PHOTO.1 as f32];
        b.push(
            at,
            Paint::Sprite {
                name: PHOTO_TEXTURE.into(),
                size,
            },
            None,
        );
    }
    b.text(
        [0.0, at[1] + height + 6.0, sw, 9.0],
        "Clic pour revenir",
        GREY,
        true,
    );
    b.click(all, Click::Full);
}

#[derive(Default)]
struct Builder(Vec<Widget>);

impl Builder {
    fn push(&mut self, rect: Rect, paint: Paint, click: Option<Click>) {
        self.0.push(Widget { rect, paint, click });
    }
    fn fill(&mut self, rect: Rect, colour: u32) {
        self.push(rect, Paint::Fill(colour), None);
    }
    fn gradient(&mut self, rect: Rect, top: u32, bottom: u32) {
        self.push(rect, Paint::Gradient(top, bottom), None);
    }
    fn text(&mut self, rect: Rect, text: &str, colour: u32, centred: bool) {
        let paint = Paint::Text {
            text: text.to_owned(),
            color: colour,
            centred,
        };
        self.push(rect, paint, None);
    }
    /// A place that does something, drawn by what is under it.
    fn click(&mut self, rect: Rect, click: Click) {
        self.push(rect, Paint::Fill(0), Some(click));
    }
    fn button(&mut self, rect: Rect, label: &str, click: Click) {
        self.fill(rect, BUTTON);
        self.text(rect, label, WHITE, true);
        self.click(rect, click);
    }
}

/// What a click at `at` does: the topmost place there, inside the clip.
pub fn click_at(widgets: &[Widget], at: [f32; 2]) -> Option<Click> {
    let mut clip: Option<Rect> = None;
    let mut found = None;
    for widget in widgets {
        match widget.paint {
            Paint::Clip => clip = Some(widget.rect),
            Paint::Unclip => clip = None,
            _ => {}
        }
        if let Some(click) = widget.click
            && inside(widget.rect, at)
            && clip.is_none_or(|c| inside(c, at))
        {
            found = Some(click);
        }
    }
    found
}

pub fn inside(rect: Rect, at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Entry;

    fn album(photos: usize) -> Album {
        Album {
            photos: (0..photos as u32)
                .rev()
                .map(|id| Entry {
                    id,
                    taken: 0,
                    author: "Alex".into(),
                    new: id == 0,
                    sent_to: vec![],
                })
                .collect(),
            players: vec![(7, "Bob".into())],
        }
    }

    fn widgets(album: &Album, page: Page) -> Vec<Widget> {
        let thumbs = HashSet::new();
        build(&View {
            album,
            page: &page,
            size: [480.0, 270.0],
            slide: 1.0,
            now: crate::clock::local(0),
            thumbs: &thumbs,
            shown: None,
        })
    }

    fn centre(widgets: &[Widget], click: Click) -> [f32; 2] {
        let rect = widgets
            .iter()
            .find(|w| w.click == Some(click))
            .expect("no such place")
            .rect;
        [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0]
    }

    #[test]
    fn the_phone_slides_up_into_the_screen() {
        let hidden = phone_rect([480.0, 270.0], 0.0);
        let up = phone_rect([480.0, 270.0], 1.0);
        assert!(hidden[1] >= 270.0);
        assert!(up[1] >= 0.0 && up[1] + up[3] <= 270.0);
        assert!(up[0] + up[2] <= 480.0);
    }

    #[test]
    fn apps_open_from_home() {
        let album = album(3);
        let home = widgets(&album, Page::Home);
        for click in [Click::Camera, Click::Gallery, Click::Contacts, Click::Home] {
            assert_eq!(click_at(&home, centre(&home, click)), Some(click));
        }
        assert_eq!(click_at(&home, [1.0, 1.0]), None);
    }

    #[test]
    fn the_gallery_lists_photos_and_cuts_what_is_scrolled_out() {
        let album = album(30);
        let page = widgets(
            &album,
            Page::Gallery {
                scroll: 0,
                pick: None,
            },
        );
        assert_eq!(
            click_at(&page, centre(&page, Click::Thumb(29))),
            Some(Click::Thumb(29))
        );
        let screen = screen_rect(phone_rect([480.0, 270.0], 1.0));
        let (visible, rows) = gallery_rows(screen, 30);
        assert_eq!(rows, 15);
        assert!(visible >= 2 && visible < rows);
        // The last photo is below the phone: not drawn, not clickable.
        assert!(page.iter().all(|w| w.click != Some(Click::Thumb(0))));
    }

    #[test]
    fn a_photo_has_its_buttons() {
        let album = album(3);
        let page = widgets(
            &album,
            Page::Photo {
                id: 1,
                full: false,
                confirm: false,
            },
        );
        for click in [
            Click::Prev,
            Click::Next,
            Click::Send,
            Click::Delete,
            Click::Back,
        ] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        let first = widgets(
            &album,
            Page::Photo {
                id: 2,
                full: false,
                confirm: false,
            },
        );
        assert!(first.iter().all(|w| w.click != Some(Click::Prev)));
    }

    #[test]
    fn full_screen_covers_everything() {
        let album = album(3);
        let page = widgets(
            &album,
            Page::Photo {
                id: 1,
                full: true,
                confirm: false,
            },
        );
        assert_eq!(click_at(&page, [5.0, 5.0]), Some(Click::Full));
        assert_eq!(
            click_at(&page, centre(&page, Click::Send)),
            Some(Click::Full)
        );
    }

    #[test]
    fn contacts_list_the_players() {
        let album = album(1);
        let page = widgets(&album, Page::Contacts { photo: Some(0) });
        assert_eq!(
            click_at(&page, centre(&page, Click::Contact(7))),
            Some(Click::Contact(7))
        );
    }
}
