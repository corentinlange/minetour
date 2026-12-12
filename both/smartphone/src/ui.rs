//! The phone on screen: what to draw where, and what each place does when
//! clicked. Built as a plain list from the phone's state, so drawing and
//! clicking always agree, and it can be tested without a game.
use crate::clock::Local;
use crate::proto::{Album, Call, Directory, Lookup, Thread};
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
    /// One contact, with what to do with them.
    Contact(u128),
    /// Typing a number to add to the contacts.
    AddContact,
    /// The conversations.
    Messages,
    /// The conversation with a player, and the message being typed.
    Chat(u128),
    /// Typing a number to call.
    Dialer,
    /// The call, ringing or going.
    Call,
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
    Messages,
    Phone,
    /// Open the conversation with this player.
    Chat(u128),
    CallPerson(u128),
    RemoveContact(u128),
    /// Pick a photo to send to this player.
    PhotoFor(u128),
    AddContact,
    /// A key of the keypad.
    Digit(u8),
    Erase,
    /// Add the number typed, or call it.
    Confirm,
    SendText,
    Answer(bool),
    HangUp,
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
    pub directory: &'a Directory,
    /// The conversation last received.
    pub thread: Option<&'a Thread>,
    /// The answer for the number typed, once it came.
    pub lookup: Option<&'a Lookup>,
    /// What is being typed: a number or a message.
    pub draft: &'a str,
    pub call: &'a Call,
    /// How long the call has lasted, in seconds.
    pub call_secs: u32,
}

pub const THUMB_TEXTURE: &str = "smartphone:thumb";
pub const PHOTO_TEXTURE: &str = "smartphone:photo";
const WHITE: u32 = 0xffff_ffff;
const GREY: u32 = 0xffb8_bcc8;
const RED: u32 = 0xffe5_3935;
const GREEN: u32 = 0xff43_a047;
const BUTTON: u32 = 0x40ff_ffff;
const HEADER: f32 = 18.0;
/// A character's width in the game's font, near enough to wrap text.
const CHAR: f32 = 6.0;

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
        Page::Contact(who) => contact(&mut b, content, view, *who),
        Page::AddContact => keypad_page(&mut b, content, view, "Ajouter un contact", "Ajouter"),
        Page::Messages => messages(&mut b, content, view),
        Page::Chat(with) => chat(&mut b, content, view, *with),
        Page::Dialer => keypad_page(&mut b, content, view, "Téléphone", "Appeler"),
        Page::Call => call(&mut b, content, view),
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
    let new = view.album.new_photos() + view.directory.unread();
    if new > 0 {
        let label = new.min(99).to_string();
        let width = 6.0 * label.len() as f32 + 3.0;
        let badge = [x + w - 19.0 - width, y + 1.0, width, 9.0];
        b.fill(badge, RED);
        b.text(badge, &label, WHITE, true);
    }
    // In a call: a green pill that leads back to it.
    if *view.call != Call::Idle {
        let pill = [x + 34.0, y + 1.0, 26.0, 9.0];
        b.fill(pill, GREEN);
        b.text(pill, &duration(view.call_secs), WHITE, true);
        b.click(pill, Click::Phone);
    }
}

/// `1:05`.
pub fn duration(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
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
    let number = format!("Mon numéro : {:04}", view.directory.number);
    b.text([x, y + 44.0, w, 9.0], &number, WHITE, true);

    let new_photos = view.album.new_photos();
    let unread = view.directory.unread();
    let apps = [
        (Click::Camera, "minecraft:spyglass", 0xfff5_7c00, "Photo", 0),
        (
            Click::Gallery,
            "minecraft:painting",
            0xff1e_88e5,
            "Galerie",
            new_photos,
        ),
        (
            Click::Messages,
            "minecraft:writable_book",
            0xff8e_24aa,
            "Messages",
            unread,
        ),
        (Click::Phone, "minecraft:bell", GREEN, "Appel", 0),
        (
            Click::Contacts,
            "minecraft:player_head",
            0xff00_897b,
            "Contacts",
            0,
        ),
    ];
    let column = w / 3.0;
    let rows = 2.0;
    let top = y + h - 44.0 * rows - 4.0;
    // The dock behind the apps.
    b.fill(
        [x + 3.0, top - 5.0, w - 6.0, 44.0 * rows + 4.0],
        0x3000_0000,
    );
    for (i, (click, item, colour, label, badge)) in apps.into_iter().enumerate() {
        let (row, col) = ((i / 3) as f32, (i % 3) as f32);
        let tile = [
            (x + column * col + column / 2.0 - 13.0).floor(),
            top + row * 44.0,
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
        if badge > 0 {
            let badge_rect = [tile[0] + 19.0, tile[1] - 3.0, 10.0, 10.0];
            b.fill(badge_rect, RED);
            b.text(badge_rect, &badge.min(9).to_string(), WHITE, true);
        }
        b.text(
            [x + column * col, tile[1] + 29.0, column, 9.0],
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
    let [x, y, w, h] = content;
    let mut people: Vec<_> = view.directory.people.iter().filter(|p| p.contact).collect();
    people.sort_by_key(|p| p.name.to_lowercase());
    let mut top = y + HEADER + 3.0;
    if photo.is_none() {
        b.button(
            [x + 3.0, top, w - 6.0, 16.0],
            "+ Ajouter",
            Click::AddContact,
        );
        top += 19.0;
    }
    if people.is_empty() {
        b.text(
            [x, top + 20.0, w, 9.0],
            "Pas encore de contacts.",
            WHITE,
            true,
        );
        let number = format!("Ton numéro : {:04}", view.directory.number);
        b.text([x, top + 32.0, w, 9.0], &number, GREY, true);
        return;
    }
    for (i, person) in people.iter().enumerate() {
        let row = [x + 3.0, top + i as f32 * 21.0, w - 6.0, 19.0];
        if row[1] + row[3] > y + h {
            break;
        }
        b.fill(row, 0x3000_0000);
        b.push(
            [row[0] + 2.0, row[1] + 2.0, 16.0, 16.0],
            Paint::Item("minecraft:player_head"),
            None,
        );
        b.text(
            [row[0] + 21.0, row[1] + 2.0, row[2] - 24.0, 9.0],
            &person.name,
            WHITE,
            false,
        );
        b.text(
            [row[0] + 21.0, row[1] + 11.0, row[2] - 24.0, 9.0],
            &format!("{:04}", person.number),
            GREY,
            false,
        );
        if person.online {
            b.fill([row[0] + row[2] - 6.0, row[1] + 7.0, 4.0, 4.0], GREEN);
        }
        // With a photo to send, the client sends it to the one clicked.
        b.click(row, Click::Contact(person.uuid));
    }
}

fn contact(b: &mut Builder, content: Rect, view: &View, who: u128) {
    let Some(person) = view.directory.person(who) else {
        header(b, content, "Contact");
        return;
    };
    header(b, content, &person.name);
    let [x, y, w, _] = content;
    let mut line = y + HEADER + 8.0;
    b.push(
        [x + w / 2.0 - 8.0, line, 16.0, 16.0],
        Paint::Item("minecraft:player_head"),
        None,
    );
    line += 20.0;
    b.text(
        [x, line, w, 9.0],
        &format!("{:04}", person.number),
        WHITE,
        true,
    );
    line += 10.0;
    let state = if person.online {
        "connecté"
    } else {
        "pas connecté"
    };
    b.text([x, line, w, 9.0], state, GREY, true);
    line += 16.0;
    for (label, click) in [
        ("Message", Click::Chat(who)),
        ("Appeler", Click::CallPerson(who)),
        ("Envoyer une photo", Click::PhotoFor(who)),
        ("Retirer", Click::RemoveContact(who)),
    ] {
        if label == "Retirer" && !person.contact {
            continue;
        }
        b.button([x + 3.0, line, w - 6.0, 16.0], label, click);
        line += 19.0;
    }
}

/// A keypad to type a four-digit number, the owner's name once known.
fn keypad_page(b: &mut Builder, content: Rect, view: &View, title: &str, action: &str) {
    header(b, content, title);
    let [x, y, w, h] = content;
    let typed = format!("{:_<4}", view.draft);
    b.text([x, y + HEADER + 6.0, w, 9.0], &typed, WHITE, true);
    let found = match view.lookup {
        Some(l) if view.draft.len() == 4 && view.draft == format!("{:04}", l.number) => Some(
            l.found
                .as_ref()
                .map_or("Numéro inconnu", |(_, n)| n.as_str()),
        ),
        _ => None,
    };
    if let Some(name) = found {
        b.text([x, y + HEADER + 17.0, w, 9.0], name, GREY, true);
    }
    let key_w = ((w - 12.0) / 3.0).floor();
    let key_h = ((h - HEADER - 52.0) / 5.0).clamp(12.0, 20.0).floor();
    let top = y + HEADER + 30.0;
    let keys = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    for (i, digit) in keys.into_iter().enumerate() {
        let at = [
            x + 3.0 + (i % 3) as f32 * (key_w + 3.0),
            top + (i / 3) as f32 * (key_h + 3.0),
            key_w,
            key_h,
        ];
        b.button(at, &digit.to_string(), Click::Digit(digit));
    }
    let last = top + 3.0 * (key_h + 3.0);
    b.button(
        [x + 3.0 + key_w + 3.0, last, key_w, key_h],
        "0",
        Click::Digit(0),
    );
    b.button(
        [x + 3.0 + 2.0 * (key_w + 3.0), last, key_w, key_h],
        "<",
        Click::Erase,
    );
    let ready = view.draft.len() == 4;
    let confirm = [x + 3.0, last + key_h + 4.0, w - 6.0, key_h];
    b.fill(confirm, if ready { GREEN } else { BUTTON });
    b.text(confirm, action, WHITE, true);
    if ready {
        b.click(confirm, Click::Confirm);
    }
}

fn messages(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "Messages");
    let [x, y, w, h] = content;
    let mut people: Vec<_> = view
        .directory
        .people
        .iter()
        .filter(|p| !p.last.is_empty())
        .collect();
    people.sort_by_key(|p| std::cmp::Reverse(p.last_sent));
    let top = y + HEADER + 3.0;
    b.button(
        [x + 3.0, top, w - 6.0, 16.0],
        "Nouveau message",
        Click::Contacts,
    );
    if people.is_empty() {
        b.text([x, top + 40.0, w, 9.0], "Aucun message.", WHITE, true);
        return;
    }
    for (i, person) in people.iter().enumerate() {
        let row = [x + 3.0, top + 19.0 + i as f32 * 23.0, w - 6.0, 21.0];
        if row[1] + row[3] > y + h {
            break;
        }
        b.fill(row, 0x3000_0000);
        b.text(
            [row[0] + 3.0, row[1] + 2.0, row[2] - 20.0, 9.0],
            &person.name,
            WHITE,
            false,
        );
        let room = ((row[2] - 6.0) / CHAR) as usize;
        b.text(
            [row[0] + 3.0, row[1] + 11.0, row[2] - 6.0, 9.0],
            &cut(&person.last, room),
            GREY,
            false,
        );
        if person.unread > 0 {
            let badge = [row[0] + row[2] - 12.0, row[1] + 2.0, 10.0, 9.0];
            b.fill(badge, RED);
            b.text(badge, &person.unread.min(9).to_string(), WHITE, true);
        }
        b.click(row, Click::Chat(person.uuid));
    }
}

fn chat(b: &mut Builder, content: Rect, view: &View, with: u128) {
    let name = view
        .directory
        .person(with)
        .map_or("Conversation", |p| p.name.as_str());
    header(b, content, name);
    let [x, y, w, h] = content;
    // The message being typed, at the bottom.
    let room = ((w - 12.0) / CHAR) as usize;
    let typed = format!("{}_", view.draft);
    let field_lines = wrap(&typed, room);
    let field_lines = &field_lines[field_lines.len().saturating_sub(3)..];
    let field_h = 4.0 + 9.0 * field_lines.len() as f32;
    let field = [x + 3.0, y + h - field_h - 3.0, w - 6.0, field_h];
    b.fill(field, 0xc000_0000);
    for (i, line) in field_lines.iter().enumerate() {
        b.text(
            [
                field[0] + 3.0,
                field[1] + 2.0 + 9.0 * i as f32,
                field[2],
                9.0,
            ],
            line,
            WHITE,
            false,
        );
    }
    let hint = [x, field[1] - 10.0, w - 3.0, 9.0];
    if view.draft.is_empty() {
        b.text(hint, "Tape ton message", GREY, true);
    } else {
        b.click(field, Click::SendText);
        b.text(hint, "Entrée : envoyer", GREY, true);
    }

    // The messages, the latest just above the field, older ones up.
    let Some(thread) = view.thread.filter(|t| t.with == with) else {
        b.text([x, y + 50.0, w, 9.0], "...", GREY, true);
        return;
    };
    let width = w - 24.0;
    let mut bottom = hint[1] - 2.0;
    let top = y + HEADER + 2.0;
    for line in thread.lines.iter().rev() {
        let lines = wrap(&line.text, (width / CHAR) as usize);
        let bubble_w = lines
            .iter()
            .map(|l| l.chars().count() as f32 * CHAR)
            .fold(0.0, f32::max)
            + 6.0;
        let bubble_h = 9.0 * lines.len() as f32 + 3.0;
        let at_y = bottom - bubble_h;
        if at_y < top {
            break;
        }
        let at_x = if line.mine {
            x + w - 3.0 - bubble_w
        } else {
            x + 3.0
        };
        let colour = if line.mine { 0xff1e_88e5 } else { 0xff42_4550 };
        b.fill([at_x, at_y, bubble_w, bubble_h], colour);
        for (i, text) in lines.iter().enumerate() {
            b.text(
                [at_x + 3.0, at_y + 2.0 + 9.0 * i as f32, bubble_w, 9.0],
                text,
                WHITE,
                false,
            );
        }
        bottom = at_y - 3.0;
    }
}

fn call(b: &mut Builder, content: Rect, view: &View) {
    let [x, y, w, h] = content;
    b.fill(content, 0x9000_0000);
    let (name, state) = match view.call {
        Call::Idle => ("", "Appel terminé".to_owned()),
        Call::Calling { name, .. } => (name.as_str(), "Appel en cours...".to_owned()),
        Call::Ringing { name, .. } => (name.as_str(), "t'appelle".to_owned()),
        Call::Active { name, .. } => (name.as_str(), duration(view.call_secs)),
    };
    b.push(
        [x + w / 2.0 - 8.0, y + 30.0, 16.0, 16.0],
        Paint::Item("minecraft:player_head"),
        None,
    );
    b.text([x, y + 52.0, w, 9.0], name, WHITE, true);
    b.text([x, y + 64.0, w, 9.0], &state, GREY, true);
    let round = 24.0;
    let bottom = y + h - round - 16.0;
    match view.call {
        Call::Ringing { .. } => {
            let decline = [x + w / 4.0 - round / 2.0, bottom, round, round];
            let accept = [x + 3.0 * w / 4.0 - round / 2.0, bottom, round, round];
            b.fill(decline, RED);
            b.text(decline, "X", WHITE, true);
            b.click(decline, Click::Answer(false));
            b.fill(accept, GREEN);
            b.text(accept, "OK", WHITE, true);
            b.click(accept, Click::Answer(true));
        }
        Call::Calling { .. } | Call::Active { .. } => {
            let hang_up = [x + w / 2.0 - round / 2.0, bottom, round, round];
            b.fill(hang_up, RED);
            b.text(hang_up, "X", WHITE, true);
            b.click(hang_up, Click::HangUp);
        }
        Call::Idle => b.button([x + 3.0, bottom, w - 6.0, 16.0], "Accueil", Click::Home),
    }
}

/// `text` in lines of at most `width` characters, cut between words
/// where it can.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let mut word = word.to_owned();
        loop {
            let used = line.chars().count();
            let len = word.chars().count();
            let gap = usize::from(used > 0);
            if used + gap + len <= width {
                if gap == 1 {
                    line.push(' ');
                }
                line.push_str(&word);
                break;
            }
            if used > 0 {
                lines.push(std::mem::take(&mut line));
                continue;
            }
            // A word longer than a line: cut it.
            let head: String = word.chars().take(width).collect();
            word = word.chars().skip(width).collect();
            lines.push(head);
            if word.is_empty() {
                break;
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// `text` on one line of at most `width` characters.
fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(width.saturating_sub(3)).collect();
    short.push_str("...");
    short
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
        with(album, &directory(), page, "", &Call::Idle)
    }

    fn with(
        album: &Album,
        directory: &Directory,
        page: Page,
        draft: &str,
        call: &Call,
    ) -> Vec<Widget> {
        let thumbs = HashSet::new();
        build(&View {
            album,
            page: &page,
            size: [480.0, 270.0],
            slide: 1.0,
            now: crate::clock::local(0),
            thumbs: &thumbs,
            shown: None,
            directory,
            thread: None,
            lookup: None,
            draft,
            call,
            call_secs: 65,
        })
    }

    fn directory() -> Directory {
        Directory {
            number: 1234,
            people: vec![crate::proto::Person {
                uuid: 7,
                name: "Bob".into(),
                number: 42,
                online: true,
                contact: true,
                unread: 1,
                last: "salut".into(),
                last_sent: 10,
            }],
        }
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
        for click in [
            Click::Camera,
            Click::Gallery,
            Click::Messages,
            Click::Phone,
            Click::Contacts,
            Click::Home,
        ] {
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

    #[test]
    fn a_contact_has_its_actions() {
        let page = widgets(&album(0), Page::Contact(7));
        for click in [
            Click::Chat(7),
            Click::CallPerson(7),
            Click::PhotoFor(7),
            Click::RemoveContact(7),
        ] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
    }

    #[test]
    fn the_keypad_confirms_only_four_digits() {
        let album = album(0);
        let dir = directory();
        let three = with(&album, &dir, Page::Dialer, "123", &Call::Idle);
        for digit in 0..10 {
            let click = Click::Digit(digit);
            assert_eq!(click_at(&three, centre(&three, click)), Some(click));
        }
        assert!(three.iter().all(|w| w.click != Some(Click::Confirm)));
        let four = with(&album, &dir, Page::AddContact, "1234", &Call::Idle);
        assert_eq!(
            click_at(&four, centre(&four, Click::Confirm)),
            Some(Click::Confirm)
        );
    }

    #[test]
    fn a_message_is_sent_from_its_field() {
        let album = album(0);
        let dir = directory();
        let empty = with(&album, &dir, Page::Chat(7), "", &Call::Idle);
        assert!(empty.iter().all(|w| w.click != Some(Click::SendText)));
        let typed = with(&album, &dir, Page::Chat(7), "coucou", &Call::Idle);
        assert_eq!(
            click_at(&typed, centre(&typed, Click::SendText)),
            Some(Click::SendText)
        );
    }

    #[test]
    fn calls_ring_and_hang_up() {
        let album = album(0);
        let dir = directory();
        let ringing = Call::Ringing {
            with: 7,
            name: "Bob".into(),
        };
        let page = with(&album, &dir, Page::Call, "", &ringing);
        for click in [Click::Answer(true), Click::Answer(false)] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        let active = Call::Active {
            with: 7,
            name: "Bob".into(),
            secs: 0,
        };
        let page = with(&album, &dir, Page::Home, "", &active);
        // The status bar leads back to the call, which shows how long it lasts.
        assert_eq!(
            click_at(&page, centre(&page, Click::Phone)),
            Some(Click::Phone)
        );
        assert!(page.iter().any(|w| matches!(&w.paint,
            Paint::Text { text, .. } if text == "1:05")));
        let page = with(&album, &dir, Page::Call, "", &active);
        assert_eq!(
            click_at(&page, centre(&page, Click::HangUp)),
            Some(Click::HangUp)
        );
    }

    #[test]
    fn messages_list_conversations_with_their_unread_count() {
        let page = widgets(&album(0), Page::Messages);
        assert_eq!(
            click_at(&page, centre(&page, Click::Chat(7))),
            Some(Click::Chat(7))
        );
        assert!(page.iter().any(|w| matches!(&w.paint,
            Paint::Text { text, .. } if text == "salut")));
    }

    #[test]
    fn text_wraps_between_words() {
        assert_eq!(wrap("salut ça va", 8), ["salut ça", "va"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 4), [""]);
        assert_eq!(cut("bonjour à tous", 8), "bonjo...");
        assert_eq!(cut("ok", 8), "ok");
    }
}
