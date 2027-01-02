//! The phone on screen: what to draw where, and what each place does when
//! clicked. Built as a plain list from the phone's state, so drawing and
//! clicking always agree, and it can be tested without a game.
use crate::chart::Signal;
use crate::clock::{GameTime, Local};
use crate::field::{self, Field};
use crate::map::{Look, PAPER, SHEET, Sheet};
use crate::proto::{
    Album, Call, Dialed, Directory, GENERAL, Glance, Line, Locate, Lookup, Music, Person, Place,
    Point, Shop, Spot, Thread,
};
use crate::shop::{CONDITIONS, RARITIES, RARITY_COLOURS};
use std::collections::HashMap;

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
    /// What picking a contact does.
    Contacts {
        pick: Pick,
    },
    /// One contact, with what to do with them.
    Contact(u128),
    /// Typing a number to add to the contacts.
    AddContact,
    /// Those who called or wrote lately and aren't in the contacts.
    Strangers,
    /// The conversations.
    Messages,
    /// The conversation with a player, and the message being typed.
    Chat(u128),
    /// Typing a number to call.
    Dialer,
    /// A number that isn't a player's, called: a service's, or nobody's.
    Dialing(String),
    /// The call, ringing or going.
    Call,
    /// A photo of a conversation, full screen.
    Picture {
        id: u32,
        chat: u128,
    },
    /// Who the player sees on the map, and who sees them.
    Locate,
    /// The map of what the player saw.
    Map,
    /// Their points on it, as a list.
    Points {
        scroll: usize,
    },
    /// One of them, by its id, or 0 for a new one; opened from the list.
    Point {
        id: u32,
        listed: bool,
        confirm: bool,
    },
    Music,
    /// leboncoin: instruments for sale.
    Shop,
    /// One of its ads (the offer's id), as a chat with the seller.
    Ad(u32),
    /// The video playing: YouTube's or a video message. `full`: across
    /// the whole screen.
    Watch {
        full: bool,
    },
    /// The photo just taken, to write a caption on before it goes.
    Caption,
    /// Printing a photo of `shape` pixels: the sizes it prints at.
    Print {
        id: u32,
        shape: [u32; 2],
    },
    /// Someone else's phone on an app of theirs: its name, and grey lines
    /// where its content would be; the camera, dark with its button.
    Seen {
        title: String,
        camera: bool,
    },
}

/// What picking someone in the contacts does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Opens their page.
    Open,
    /// Sends them this photo.
    Photo(u32),
    /// Adds them to the call.
    Call,
    /// Asks them to share their position.
    Locate,
    /// Sends them this point of the map.
    Point(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// A text field: it takes the keys.
    Field,
    /// The photo just taken: the caption's band goes where it is clicked.
    Shot,
    /// Sends the photo just taken, with its caption; or takes another.
    SendShot,
    Retake,
    /// The camera turns: portrait or landscape.
    Rotate,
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
    Strangers,
    /// Add this player, not in the contacts, to them.
    AddPerson(u128),
    /// A key of the keypad.
    Digit(u8),
    Erase,
    /// Add the number typed, or call it.
    Confirm,
    SendText,
    Answer(bool),
    HangUp,
    Locate,
    Music,
    /// The contacts, to pick someone for this.
    Pick(Pick),
    /// Ask this player to share their position.
    AskPosition(u128),
    LocateAnswer(u128, bool),
    StopSeeing(u128),
    StopSharing(u128),
    MusicSearch,
    /// Play what is typed: a link, or the first track found.
    MusicPlayTyped,
    /// Play this result.
    MusicPlay(usize),
    MusicStop,
    /// A photo of the conversation, full screen.
    Picture(u32),
    /// From a conversation: take a photo and send it.
    ChatPhoto,
    /// From a conversation: record a video message.
    ChatVideo,
    /// The camera in the call: off, what the player sees, or their face.
    CallLens(Lens),
    /// Play this result with its video.
    MusicVideo(usize),
    /// Play what is typed with its video.
    MusicVideoTyped,
    MusicPause,
    /// Louder (true) or quieter.
    MusicVolume(bool),
    /// The video playing.
    Watch,
    WatchFull,
    /// Play this video message.
    Clip(u32),
    Shop,
    /// Open this offer's ad.
    Offer(u32),
    /// Buy this offer.
    Buy(u32),
    /// Haggle over this offer.
    Haggle(u32),
    /// Held down: records a voice message for this player.
    Mic(u128),
    /// Plays or pauses this voice message.
    Memo(u32),
    /// The next photo's shape.
    Format,
    /// The sizes this photo prints at.
    Print(u32),
    /// Print the photo at this size, in blocks.
    PrintAt(u32, [u8; 2]),
    Map,
    /// The map itself: held, it moves with the mouse.
    Land,
    /// Closer (true) or farther.
    MapZoom(bool),
    /// The map goes along with the player again.
    MapFollow,
    /// A new point where the player is.
    PointHere,
    Points,
    Point(u32),
    /// The colour of the point shown.
    PointColour(u8),
    /// Keeps the point shown: put on the map, or changed.
    SavePoint,
    DeletePoint(u32),
    /// The point shown, on the map.
    ShowPoint,
    /// Put the point of this message of the conversation on the map.
    AddPoint(usize),
}

/// A voice message being recorded, as the phone shows it: how long, how
/// loud lately (the latest last), and whether the mouse is still on the
/// button (let go there, it goes).
#[derive(Clone, Debug, PartialEq)]
pub struct Speaking {
    pub secs: f32,
    pub levels: Vec<u8>,
    pub inside: bool,
}

/// The voice message playing, or paused: how far it went.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub memo: u32,
    pub secs: f32,
    pub playing: bool,
}

/// What the phone's camera films.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lens {
    #[default]
    Off,
    /// What the player sees.
    View,
    /// The player's face.
    Face,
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
    /// An item's icon with this much damage, as an instrument's wear.
    Stack {
        item: String,
        damage: u32,
    },
    /// An arrow turned this many degrees clockwise from up, in `rect`.
    Arrow {
        degrees: f32,
        colour: u32,
    },
    /// A ring two pixels wide filling `rect`, and a disc.
    Ring(u32),
    Disc(u32),
    /// Clicks and drawing outside `rect` are cut until `Unclip`.
    Clip,
    Unclip,
    /// A text field's caret, after the text `before` on its line.
    Caret {
        before: String,
    },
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
    /// The same, Unix time.
    pub unix: i64,
    /// Photos with a thumbnail ready.
    /// Photos with a thumbnail ready, and its size.
    pub thumbs: &'a HashMap<u32, [f32; 2]>,
    /// The size of the big picture texture: the shape of the photo in it.
    pub shown_size: [f32; 2],
    /// Photos that could not be loaded or shown.
    pub unloadable: &'a HashMap<u32, std::time::Instant>,
    /// The photo in the big picture texture.
    pub shown: Option<u32>,
    pub directory: &'a Directory,
    /// The conversation last received.
    pub thread: Option<&'a Thread>,
    /// How many of its latest messages are scrolled past.
    pub older: usize,
    /// The answer for the number typed, once it came.
    pub lookup: Option<&'a Lookup>,
    /// How the last number that isn't a player's went.
    pub dialed: Option<&'a Dialed>,
    /// The number typed on a keypad.
    pub draft: &'a str,
    /// The text fields: the message, the music's search, a photo's caption.
    pub message: &'a Field,
    pub search: &'a Field,
    pub caption: &'a Field,
    /// The caret of the field with the keys shows (it blinks).
    pub blink: bool,
    /// The photo just taken, with its caption, when its texture is made:
    /// its size; and whether it goes to a conversation.
    pub shot: Option<[f32; 2]>,
    pub shot_to_chat: bool,
    pub call: &'a Call,
    /// How long the call has lasted, in seconds.
    pub call_secs: u32,
    pub locate: &'a Locate,
    pub music: &'a Music,
    /// Where the player is, to say how far the others are.
    pub here: Option<&'a Here>,
    /// The mouse, in the phone's pixels.
    pub mouse: [f32; 2],
    /// The time of day in the world.
    pub game: Option<GameTime>,
    /// The videos with a frame to show, by whose they are ([`PLAYER`],
    /// [`SELF`] or a player in the call), and their size.
    pub videos: &'a HashMap<u128, [f32; 2]>,
    pub lens: Lens,
    /// How far what plays has played, in seconds.
    pub elapsed: u32,
    /// The video messages with a poster, and its size.
    pub posters: &'a HashMap<u32, [f32; 2]>,
    /// The video message played last, its poster shown until it plays.
    pub watching: Option<u32>,
    pub shop: &'a Shop,
    /// What was said about each offer, by its id.
    pub talks: &'a HashMap<u32, Vec<Say>>,
    /// Unix time of leboncoin's next offers.
    pub shop_renew: i64,
    pub speaking: Option<Speaking>,
    pub heard: Option<Heard>,
    /// The next photo's shape, `16:9`.
    pub format: String,
    pub map: MapView<'a>,
    /// The name of the point shown.
    pub point_name: &'a Field,
}

/// The map, as the phone shows it.
#[derive(Clone, Copy, Default)]
pub struct MapView<'a> {
    pub signal: Signal,
    pub look: Look,
    /// What its texture shows.
    pub sheet: Option<Sheet>,
    pub points: &'a [Point],
    /// The point shown: a new one, or one being changed.
    pub pin: Option<&'a Place>,
}

/// The video the player plays, among [`View::videos`].
pub const PLAYER: u128 = 0;
/// The player's own camera.
pub const SELF: u128 = u128::MAX;

/// Whether a contact is on: `(true, "En ligne")`, or `(false, "Hors
/// ligne · vu il y a 2 h")`. None for someone not in the contacts: the
/// phone knows nothing of them.
pub fn presence(person: &Person, now: i64) -> Option<(bool, String)> {
    if !person.contact {
        return None;
    }
    if person.online {
        return Some((true, "En ligne".to_owned()));
    }
    if person.last_seen <= 0 {
        return Some((false, "Hors ligne".to_owned()));
    }
    let ago = (now - person.last_seen).max(0);
    let when = match ago {
        0..60 => "à l'instant".to_owned(),
        60..3600 => format!("il y a {} min", ago / 60),
        3600..86_400 => format!("il y a {} h", ago / 3600),
        _ => format!("il y a {} j", ago / 86_400),
    };
    Some((false, format!("Hors ligne · vu {when}")))
}

/// A presence dot, 4 pixels round, at `at`: green when on, grey when not.
fn dot(b: &mut Builder, at: [f32; 2], online: bool) {
    let colour = if online { GREEN } else { 0xff75_7575 };
    b.fill([at[0] + 1.0, at[1], 2.0, 4.0], colour);
    b.fill([at[0], at[1] + 1.0, 4.0, 2.0], colour);
}

/// The texture of a video message's poster.
pub fn poster_texture(clip: u32) -> String {
    format!("smartphone:poster/{clip}")
}

/// The texture a video is shown with.
pub fn video_texture(key: u128) -> String {
    match key {
        PLAYER => "smartphone:video/player".into(),
        SELF => "smartphone:video/self".into(),
        _ => format!("smartphone:video/{key:032x}"),
    }
}

/// Where the player is and where they look.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub dimension: String,
    pub pos: [f64; 3],
    /// Degrees, as the game counts them: 0 looks south, 90 west.
    pub yaw: f32,
}

/// Where `spot` is from `here`: how far, in blocks, and which way, in
/// degrees clockwise from straight ahead. None in another dimension.
pub fn bearing(here: &Here, spot: &Spot) -> Option<(u32, f32)> {
    if here.dimension != spot.dimension {
        return None;
    }
    let [dx, dy, dz] = [0, 1, 2].map(|i| spot.pos[i] - here.pos[i]);
    let distance = (dx * dx + dy * dy + dz * dz).sqrt().round() as u32;
    let towards = (-dx).atan2(dz).to_degrees() as f32;
    let turn = (towards - here.yaw).rem_euclid(360.0);
    Some((distance, if turn > 180.0 { turn - 360.0 } else { turn }))
}

/// `Nether`, for `minecraft:the_nether`.
pub fn dimension_name(id: &str) -> String {
    match id {
        "minecraft:overworld" => "Surface".into(),
        "minecraft:the_nether" => "Nether".into(),
        "minecraft:the_end" => "End".into(),
        other => other.rsplit(':').next().unwrap_or(other).replace('_', " "),
    }
}

/// Closer than this, in blocks, someone is « à côté de toi ».
pub const NEAR: u32 = 8;
/// Closer than this, the arrow has no sense: a dot instead.
pub const BESIDE: u32 = 3;

/// `Musos · 143 blocs`, `Musos · à côté de toi · 6 blocs`, or where they
/// are when it's elsewhere. However close, they stay shown: only one of the
/// two stops it.
pub fn distance_line(here: Option<&Here>, spot: &Spot) -> String {
    match here.and_then(|h| bearing(h, spot)) {
        Some((blocks_away, _)) if blocks_away <= NEAR => {
            format!("{} · à côté de toi · {}", spot.name, blocks(here, spot))
        }
        Some(_) => format!("{} · {}", spot.name, blocks(here, spot)),
        None if here.is_some() => format!(
            "{} · autre dimension ({})",
            spot.name,
            dimension_name(&spot.dimension)
        ),
        None => spot.name.clone(),
    }
}

/// `143 blocs`, or the dimension they are in when it's another.
fn blocks(here: Option<&Here>, spot: &Spot) -> String {
    match here.and_then(|h| bearing(h, spot)) {
        Some((1, _)) => "1 bloc".into(),
        Some((blocks, _)) => format!("{blocks} blocs"),
        None => dimension_name(&spot.dimension),
    }
}

pub const THUMB_TEXTURE: &str = "smartphone:thumb";
pub const PHOTO_TEXTURE: &str = "smartphone:photo";
/// The photo just taken, with its caption.
pub const SHOT_TEXTURE: &str = "smartphone:shot";
pub const MAP_TEXTURE: &str = "smartphone:map";
/// The colours a point may have.
pub const POINT_COLOURS: [u32; 8] = [
    0xffe5_3935,
    0xfffb_8c00,
    0xffff_d54f,
    0xff43_a047,
    0xff26_c6da,
    0xff1e_88e5,
    0xffab_47bc,
    0xffff_8fc0,
];
const WHITE: u32 = 0xffff_ffff;
const GREY: u32 = 0xffb8_bcc8;
const RED: u32 = 0xffe5_3935;
const GREEN: u32 = 0xff43_a047;
const BLUE: u32 = 0xff1e_88e5;
/// A text field's hint, while it is empty.
const HINT: u32 = 0xff7c_808c;
const BUTTON: u32 = 0x40ff_ffff;
const HEADER: f32 = 18.0;
/// leboncoin's orange.
const ORANGE: u32 = 0xffec_5a13;
/// A character's width in the game's font, near enough to wrap text.
const CHAR: f32 = 6.0;

pub fn thumb_texture(id: u32) -> String {
    format!("{THUMB_TEXTURE}/{id}")
}

/// Where the phone is: bottom right, the height of the GUI or less.
pub fn phone_rect(size: [f32; 2], slide: f32) -> Rect {
    let height = (size[1] - 24.0).clamp(150.0, 420.0).floor();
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

/// The screen under its status bar.
pub fn content_rect(screen: Rect) -> Rect {
    let [x, y, w, h] = screen;
    [x, y + 11.0, w, h - 11.0]
}

/// The map on its page, over the line of coordinates.
pub fn map_area(content: Rect) -> Rect {
    let [x, y, w, h] = content;
    [x, y + HEADER, w, h - HEADER - 12.0]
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
    (w, (w * 3.0 / 4.0).floor())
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
    // The home button: a light ring that lights up under the mouse.
    let home = [(x + w / 2.0 - 11.0).floor(), y + h - 16.0, 22.0, 14.0];
    let lit = inside(home, view.mouse);
    let ring = if lit { WHITE } else { 0xffa4_a9b6 };
    b.fill([home[0] + 1.0, home[1], home[2] - 2.0, home[3]], ring);
    b.fill([home[0], home[1] + 1.0, home[2], home[3] - 2.0], ring);
    let inner = [home[0] + 1.0, home[1] + 1.0, home[2] - 2.0, home[3] - 2.0];
    b.fill(inner, if lit { 0xff4a_4e5a } else { 0xff2a_2c34 });
    // A little house: roof and walls.
    let [cx, cy] = [home[0] + 11.0, home[1] + 3.0];
    b.fill([cx - 1.0, cy, 2.0, 1.0], ring);
    b.fill([cx - 3.0, cy + 1.0, 6.0, 1.0], ring);
    b.fill([cx - 4.0, cy + 2.0, 8.0, 1.0], ring);
    b.fill([cx - 3.0, cy + 3.0, 6.0, 5.0], ring);
    b.fill([cx - 1.0, cy + 5.0, 2.0, 3.0], inner_colour(lit));
    b.click(home, Click::Home);

    b.gradient(screen, 0xff23_3e8a, 0xffc0_6e7e);
    b.push(screen, Paint::Clip, None);
    status_bar(&mut b, screen, view);
    let content = content_rect(screen);
    match view.page {
        Page::Home => home_page(&mut b, content, view),
        Page::Gallery { scroll, pick } => gallery(&mut b, content, view, *scroll, pick),
        Page::Photo { id, confirm, .. } => photo(&mut b, content, view, *id, *confirm),
        Page::Contacts { pick } => contacts(&mut b, content, view, *pick),
        Page::Contact(who) => contact(&mut b, content, view, *who),
        Page::Strangers => strangers(&mut b, content, view),
        Page::AddContact => keypad_page(&mut b, content, view, "Ajouter un contact", false),
        Page::Messages => messages(&mut b, content, view),
        Page::Chat(with) => chat_page(&mut b, content, view, *with),
        Page::Dialer => keypad_page(&mut b, content, view, "Composer", true),
        Page::Dialing(number) => dialing(&mut b, content, view, number),
        Page::Call => call(&mut b, content, view),
        Page::Picture { chat, .. } => chat_page(&mut b, content, view, *chat),
        Page::Locate => locate(&mut b, content, view),
        Page::Map => map(&mut b, content, view),
        Page::Points { scroll } => points(&mut b, content, view, *scroll),
        Page::Point { id, confirm, .. } => point(&mut b, content, view, *id, *confirm),
        Page::Music => music(&mut b, content, view),
        Page::Shop => shop(&mut b, content, view),
        Page::Ad(id) => ad(&mut b, content, view, *id),
        Page::Watch { .. } => watch(&mut b, content, view),
        Page::Caption => caption_page(&mut b, content, view),
        Page::Print { id, shape } => print_page(&mut b, content, view, *id, *shape),
        Page::Seen { title, camera } => seen(&mut b, content, title, *camera),
    }
    b.push(screen, Paint::Unclip, None);

    match view.page {
        Page::Photo { id, full: true, .. } => full_screen(&mut b, view, *id, Click::Full),
        Page::Picture { id, .. } => full_screen(&mut b, view, *id, Click::Back),
        Page::Watch { full: true } => full_video(&mut b, view),
        _ => {}
    }
    b.0
}

fn inner_colour(lit: bool) -> u32 {
    if lit { 0xff4a_4e5a } else { 0xff2a_2c34 }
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
    // The world's time, with a sun or a moon.
    if let Some(game) = view.game {
        let at = x + w - 52.0;
        if game.is_night() {
            b.fill([at, y + 3.0, 4.0, 5.0], 0xffcf_d8dc);
            b.fill([at + 2.0, y + 2.0, 3.0, 4.0], 0x5500_0000);
        } else {
            b.fill([at, y + 3.0, 5.0, 5.0], 0xffff_d54f);
        }
        b.text([at + 7.0, y + 2.0, 30.0, 9.0], &game.time(), WHITE, false);
    }
    // Battery.
    b.fill([x + w - 15.0, y + 3.0, 11.0, 5.0], GREY);
    b.fill([x + w - 4.0, y + 4.0, 1.0, 3.0], GREY);
    b.fill([x + w - 14.0, y + 4.0, 7.0, 3.0], 0xff4c_af50);
    let new = view.album.new_photos() + view.directory.unread();
    if new > 0 {
        let label = new.min(99).to_string();
        let width = 6.0 * label.len() as f32 + 3.0;
        let badge = [x + w - 56.0 - width, y + 1.0, width, 9.0];
        b.fill(badge, RED);
        b.text(badge, &label, WHITE, true);
    }
    // In a call: a green pill that leads back to it.
    let label = match view.call {
        Call::Idle => None,
        Call::On { secs: Some(_), .. } => Some(duration(view.call_secs)),
        _ => Some("...".to_owned()),
    };
    if let Some(label) = label {
        let pill = [x + 34.0, y + 1.0, 26.0, 9.0];
        b.fill(pill, GREEN);
        b.text(pill, &label, WHITE, true);
        b.click(pill, Click::Phone);
    }
}

/// `1:05`.
pub fn duration(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn header(b: &mut Builder, content: Rect, title: &str) {
    header_in(b, content, title, 0x3300_0000);
}

fn header_in(b: &mut Builder, content: Rect, title: &str, colour: u32) {
    let [x, y, w, _] = content;
    let back = [x, y, 18.0, HEADER];
    b.fill([x, y, w, HEADER], colour);
    b.text(back, "<", WHITE, true);
    b.click(back, Click::Back);
    b.text([x + 18.0, y + 5.0, w - 20.0, 9.0], title, WHITE, false);
}

fn home_page(b: &mut Builder, content: Rect, view: &View) {
    let [x, y, w, h] = content;
    b.text([x, y + 16.0, w, 9.0], &view.now.time(), WHITE, true);
    b.text([x, y + 28.0, w, 9.0], &view.now.date(), GREY, true);
    if let Some(game) = view.game {
        let line = format!("Minecraft : {} · jour {}", game.time(), game.day);
        b.text([x, y + 40.0, w, 9.0], &line, 0xffff_e082, true);
    }
    let number = format!("Mon numéro : {:04}", view.directory.number);
    b.text([x, y + 54.0, w, 9.0], &number, WHITE, true);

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
        (
            Click::Locate,
            "minecraft:compass",
            0xffe5_3935,
            "Localiser",
            view.locate.asked_by.len(),
        ),
        (Click::Map, "minecraft:filled_map", 0xff5d_8a3a, "Carte", 0),
        (Click::Music, "minecraft:jukebox", 0xffff_8f00, "Musique", 0),
        // Its icon is drawn below: a house outline, not an item.
        (Click::Shop, "", ORANGE, "leboncoin", 0),
    ];
    let column = w / 3.0;
    let rows = apps.len().div_ceil(3) as f32;
    let pitch = ((h - 70.0) / rows).clamp(36.0, 46.0).floor();
    let top = y + h - pitch * rows - 2.0;
    // The dock behind the apps.
    b.fill(
        [x + 3.0, top - 5.0, w - 6.0, pitch * rows + 4.0],
        0x3000_0000,
    );
    for (i, (click, item, colour, label, badge)) in apps.into_iter().enumerate() {
        let (row, col) = ((i / 3) as f32, (i % 3) as f32);
        let tile = [
            (x + column * col + column / 2.0 - 13.0).floor(),
            top + row * pitch,
            26.0,
            26.0,
        ];
        b.fill([tile[0] + 1.0, tile[1], 24.0, 26.0], colour);
        b.fill([tile[0], tile[1] + 1.0, 26.0, 24.0], colour);
        if click == Click::Shop {
            house_outline(b, tile);
        } else {
            b.push(
                [tile[0] + 5.0, tile[1] + 5.0, 16.0, 16.0],
                Paint::Item(item),
                None,
            );
        }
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
        b.click([tile[0] - 4.0, tile[1] - 4.0, 34.0, pitch], click);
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
        thumbnail(b, view, at, photo.id);
        if photo.new {
            b.fill([at[0] + tw - 7.0, at[1] + 2.0, 5.0, 5.0], RED);
        }
        b.click(at, Click::Thumb(photo.id));
    }
}

/// Where a page shows a photo large: as wide as the screen, as high, short
/// of the room the page needs under it.
fn photo_area(content: Rect) -> Rect {
    let [x, y, w, h] = content;
    let pw = w - 6.0;
    let high = pw.min(h - HEADER - 130.0).max((pw * 0.5).floor());
    [x + 3.0, y + HEADER + 4.0, pw, high.floor()]
}

/// The photo in the big texture, in its own shape in the middle of
/// `area`, or a dark box while it comes. Where it is drawn.
fn shown_photo(b: &mut Builder, view: &View, area: Rect, id: u32) -> Rect {
    if view.shown != Some(id) {
        b.fill(area, 0x6000_0000);
        if view.unloadable.contains_key(&id) {
            b.text(area, "Impossible de charger la photo", 0xffff_b74d, true);
        } else {
            b.text(area, "Chargement...", GREY, true);
        }
        return area;
    }
    b.fill(area, 0xff00_0000);
    let picture = letterbox(area, view.shown_size);
    let paint = Paint::Sprite {
        name: PHOTO_TEXTURE.into(),
        size: view.shown_size,
    };
    b.push(picture, paint, None);
    picture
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
    let area = photo_area(content);
    let picture = shown_photo(b, view, area, id);
    b.click(picture, Click::Full);
    let mut line = area[1] + area[3] + 4.0;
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
    b.button(
        [x + 26.0, bottom - 18.0, w - 52.0, 14.0],
        "Imprimer",
        Click::Print(id),
    );
    b.button([x + 3.0, bottom, half, 16.0], "Envoyer", Click::Send);
    let delete = if confirm { "Sûr ?" } else { "Supprimer" };
    b.button([x + 6.0 + half, bottom, half, 16.0], delete, Click::Delete);
}

fn contacts(b: &mut Builder, content: Rect, view: &View, pick: Pick) {
    let title = match pick {
        Pick::Open => "Contacts",
        Pick::Photo(_) => "Envoyer à...",
        Pick::Call => "Ajouter à l'appel",
        Pick::Locate => "Localiser qui ?",
        Pick::Point(_) => "Partager avec...",
    };
    header(b, content, title);
    let [x, y, w, h] = content;
    // A photo or a point may go to everyone too.
    let to_all = matches!(pick, Pick::Photo(_) | Pick::Point(_));
    let people = view.directory.people.iter();
    let mut people: Vec<_> = people
        .filter(|p| p.contact || (to_all && p.uuid == GENERAL))
        .collect();
    // Everyone, then those online first.
    people.sort_by_key(|p| (p.uuid != GENERAL, !p.online, p.name.to_lowercase()));
    let mut top = y + HEADER + 3.0;
    if pick == Pick::Open {
        b.button(
            [x + 3.0, top, w - 6.0, 16.0],
            "+ Ajouter",
            Click::AddContact,
        );
        top += 19.0;
        let strangers = view.directory.strangers().len();
        if strangers > 0 {
            let add = [x + 3.0, top, w - 6.0, 16.0];
            b.fill(add, BLUE);
            b.text(add, &format!("À ajouter ({strangers})"), WHITE, true);
            b.click(add, Click::Strangers);
            top += 19.0;
        }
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
        let room = ((row[2] - 24.0) / CHAR) as usize;
        let number = if person.uuid == GENERAL {
            String::new()
        } else {
            format!("{:04}", person.number)
        };
        b.text(
            [row[0] + 21.0, row[1] + 2.0, row[2] - 24.0, 9.0],
            &cut(&person.name, room.saturating_sub(5)),
            WHITE,
            false,
        );
        b.text(
            [
                row[0] + row[2] - 3.0 - 4.0 * CHAR,
                row[1] + 2.0,
                4.0 * CHAR,
                9.0,
            ],
            &number,
            GREY,
            false,
        );
        if let Some((online, line)) = presence(person, view.unix) {
            dot(b, [row[0] + 21.0, row[1] + 13.0], online);
            let colour = if online { 0xff81_c784 } else { GREY };
            b.text(
                [row[0] + 27.0, row[1] + 11.0, row[2] - 30.0, 9.0],
                &cut(&line, room.saturating_sub(1)),
                colour,
                false,
            );
        } else if person.uuid == GENERAL {
            let text = [row[0] + 21.0, row[1] + 11.0, row[2] - 24.0, 9.0];
            b.text(text, "Chat général", GREY, false);
        }
        // The client does what the pick says with the one clicked.
        b.click(row, Click::Contact(person.uuid));
    }
}

/// Those who called or wrote and aren't in the contacts, each with a
/// button that adds them.
fn strangers(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "À ajouter");
    let [x, y, w, h] = content;
    let people = view.directory.strangers();
    if people.is_empty() {
        b.text([x, y + 50.0, w, 9.0], "Personne à ajouter.", WHITE, true);
        return;
    }
    for (i, person) in people.iter().enumerate() {
        let row = [x + 3.0, y + HEADER + 3.0 + i as f32 * 23.0, w - 6.0, 21.0];
        if row[1] + row[3] > y + h {
            break;
        }
        b.fill(row, 0x3000_0000);
        b.click(row, Click::Contact(person.uuid));
        let room = ((row[2] - 24.0) / CHAR) as usize;
        let text = [row[0] + 3.0, row[1] + 2.0, row[2] - 24.0, 9.0];
        b.text(text, &cut(&person.name, room), WHITE, false);
        let what = if person.called { "Appel" } else { "Message" };
        // Short: the button takes the rest of the row.
        let ago = (view.unix - person.reached).max(60);
        let line = match ago {
            0..3600 => format!("{what}, {} min", ago / 60),
            3600..86_400 => format!("{what}, {} h", ago / 3600),
            _ => format!("{what}, {} j", ago / 86_400),
        };
        let text = [text[0], row[1] + 11.0, text[2], 9.0];
        b.text(text, &line, GREY, false);
        add_button(b, [row[0] + row[2] - 18.0, row[1] + 3.0], person.uuid);
    }
}

/// A small `+` that adds `who` to the contacts.
fn add_button(b: &mut Builder, at: [f32; 2], who: u128) {
    let button = [at[0], at[1], 15.0, 15.0];
    b.fill(button, BLUE);
    b.text(button, "+", WHITE, true);
    b.click(button, Click::AddPerson(who));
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
    if let Some((online, state)) = presence(person, view.unix) {
        let width = CHAR * state.chars().count() as f32;
        let left = x + ((w - width - 6.0) / 2.0).floor();
        dot(b, [left, line + 2.0], online);
        let colour = if online { 0xff81_c784 } else { GREY };
        b.text([left + 6.0, line, width, 9.0], &state, colour, false);
    }
    line += 16.0;
    if !person.contact {
        let add = [x + 3.0, line, w - 6.0, 16.0];
        b.fill(add, BLUE);
        b.text(add, "Ajouter aux contacts", WHITE, true);
        b.click(add, Click::AddPerson(who));
        line += 19.0;
    }
    for (label, click) in [
        ("Message", Click::Chat(who)),
        ("Appeler", Click::CallPerson(who)),
        ("Envoyer une photo", Click::PhotoFor(who)),
        ("Demander sa position", Click::AskPosition(who)),
        ("Retirer", Click::RemoveContact(who)),
    ] {
        if label == "Retirer" && !person.contact {
            continue;
        }
        b.button([x + 3.0, line, w - 6.0, 16.0], label, click);
        line += 19.0;
    }
}

/// A keypad to type a four-digit number, the owner's name once known. To
/// `dial`, any number calls: the server knows what it is.
fn keypad_page(b: &mut Builder, content: Rect, view: &View, title: &str, dial: bool) {
    header(b, content, title);
    let [x, y, w, h] = content;
    let typed = if dial && !view.draft.is_empty() {
        view.draft.to_owned()
    } else {
        format!("{:_<4}", view.draft)
    };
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
        // A contact's presence, too: someone else's isn't known.
        let contact = view
            .lookup
            .and_then(|l| l.found.as_ref())
            .and_then(|(who, _)| {
                view.directory
                    .person(*who)
                    .and_then(|p| presence(p, view.unix))
            });
        let line = match contact {
            Some((_, state)) => format!("{name} · {state}"),
            None => name.to_owned(),
        };
        let room = (w / CHAR) as usize;
        b.text(
            [x, y + HEADER + 17.0, w, 9.0],
            &cut(&line, room),
            GREY,
            true,
        );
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
    let ready = if dial {
        !view.draft.is_empty()
    } else {
        view.draft.len() == 4
    };
    let confirm = [x + 3.0, last + key_h + 4.0, w - 6.0, key_h];
    b.fill(confirm, if ready { GREEN } else { BUTTON });
    b.text(
        confirm,
        if dial { "Appeler" } else { "Ajouter" },
        WHITE,
        true,
    );
    if ready {
        b.click(confirm, Click::Confirm);
    }
}

/// A number that isn't a player's, called: who answered, if anyone, once
/// the server says.
fn dialing(b: &mut Builder, content: Rect, view: &View, number: &str) {
    let [x, y, w, h] = content;
    b.fill(content, 0x9000_0000);
    let answer = view.dialed.filter(|d| d.number == number);
    let name = answer.map_or("", |d| d.name.as_str());
    let title = if name.is_empty() {
        number.to_owned()
    } else {
        format!("{number} · {name}")
    };
    b.push(
        [x + w / 2.0 - 8.0, y + 30.0, 16.0, 16.0],
        Paint::Item("minecraft:bell"),
        None,
    );
    b.text([x, y + 52.0, w, 9.0], &title, WHITE, true);
    let room = ((w - 6.0) / CHAR) as usize;
    let mut line = y + 66.0;
    match answer {
        Some(dialed) => {
            let colour = if dialed.ok { 0xff81_c784 } else { 0xffff_8a80 };
            for part in wrap(&dialed.text, room).iter().take(4) {
                b.text([x, line, w, 9.0], part, colour, true);
                line += 10.0;
            }
        }
        None => b.text([x, line, w, 9.0], "Appel...", GREY, true),
    }
    let bottom = y + h - 36.0;
    b.button([x + 3.0, bottom, w - 6.0, 16.0], "Accueil", Click::Home);
}

fn messages(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "Messages");
    let [x, y, w, h] = content;
    let mut people: Vec<_> = view
        .directory
        .people
        .iter()
        .filter(|p| p.last_sent != 0 || p.uuid == GENERAL)
        .collect();
    // The chat with everyone stays at the top.
    people.sort_by_key(|p| (p.uuid != GENERAL, std::cmp::Reverse(p.last_sent)));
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
        let general = person.uuid == GENERAL;
        b.fill(row, if general { 0x601e_88e5 } else { 0x3000_0000 });
        let mut name_x = row[0] + 3.0;
        if let Some((online, _)) = presence(person, view.unix) {
            dot(b, [name_x, row[1] + 4.0], online);
            name_x += 6.0;
        }
        b.text(
            [name_x, row[1] + 2.0, row[2] - 20.0, 9.0],
            &person.name,
            WHITE,
            false,
        );
        let room = ((row[2] - 6.0) / CHAR) as usize;
        let last = if general && person.last.is_empty() {
            "Écris au serveur !"
        } else if person.last.is_empty() {
            "[Photo]"
        } else {
            person.last.as_str()
        };
        b.text(
            [row[0] + 3.0, row[1] + 11.0, row[2] - 6.0, 9.0],
            &cut(last, room),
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

fn chat_page(b: &mut Builder, content: Rect, view: &View, with: u128) {
    let person = view.directory.person(with);
    header(
        b,
        content,
        person.map_or("Conversation", |p| p.name.as_str()),
    );
    let [x, y, w, h] = content;
    let mut top = y + HEADER + 2.0;
    if person.is_some_and(|p| !p.contact && p.uuid != GENERAL) {
        let add = [x + 3.0, top + 1.0, w - 6.0, 14.0];
        b.fill(add, BLUE);
        b.text(add, "Ajouter aux contacts", WHITE, true);
        b.click(add, Click::AddPerson(with));
        top += 18.0;
    }
    // The message being typed, at the bottom.
    let field_h = field_height(view.message, w - 6.0, 3);
    let field = [x + 3.0, y + h - field_h - 3.0, w - 6.0, field_h];
    text_field(b, field, view.message, "Écrire un message", view.blink);
    // Above the field: a photo, a video or a voice message, made and sent
    // at once.
    let row = field[1] - 17.0;
    let third = ((w - 12.0) / 3.0).floor();
    let last = [x + 9.0 + 2.0 * third, row, third, 14.0];
    let mut hint = [x, row - 2.0, w, 0.0];
    if let Some(speaking) = &view.speaking {
        recording_bar(b, [x + 3.0, row, 2.0 * third + 3.0, 14.0], speaking);
        let (label, colour) = if speaking.inside {
            ("Relâche", RED)
        } else {
            ("Annuler", BUTTON)
        };
        b.fill(last, colour);
        b.text(last, label, WHITE, true);
        b.click(last, Click::Mic(with));
        let line = if speaking.inside {
            "Relâche pour envoyer"
        } else {
            "Relâche pour annuler"
        };
        b.fill([x, row - 12.0, w, 11.0], 0x9000_0000);
        b.text([x, row - 11.0, w, 9.0], line, WHITE, true);
        hint[1] -= 12.0;
    } else {
        b.button([x + 3.0, row, third, 14.0], "Photo", Click::ChatPhoto);
        b.button(
            [x + 6.0 + third, row, third, 14.0],
            "Vidéo",
            Click::ChatVideo,
        );
        if view.message.is_empty() {
            b.button(last, "Vocal", Click::Mic(with));
        } else {
            b.fill(last, BLUE);
            b.text(last, "Envoyer", WHITE, true);
            b.click(last, Click::SendText);
        }
    }

    // The messages, the latest just above the field, older ones up.
    let Some(thread) = view.thread.filter(|t| t.with == with) else {
        b.text([x, y + 50.0, w, 9.0], "...", GREY, true);
        return;
    };
    let width = w - 24.0;
    let mut bottom = hint[1] - 2.0;
    for (i, line) in thread.lines.iter().enumerate().rev().skip(view.older) {
        let mut texts = Vec::new();
        let [bw, bh] = if let Some(place) = &line.point {
            [
                width.min(132.0),
                if offered(view, line, place) {
                    41.0
                } else {
                    24.0
                },
            ]
        } else if line.memo != 0 {
            [width.min(120.0), 18.0]
        } else if line.clip != 0 {
            [68.0, 40.0]
        } else if line.photo != 0 {
            // In the photo's shape, once its thumbnail says it.
            let shape = view.thumbs.get(&line.photo).copied().unwrap_or([4.0, 3.0]);
            let [_, _, tw, th] = letterbox([0.0, 0.0, 64.0, 64.0], shape);
            [tw + 4.0, th + 4.0]
        } else {
            texts = wrap(&line.text, (width / CHAR) as usize);
            let longest = texts.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            [longest as f32 * CHAR + 6.0, 9.0 * texts.len() as f32 + 3.0]
        };
        // Who wrote, above what they wrote to everyone.
        let name_h = if line.author.is_empty() { 0.0 } else { 10.0 };
        let at_y = bottom - bh;
        if at_y - name_h < top {
            break;
        }
        let side = |wide: f32| {
            if line.mine {
                x + w - 3.0 - wide
            } else {
                x + 3.0
            }
        };
        if name_h > 0.0 {
            let name = cut(&line.author, (width / CHAR) as usize);
            let name_w = name.chars().count() as f32 * CHAR;
            b.text([side(name_w), at_y - 9.0, name_w, 9.0], &name, GREY, false);
        }
        bottom = at_y - name_h - 3.0;

        let bubble = [side(bw), at_y, bw, bh];
        let colour = if line.mine { BLUE } else { 0xff42_4550 };
        if line.memo != 0 {
            memo_bubble(b, view, bubble, colour, line);
            b.click(bubble, Click::Memo(line.memo));
            continue;
        }
        b.fill(bubble, colour);
        if let Some(place) = &line.point {
            point_bubble(b, view, bubble, place);
            if offered(view, line, place) {
                let add = [bubble[0] + 3.0, at_y + 24.0, bw - 6.0, 14.0];
                b.fill(add, GREEN);
                b.text(add, "Ajouter à ma carte", WHITE, true);
                b.click(add, Click::AddPoint(i));
            }
            continue;
        }
        let inner = [bubble[0] + 2.0, at_y + 2.0, bw - 4.0, bh - 4.0];
        if line.clip != 0 {
            poster(b, view, inner, line.clip);
            // A play button, and the length on a dark strip.
            let [sx, sy, sw, sh] = inner;
            let button = [sx + sw / 2.0 - 7.0, sy + 7.0, 14.0, 13.0];
            b.fill(button, 0xb000_0000);
            play_sign(b, [button[0] + 5.0, button[1] + 2.0], WHITE);
            b.fill([sx, sy + sh - 10.0, sw, 10.0], 0x9000_0000);
            let length = duration(u32::from(line.seconds));
            b.text([sx, sy + sh - 9.0, sw, 9.0], &length, WHITE, true);
            b.click(bubble, Click::Clip(line.clip));
        } else if line.photo != 0 {
            thumbnail(b, view, inner, line.photo);
            b.click(bubble, Click::Picture(line.photo));
        }
        for (i, text) in texts.iter().enumerate() {
            let at = [bubble[0] + 3.0, at_y + 2.0 + 9.0 * i as f32, bw, 9.0];
            b.text(at, text, WHITE, false);
        }
    }
}

fn call(b: &mut Builder, content: Rect, view: &View) {
    let [x, y, w, h] = content;
    b.fill(content, 0x9000_0000);
    let round = 24.0;
    let bottom = y + h - round - 12.0;
    match view.call {
        Call::Idle => {
            b.text([x, y + 52.0, w, 9.0], "Appel terminé", GREY, true);
            b.button([x + 3.0, bottom, w - 6.0, 16.0], "Accueil", Click::Home);
        }
        Call::Ringing { name, others, .. } => {
            b.push(
                [x + w / 2.0 - 8.0, y + 30.0, 16.0, 16.0],
                Paint::Item("minecraft:player_head"),
                None,
            );
            b.text([x, y + 52.0, w, 9.0], name, WHITE, true);
            b.text([x, y + 64.0, w, 9.0], "t'appelle", GREY, true);
            let room = ((w - 6.0) / CHAR) as usize;
            let others = match &others[..] {
                [] => Vec::new(),
                others => wrap(&others.join(", "), room),
            };
            for (i, line) in others.iter().take(3).enumerate() {
                let label = if i == 0 {
                    format!("avec {line}")
                } else {
                    line.clone()
                };
                b.text([x, y + 78.0 + 10.0 * i as f32, w, 9.0], &label, GREY, true);
            }
            let decline = [x + w / 4.0 - round / 2.0, bottom, round, round];
            let accept = [x + 3.0 * w / 4.0 - round / 2.0, bottom, round, round];
            b.fill(decline, RED);
            b.text(decline, "X", WHITE, true);
            b.click(decline, Click::Answer(false));
            b.fill(accept, GREEN);
            b.text(accept, "OK", WHITE, true);
            b.click(accept, Click::Answer(true));
        }
        Call::On { people, secs } => {
            let state = match secs {
                Some(_) => format!("En ligne · {}", duration(view.call_secs)),
                None => "Appel en cours...".to_owned(),
            };
            b.text([x, y + 6.0, w, 9.0], &state, WHITE, true);
            let mut line = y + 20.0;
            // The others' cameras, the first big, the next two side by side.
            let filming: Vec<_> = people
                .iter()
                .filter(|p| view.videos.contains_key(&p.uuid))
                .collect();
            for (i, peer) in filming.iter().take(3).enumerate() {
                let (tw, at_x) = if i == 0 {
                    (w - 6.0, x + 3.0)
                } else {
                    let half = ((w - 9.0) / 2.0).floor();
                    (half, x + 3.0 + (i - 1) as f32 * (half + 3.0))
                };
                let th = (tw * 9.0 / 16.0).floor();
                let tile = [at_x, line, tw, th];
                video(b, view, tile, peer.uuid);
                b.text(
                    [tile[0] + 2.0, tile[1] + th - 10.0, tw, 9.0],
                    &peer.name,
                    WHITE,
                    false,
                );
                if i != 1 {
                    line += th + 3.0;
                }
            }
            if view.videos.contains_key(&SELF) {
                let me = [x + w - 3.0 - 48.0, y + 3.0, 48.0, 27.0];
                video(b, view, me, SELF);
                b.button(
                    [me[0], me[1] + me[3] + 2.0, me[2], 12.0],
                    "Tourner",
                    Click::Rotate,
                );
            }
            for peer in people {
                let row = [x + 3.0, line, w - 6.0, 18.0];
                if row[1] + row[3] > bottom - 42.0 {
                    break;
                }
                b.fill(row, 0x3000_0000);
                b.push(
                    [row[0] + 1.0, row[1] + 1.0, 16.0, 16.0],
                    Paint::Item("minecraft:player_head"),
                    None,
                );
                b.text(
                    [row[0] + 20.0, row[1] + 1.0, row[2] - 22.0, 9.0],
                    &peer.name,
                    WHITE,
                    false,
                );
                let (state, colour) = if peer.ringing {
                    ("ça sonne...", GREY)
                } else {
                    ("en ligne", 0xff81_c784)
                };
                b.text(
                    [row[0] + 20.0, row[1] + 9.0, row[2] - 22.0, 9.0],
                    state,
                    colour,
                    false,
                );
                let person = view.directory.person(peer.uuid);
                if person.is_some_and(|p| !p.contact) {
                    add_button(b, [row[0] + row[2] - 17.0, row[1] + 1.5], peer.uuid);
                }
                line += 20.0;
            }
            if people.len() + 1 < crate::calls::MAX_MEMBERS {
                b.button(
                    [x + 3.0, bottom - 20.0, w - 6.0, 16.0],
                    "+ Ajouter",
                    Click::Pick(Pick::Call),
                );
            }
            // My camera: off, what I see, or my face.
            if secs.is_some() {
                let third = ((w - 12.0) / 3.0).floor();
                let row = bottom - 38.0;
                for (i, (label, lens)) in [
                    ("Sans vidéo", Lens::Off),
                    ("Ma vue", Lens::View),
                    ("Mon visage", Lens::Face),
                ]
                .into_iter()
                .enumerate()
                {
                    let at = [x + 3.0 + i as f32 * (third + 3.0), row, third, 15.0];
                    b.fill(at, if view.lens == lens { BLUE } else { BUTTON });
                    b.text(at, label, WHITE, true);
                    b.click(at, Click::CallLens(lens));
                }
            }
            let hang_up = [x + w / 2.0 - round / 2.0, bottom + 2.0, round, round - 2.0];
            b.fill(hang_up, RED);
            b.text(hang_up, "Quitter", WHITE, true);
            b.click(hang_up, Click::HangUp);
        }
    }
}

fn locate(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "Localiser");
    let [x, y, w, h] = content;
    let mut line = y + HEADER + 3.0;
    b.button(
        [x + 3.0, line, w - 6.0, 16.0],
        "Demander une position",
        Click::Pick(Pick::Locate),
    );
    line += 20.0;
    let room = ((w - 30.0) / CHAR) as usize;
    let fits = |line: f32, height: f32| line + height <= y + h;
    let locate = view.locate;
    if !locate.seeing.is_empty() && h >= 230.0 {
        line = compass(b, [x, line, w, h], view) + 4.0;
    }
    if locate.is_empty() {
        b.text(
            [x, line + 16.0, w, 9.0],
            "Personne pour l'instant.",
            WHITE,
            true,
        );
        b.text([x, line + 30.0, w, 9.0], "Demande à un contact", GREY, true);
        b.text(
            [x, line + 40.0, w, 9.0],
            "de partager sa position.",
            GREY,
            true,
        );
        return;
    }
    for (who, name) in &locate.asked_by {
        if !fits(line, 30.0) {
            return;
        }
        b.fill([x + 3.0, line, w - 6.0, 30.0], 0x50b7_1c1c);
        let text = cut(&format!("{name} veut te voir"), room + 4);
        b.text([x + 6.0, line + 2.0, w - 9.0, 9.0], &text, WHITE, false);
        let half = ((w - 15.0) / 2.0).floor();
        let yes = [x + 6.0, line + 12.0, half, 15.0];
        let no = [x + 9.0 + half, line + 12.0, half, 15.0];
        b.fill(yes, GREEN);
        b.text(yes, "Accepter", WHITE, true);
        b.click(yes, Click::LocateAnswer(*who, true));
        b.fill(no, RED);
        b.text(no, "Refuser", WHITE, true);
        b.click(no, Click::LocateAnswer(*who, false));
        line += 33.0;
    }
    for spot in &locate.seeing {
        if !fits(line, 20.0) {
            return;
        }
        let row = [x + 3.0, line, w - 6.0, 20.0];
        b.fill(row, 0x3000_0000);
        let turn = view.here.and_then(|h| bearing(h, spot)).map(|(_, t)| t);
        if let Some(degrees) = turn {
            b.push(
                [row[0] + 2.0, row[1] + 2.0, 16.0, 16.0],
                Paint::Arrow {
                    degrees,
                    colour: 0xffff_d54f,
                },
                None,
            );
        }
        let text = [row[0] + 20.0, row[1] + 2.0, row[2] - 34.0, 9.0];
        b.text(text, &cut(&spot.name, room), WHITE, false);
        let (far, colour) = match turn {
            Some(_) => (blocks(view.here, spot), GREY),
            None => (format!("! {}", blocks(view.here, spot)), 0xffff_b74d),
        };
        b.text([text[0], text[1] + 9.0, text[2], 9.0], &far, colour, false);
        let stop = [row[0] + row[2] - 12.0, row[1] + 4.0, 11.0, 12.0];
        b.fill(stop, 0x60ff_ffff);
        b.text(stop, "x", WHITE, true);
        b.click(stop, Click::StopSeeing(spot.uuid));
        line += 22.0;
    }
    for (who, name) in &locate.shown_to {
        if !fits(line, 20.0) {
            return;
        }
        let row = [x + 3.0, line, w - 6.0, 20.0];
        b.fill(row, 0x3000_0000);
        b.text(
            [row[0] + 3.0, row[1] + 2.0, row[2], 9.0],
            &cut(name, room),
            WHITE,
            false,
        );
        b.text(
            [row[0] + 3.0, row[1] + 11.0, row[2], 9.0],
            "voit ta position",
            GREY,
            false,
        );
        let stop = [row[0] + row[2] - 42.0, row[1] + 3.0, 40.0, 14.0];
        b.fill(stop, RED);
        b.text(stop, "Arrêter", WHITE, true);
        b.click(stop, Click::StopSharing(*who));
        line += 22.0;
    }
    for (_, name) in &locate.asking {
        if !fits(line, 10.0) {
            return;
        }
        let text = cut(&format!("En attente : {name}"), room + 4);
        b.text([x + 4.0, line, w - 6.0, 9.0], &text, GREY, false);
        line += 10.0;
    }
}

/// The map of what the player saw, with them and their points on it.
fn map(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "Carte");
    let [x, y, w, h] = content;
    b.button([x + w - 47.0, y + 2.0, 44.0, 14.0], "Points", Click::Points);
    let area = map_area(content);
    let [ax, ay, aw, ah] = area;
    b.fill(
        area,
        0xff00_0000 | u32::from_be_bytes([0, PAPER[0], PAPER[1], PAPER[2]]),
    );
    let line = [x, ay + ah, w, h - HEADER - ah];
    b.fill(line, 0xc010_1218);
    let line = [x + 2.0, line[1] + 2.0, w - 4.0, 9.0];
    let MapView { look, points, .. } = view.map;
    let middle = ay + (ah / 2.0).floor();
    match view.map.signal {
        Signal::On => {}
        Signal::Searching => {
            b.text([x, middle, w, 9.0], "Recherche du réseau...", GREY, true);
            return;
        }
        Signal::Lost => {
            b.text(
                [x, middle - 12.0, w, 9.0],
                "Pas de réseau ici.",
                WHITE,
                true,
            );
            b.text([x, middle, w, 9.0], "Même les ondes", GREY, true);
            b.text([x, middle + 10.0, w, 9.0], "ont trop chaud.", GREY, true);
            return;
        }
    }

    // Two clips don't nest: the screen's is set again after the map's.
    b.push(content, Paint::Unclip, None);
    b.push(area, Paint::Clip, None);
    if let Some(sheet) = view.map.sheet {
        let name = MAP_TEXTURE.to_owned();
        let size = SHEET.map(|n| n as f32);
        b.push(sheet.rect(&look, area), Paint::Sprite { name, size }, None);
    }
    b.click(area, Click::Land);
    let over = inside(area, view.mouse);
    let mut pointed = None;
    for point in points {
        if view
            .here
            .is_none_or(|h| h.dimension != point.place.dimension)
        {
            continue;
        }
        let [px, py] = look.on_screen(area, middle_of(&point.place));
        if px < ax - 4.0 || px > ax + aw + 4.0 || py < ay || py > ay + ah + 10.0 {
            continue;
        }
        let head = pin(b, [px, py], point.place.colour);
        b.click(head, Click::Point(point.id));
        if over && inside(head, view.mouse) {
            pointed = Some((&point.place, head));
        }
    }
    if let Some(here) = view.here {
        let [px, py] = look.on_screen(area, [here.pos[0], here.pos[2]]);
        let arrow = Paint::Arrow {
            degrees: here.yaw + 180.0,
            colour: WHITE,
        };
        b.push([px - 7.0, py - 7.0, 14.0, 14.0], arrow, None);
    }
    if let Some((place, head)) = pointed {
        let wide = place.name.chars().count() as f32 * CHAR + 6.0;
        let left = (head[0] + head[2] / 2.0 - wide / 2.0).clamp(ax, (ax + aw - wide).max(ax));
        let label = [left.floor(), (head[1] - 12.0).max(ay), wide, 11.0];
        b.fill(label, 0xe010_1218);
        b.text(label, &place.name, WHITE, true);
    }
    b.push(area, Paint::Unclip, None);
    b.push(content, Paint::Clip, None);

    let button = |b: &mut Builder, rect: Rect, label: &str, click: Click| {
        b.fill(rect, 0xd020_232b);
        b.text(rect, label, WHITE, true);
        b.click(rect, click);
    };
    let bottom = ay + ah - 18.0;
    button(
        b,
        [x + 3.0, bottom, 74.0, 15.0],
        "+ Point ici",
        Click::PointHere,
    );
    let right = x + w - 18.0;
    let follow = [right, bottom, 15.0, 15.0];
    button(b, follow, "", Click::MapFollow);
    let lit = if look.follow { 0xff64_b5f6 } else { WHITE };
    b.fill([right + 7.0, bottom + 2.0, 1.0, 11.0], lit);
    b.fill([right + 2.0, bottom + 7.0, 11.0, 1.0], lit);
    b.fill([right + 5.0, bottom + 5.0, 5.0, 5.0], lit);
    button(
        b,
        [right, bottom - 18.0, 15.0, 15.0],
        "-",
        Click::MapZoom(false),
    );
    button(
        b,
        [right, bottom - 35.0, 15.0, 15.0],
        "+",
        Click::MapZoom(true),
    );

    let Some(here) = view.here else {
        return;
    };
    let text = if let Some((place, _)) = pointed {
        format!(
            "{} · {}",
            at_text(place.at),
            blocks(view.here, &spot_of(place, here))
        )
    } else if over {
        let at = look.spot(area, view.mouse).map(|v| v.floor() as i32);
        let far =
            (f64::from(at[0]) + 0.5 - here.pos[0]).hypot(f64::from(at[1]) + 0.5 - here.pos[2]);
        format!("{} · {}", at_text(at), blocks_of(far.round() as u32))
    } else {
        let [px, py, pz] = here.pos.map(|v| v.floor() as i32);
        format!("X {px}  Y {py}  Z {pz}")
    };
    b.text(line, &cut(&text, (line[2] / CHAR) as usize), GREY, true);
}

/// `-1204, 88`: a block's x and z.
fn at_text([x, z]: [i32; 2]) -> String {
    format!("{x}, {z}")
}

/// The middle of a point's block.
fn middle_of(place: &Place) -> [f64; 2] {
    place.at.map(|v| f64::from(v) + 0.5)
}

/// A place as a position at the player's own height: how far it is, and
/// which way, is said as of the players they see.
fn spot_of(place: &Place, here: &Here) -> Spot {
    let [x, z] = middle_of(place);
    Spot {
        uuid: 0,
        name: place.name.clone(),
        dimension: place.dimension.clone(),
        pos: [x, here.pos[1], z],
    }
}

fn point_colour(colour: u8) -> u32 {
    POINT_COLOURS[usize::from(colour) % POINT_COLOURS.len()]
}

/// A pin of a point's colour, its tip at `at`. Where its head is.
fn pin(b: &mut Builder, at: [f32; 2], colour: u8) -> Rect {
    let [x, y] = at.map(f32::floor);
    let (edge, colour) = (0xff10_1218, point_colour(colour));
    b.fill([x - 3.0, y - 11.0, 6.0, 8.0], edge);
    b.fill([x - 4.0, y - 10.0, 8.0, 6.0], edge);
    b.fill([x - 2.0, y - 3.0, 4.0, 2.0], edge);
    b.fill([x - 1.0, y - 1.0, 2.0, 1.0], edge);
    b.fill([x - 2.0, y - 10.0, 4.0, 6.0], colour);
    b.fill([x - 3.0, y - 9.0, 6.0, 4.0], colour);
    b.fill([x - 1.0, y - 4.0, 2.0, 2.0], colour);
    b.fill([x - 1.0, y - 8.0, 2.0, 2.0], WHITE);
    [x - 5.0, y - 12.0, 10.0, 12.0]
}

/// The player's points, the nearest first, `scroll` of them passed.
fn points(b: &mut Builder, content: Rect, view: &View, scroll: usize) {
    header(b, content, "Mes points");
    let [x, y, w, h] = content;
    if view.map.points.is_empty() {
        let middle = y + 60.0;
        b.text([x, middle, w, 9.0], "Aucun point.", WHITE, true);
        b.text(
            [x, middle + 14.0, w, 9.0],
            "Clic droit sur la carte",
            GREY,
            true,
        );
        b.text([x, middle + 24.0, w, 9.0], "pour en poser un.", GREY, true);
        return;
    }
    let way = |p: &Point| view.here.and_then(|h| bearing(h, &spot_of(&p.place, h)));
    let mut points: Vec<_> = view.map.points.iter().map(|p| (way(p), p)).collect();
    points.sort_by_key(|(way, _)| way.map_or(u32::MAX, |(far, _)| far));
    let room = ((w - 46.0) / CHAR) as usize;
    for (i, (way, point)) in points.into_iter().skip(scroll).enumerate() {
        let row = [x + 3.0, y + HEADER + 3.0 + i as f32 * 22.0, w - 6.0, 20.0];
        if row[1] + row[3] > y + h {
            break;
        }
        b.fill(row, 0x3000_0000);
        pin(b, [row[0] + 10.0, row[1] + 16.0], point.place.colour);
        let text = [row[0] + 20.0, row[1] + 2.0, row[2] - 40.0, 9.0];
        b.text(text, &cut(&point.place.name, room), WHITE, false);
        let far = match way {
            Some((far, _)) => blocks_of(far),
            None => dimension_name(&point.place.dimension),
        };
        b.text([text[0], text[1] + 9.0, text[2], 9.0], &far, GREY, false);
        if let Some((_, degrees)) = way {
            let arrow = Paint::Arrow {
                degrees,
                colour: point_colour(point.place.colour),
            };
            b.push(
                [row[0] + row[2] - 18.0, row[1] + 3.0, 14.0, 14.0],
                arrow,
                None,
            );
        }
        b.click(row, Click::Point(point.id));
    }
}

/// Point `id`, or a new one: its name and colour, where it is, and what to
/// do with it.
fn point(b: &mut Builder, content: Rect, view: &View, id: u32, confirm: bool) {
    let kept = view.map.points.iter().find(|p| p.id == id);
    let title = if kept.is_some() {
        "Point"
    } else {
        "Nouveau point"
    };
    header(b, content, title);
    let [x, y, w, _] = content;
    let Some(place) = view.map.pin else {
        return;
    };
    let mut line = y + HEADER + 6.0;
    let field = [x + 3.0, line, w - 6.0, 13.0];
    text_field(b, field, view.point_name, "Nom du point", view.blink);
    line += 19.0;
    let pitch = ((w - 6.0) / POINT_COLOURS.len() as f32).floor();
    let side = (pitch - 3.0).min(16.0);
    let left = x + ((w - pitch * POINT_COLOURS.len() as f32 + pitch - side) / 2.0).floor();
    for (i, colour) in POINT_COLOURS.into_iter().enumerate() {
        let tile = [left + pitch * i as f32, line, side, side];
        if i == usize::from(place.colour) {
            b.fill(
                [tile[0] - 1.0, tile[1] - 1.0, side + 2.0, side + 2.0],
                WHITE,
            );
        }
        b.fill(tile, colour);
        b.click(tile, Click::PointColour(i as u8));
    }
    line += side + 7.0;
    b.text([x, line, w, 9.0], &at_text(place.at), WHITE, true);
    let far = view.here.map(|h| blocks(view.here, &spot_of(place, h)));
    b.text(
        [x, line + 11.0, w, 9.0],
        &far.unwrap_or_default(),
        GREY,
        true,
    );
    line += 27.0;
    let mut button = |label: &str, colour: u32, click: Click| {
        let rect = [x + 3.0, line, w - 6.0, 16.0];
        b.fill(rect, colour);
        b.text(rect, label, WHITE, true);
        b.click(rect, click);
        line += 19.0;
    };
    let Some(kept) = kept else {
        button("Poser le point", GREEN, Click::SavePoint);
        return;
    };
    if kept.place.colour != place.colour || kept.place.name != view.point_name.text() {
        button("Enregistrer", BLUE, Click::SavePoint);
    }
    button("Voir sur la carte", BUTTON, Click::ShowPoint);
    button("Partager", BUTTON, Click::Pick(Pick::Point(id)));
    let delete = if confirm { "Vraiment ?" } else { "Supprimer" };
    button(
        delete,
        if confirm { RED } else { BUTTON },
        Click::DeletePoint(id),
    );
}

/// Whether the phone offers to add the point of a message: one from
/// someone else, not on the map yet.
fn offered(view: &View, line: &Line, place: &Place) -> bool {
    let there = |p: &Point| p.place.at == place.at && p.place.dimension == place.dimension;
    !line.mine && !view.map.points.iter().any(there)
}

/// A point sent: its name, where it is and how far.
fn point_bubble(b: &mut Builder, view: &View, bubble: Rect, place: &Place) {
    let [x, y, w, _] = bubble;
    b.fill([x + 3.0, y + 3.0, 13.0, 18.0], 0xc010_1218);
    pin(b, [x + 9.5, y + 18.0], place.colour);
    let text = [x + 19.0, y + 3.0, w - 21.0, 9.0];
    let room = (text[2] / CHAR) as usize;
    b.text(text, &cut(&place.name, room), WHITE, false);
    let far = match view.here {
        Some(here) => blocks(view.here, &spot_of(place, here)),
        None => at_text(place.at),
    };
    b.text(
        [text[0], y + 13.0, text[2], 9.0],
        &cut(&far, room),
        GREY,
        false,
    );
}

/// A compass to the nearest of those the player sees, at the top of
/// `area`: the cardinal points turn as they look, the needle points to
/// them, with how far and how much higher. Where the next line goes.
fn compass(b: &mut Builder, area: Rect, view: &View) -> f32 {
    let [x, top, w, _] = area;
    let yaw = view.here.map_or(0.0, |h| h.yaw);
    let size = (w - 50.0).clamp(50.0, 96.0).floor();
    let r = size / 2.0;
    let centre = [(x + w / 2.0).floor(), top + 8.0 + r];
    let ring = [centre[0] - r, centre[1] - r, size, size];
    b.push(ring, Paint::Disc(0xff15_171c), None);
    b.push(ring, Paint::Ring(0xff60_6878), None);
    // Straight ahead: a white mark at the top.
    let mark = [centre[0] - 4.0, top, 8.0, 8.0];
    b.push(
        mark,
        Paint::Arrow {
            degrees: 180.0,
            colour: WHITE,
        },
        None,
    );
    for (letter, towards, colour) in [
        ("N", 180.0, RED),
        ("E", -90.0, GREY),
        ("S", 0.0, GREY),
        ("O", 90.0, GREY),
    ] {
        let t = (towards - yaw).to_radians();
        let at = [
            centre[0] + (r - 9.0) * t.sin(),
            centre[1] - (r - 9.0) * t.cos(),
        ];
        b.text([at[0] - 4.0, at[1] - 4.0, 8.0, 8.0], letter, colour, true);
    }
    // The nearest in this dimension, else the first one.
    let seeing = &view.locate.seeing;
    let ways: Vec<_> = seeing
        .iter()
        .map(|s| (s, view.here.and_then(|h| bearing(h, s))))
        .collect();
    let nearest = ways
        .iter()
        .filter_map(|(s, way)| way.map(|w| (*s, w)))
        .min_by_key(|(_, (blocks, _))| *blocks);
    let mut line = centre[1] + r + 4.0;
    match nearest {
        Some((spot, (blocks, turn))) => {
            if blocks < BESIDE {
                let dot = [centre[0] - 4.0, centre[1] - 4.0, 8.0, 8.0];
                b.push(dot, Paint::Disc(0xffff_d54f), None);
            } else {
                let needle = r * 1.1;
                let at = [
                    centre[0] - needle / 2.0,
                    centre[1] - needle / 2.0,
                    needle,
                    needle,
                ];
                b.push(
                    at,
                    Paint::Arrow {
                        degrees: turn,
                        colour: 0xffff_d54f,
                    },
                    None,
                );
            }
            let room = (w / CHAR) as usize;
            b.text([x, line, w, 9.0], &cut(&spot.name, room), WHITE, true);
            line += 10.0;
            let rise = view
                .here
                .map_or(0, |h| (spot.pos[1] - h.pos[1]).round() as i32);
            let height = match rise {
                0 => "à ta hauteur".to_owned(),
                r if r > 0 => format!("{r} plus haut"),
                r => format!("{} plus bas", -r),
            };
            let far = format!("{} · {height}", blocks_of(blocks));
            b.text([x, line, w, 9.0], &cut(&far, room), GREY, true);
        }
        None => {
            let spot = &seeing[0];
            b.text([x, centre[1] - 4.0, w, 9.0], "!", 0xffff_b74d, true);
            let room = (w / CHAR) as usize;
            b.text([x, line, w, 9.0], &cut(&spot.name, room), WHITE, true);
            line += 10.0;
            let far = cut(&blocks(view.here, spot), room);
            b.text([x, line, w, 9.0], &far, 0xffff_b74d, true);
        }
    }
    line + 10.0
}

/// `143 blocs`.
fn blocks_of(blocks: u32) -> String {
    if blocks == 1 {
        "1 bloc".into()
    } else {
        format!("{blocks} blocs")
    }
}

/// The name of the app `page` is in, as someone else sees it on the phone.
pub fn app_name(page: &Page) -> &'static str {
    match page {
        Page::Home => "Accueil",
        Page::Gallery { .. } | Page::Photo { .. } | Page::Print { .. } => "Galerie",
        Page::Caption => "Appareil photo",
        Page::Contacts { .. } | Page::Contact(_) | Page::AddContact | Page::Strangers => "Contacts",
        Page::Messages | Page::Chat(_) | Page::Picture { .. } => "Messages",
        Page::Dialer | Page::Dialing(_) | Page::Call => "Téléphone",
        Page::Locate => "Localiser",
        Page::Map | Page::Points { .. } | Page::Point { .. } => "Carte",
        Page::Music | Page::Watch { .. } => "Musique et vidéos",
        Page::Shop | Page::Ad(_) => "leboncoin",
        Page::Seen { .. } => "Téléphone",
    }
}

/// Someone else's phone, from what it shows ([`Glance`]), drawn by the
/// same pages as the player's own, `size` the GUI's: their home screen,
/// their music or their call; only the name of another app.
pub fn glance(glance: &Glance, size: [f32; 2], now: Local, unix: i64) -> Vec<Widget> {
    let title = glance.title.clone();
    let mut call = Call::Idle;
    let mut music = Music::default();
    let page = match glance.app {
        Glance::MUSIC => {
            music = Music {
                available: true,
                playing: Some(crate::proto::Track {
                    title,
                    url: String::new(),
                    seconds: glance.total,
                }),
                paused: glance.paused,
                volume: 100,
                ..Music::default()
            };
            Page::Music
        }
        Glance::CALL => {
            call = Call::On {
                people: vec![crate::proto::Peer {
                    uuid: 0,
                    name: title,
                    ringing: false,
                }],
                secs: Some(glance.secs),
            };
            Page::Call
        }
        Glance::RINGING => {
            call = Call::Ringing {
                from: 0,
                name: title,
                others: Vec::new(),
            };
            Page::Call
        }
        Glance::CAMERA => Page::Seen {
            title: "Appareil photo".into(),
            camera: true,
        },
        Glance::PRIVATE => Page::Seen {
            title,
            camera: false,
        },
        _ => Page::Home,
    };
    let none = HashMap::new();
    let field = Field::default();
    build(&View {
        album: &Album::default(),
        page: &page,
        size,
        slide: 1.0,
        now,
        unix,
        thumbs: &HashMap::new(),
        shown_size: [1.0, 1.0],
        unloadable: &HashMap::new(),
        shown: None,
        directory: &Directory::default(),
        thread: None,
        older: 0,
        lookup: None,
        dialed: None,
        draft: "",
        message: &field,
        search: &field,
        caption: &field,
        blink: false,
        shot: None,
        shot_to_chat: false,
        call: &call,
        call_secs: glance.secs,
        locate: &Locate::default(),
        music: &music,
        here: None,
        mouse: [-1.0, -1.0],
        game: None,
        videos: &none,
        lens: Lens::Off,
        elapsed: glance.secs,
        posters: &HashMap::new(),
        watching: None,
        shop: &Shop::default(),
        talks: &HashMap::new(),
        shop_renew: 0,
        speaking: None,
        heard: None,
        format: String::new(),
        map: MapView::default(),
        point_name: &Field::default(),
    })
}

/// An app of someone else's: its name, and grey lines for what is theirs.
fn seen(b: &mut Builder, content: Rect, title: &str, camera: bool) {
    let [x, y, w, h] = content;
    if camera {
        b.fill(content, 0xff10_1216);
        b.text([x, y + 4.0, w, 9.0], title, GREY, true);
        let r = (w / 6.0).clamp(6.0, 14.0).floor();
        let button = [x + w / 2.0 - r, y + h - 2.0 * r - 8.0, 2.0 * r, 2.0 * r];
        b.push(button, Paint::Disc(WHITE), None);
        b.push(button, Paint::Ring(0xff80_8080), None);
        return;
    }
    header(b, content, title);
    let mut line = y + HEADER + 6.0;
    for i in 0.. {
        if line + 14.0 > y + h {
            break;
        }
        let long = [0.8, 0.55, 0.7, 0.45][i % 4];
        b.fill([x + 4.0, line, 10.0, 10.0], 0x40ff_ffff);
        b.fill([x + 18.0, line + 1.0, (w - 24.0) * long, 3.0], 0x50ff_ffff);
        b.fill(
            [x + 18.0, line + 6.0, (w - 24.0) * long * 0.6, 3.0],
            0x30ff_ffff,
        );
        line += 16.0;
    }
}

/// A bottle cap: a little gold disc with a dark rim.
fn cap_icon(b: &mut Builder, at: [f32; 2]) {
    let [x, y] = at;
    b.fill([x + 1.0, y, 5.0, 7.0], 0xff8d_6e00);
    b.fill([x, y + 1.0, 7.0, 5.0], 0xff8d_6e00);
    b.fill([x + 1.0, y + 1.0, 5.0, 5.0], 0xffff_d54f);
    b.fill([x + 2.0, y + 2.0, 2.0, 2.0], 0xffff_f59d);
}

/// A house drawn as an outline, white on leboncoin's orange, in a 26 pixel tile.
fn house_outline(b: &mut Builder, tile: Rect) {
    let [x, y, _, _] = tile;
    // The roof, two pixels thick, from the top down to the eaves.
    for i in 0..8 {
        let i = i as f32;
        b.fill([x + 12.0 - i, y + 5.0 + i, 2.0, 1.0], WHITE);
        b.fill([x + 12.0 + i, y + 5.0 + i, 2.0, 1.0], WHITE);
    }
    // The walls and the floor.
    b.fill([x + 7.0, y + 12.0, 2.0, 9.0], WHITE);
    b.fill([x + 17.0, y + 12.0, 2.0, 9.0], WHITE);
    b.fill([x + 7.0, y + 19.0, 12.0, 2.0], WHITE);
    // The door.
    b.fill([x + 11.0, y + 14.0, 2.0, 5.0], WHITE);
    b.fill([x + 14.0, y + 14.0, 2.0, 5.0], WHITE);
    b.fill([x + 11.0, y + 14.0, 5.0, 2.0], WHITE);
}

/// "1 capsule", "5 capsules".
fn caps_text(n: u32) -> String {
    format!("{n} capsule{}", if n > 1 { "s" } else { "" })
}

/// A square with its corners cut by a pixel.
fn rounded(b: &mut Builder, rect: Rect, colour: u32) {
    let [x, y, w, h] = rect;
    b.fill([x + 1.0, y, w - 2.0, h], colour);
    b.fill([x, y + 1.0, w, h - 2.0], colour);
}

/// The offer's instrument, as the game draws it worn as it is, on a square
/// tinted with its rarity's colour.
fn offer_icon(b: &mut Builder, at: [f32; 2], offer: &crate::proto::Listing) {
    let rarity = usize::from(offer.rarity.min(4));
    let tint = (RARITY_COLOURS[rarity] & 0x00ff_ffff) | 0x5000_0000;
    rounded(b, [at[0], at[1], 20.0, 20.0], tint);
    // The instruments mod's ids, and how worn its items are for each wear.
    let suffix = ["", "_uncommon", "_rare", "_epic", "_legendary"][rarity];
    let durability: f64 = [250.0, 400.0, 700.0, 1100.0, 1700.0][rarity];
    let wear: f64 = [0.0, 0.6, 0.85][usize::from(offer.wear.min(2))];
    let paint = Paint::Stack {
        item: format!("instruments:{}{suffix}", offer.kind),
        damage: (wear * durability).round() as u32,
    };
    b.push([at[0] + 2.0, at[1] + 2.0, 16.0, 16.0], paint, None);
}

/// What the player and the seller said about an offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Say {
    pub mine: bool,
    pub text: String,
}

/// Adds to `talks` what the seller answered to the player's haggles,
/// from the offers just received; talks about offers gone are dropped.
/// `heard` keeps the last price and reply seen for each offer.
pub fn hear_haggles(
    talks: &mut HashMap<u32, Vec<Say>>,
    heard: &mut HashMap<u32, (u32, String)>,
    shop: &Shop,
) {
    let there = |id: &u32| shop.offers.iter().any(|o| o.id == *id);
    talks.retain(|id, _| there(id));
    heard.retain(|id, _| there(id));
    for offer in shop.offers.iter().filter(|o| !o.reply.is_empty()) {
        let now = (offer.price, offer.reply.clone());
        if heard.get(&offer.id) == Some(&now) {
            continue;
        }
        let talk = talks.entry(offer.id).or_default();
        talk.push(Say {
            mine: true,
            text: "Tu me la fais à moins ?".into(),
        });
        talk.push(Say {
            mine: false,
            text: format!("{} Nouveau prix : {}.", offer.reply, caps_text(offer.price)),
        });
        heard.insert(offer.id, now);
    }
}

fn shop(b: &mut Builder, content: Rect, view: &View) {
    header_in(b, content, "leboncoin", ORANGE);
    let [x, y, w, h] = content;
    let shop = view.shop;
    let mut line = y + HEADER + 3.0;
    let caps = format!("Tes capsules : {}", shop.caps);
    b.text([x + 3.0, line, w - 14.0, 9.0], &caps, WHITE, false);
    cap_icon(
        b,
        [x + 3.0 + CHAR * caps.chars().count() as f32 + 2.0, line],
    );
    line += 10.0;
    let left = crate::shop::countdown(view.shop_renew - view.unix);
    let next = format!("Nouvelles annonces dans {left}");
    b.text([x + 3.0, line, w - 6.0, 9.0], &next, GREY, false);
    line += 11.0;
    if !shop.open {
        b.text([x, line + 10.0, w, 9.0], "Rien à vendre :", WHITE, true);
        b.text(
            [x, line + 20.0, w, 9.0],
            "il manque les instruments",
            GREY,
            true,
        );
        b.text([x, line + 30.0, w, 9.0], "sur le serveur.", GREY, true);
        return;
    }
    if shop.offers.is_empty() {
        b.text([x, line + 10.0, w, 9.0], "Chargement...", GREY, true);
        return;
    }
    for offer in &shop.offers {
        if line + 34.0 > y + h {
            return;
        }
        let row = [x + 3.0, line, w - 6.0, 34.0];
        let [rx, ry, rw, _] = row;
        b.fill(row, 0x4000_0000);
        b.click(row, Click::Offer(offer.id));
        offer_icon(b, [rx + 3.0, ry + 7.0], offer);
        let room = ((rw - 30.0) / CHAR) as usize;
        let text = [rx + 27.0, rw];
        b.text(
            [text[0], ry + 3.0, text[1], 9.0],
            &cut(&offer.name, room),
            WHITE,
            false,
        );
        let condition = CONDITIONS[usize::from(offer.wear.min(2))];
        b.text([text[0], ry + 13.0, text[1], 9.0], condition, GREY, false);
        // The price on the right, and the one before it when haggled.
        let price = offer.price.to_string();
        let price_width = CHAR * price.chars().count() as f32;
        let price_y = ry + 23.0;
        b.text(
            [rx + rw - price_width - 11.0, price_y, price_width, 9.0],
            &price,
            0xffff_d54f,
            false,
        );
        cap_icon(b, [rx + rw - 9.0, price_y]);
        if offer.price != offer.base {
            let base = offer.base.to_string();
            let width = CHAR * base.chars().count() as f32;
            let at = [rx + rw - price_width - width - 15.0, price_y, width, 9.0];
            b.text(at, &base, GREY, false);
            b.fill([at[0] - 1.0, at[1] + 4.0, width + 1.0, 1.0], GREY);
        }
        if offer.sold {
            let badge = [text[0], price_y, 30.0, 9.0];
            b.fill(badge, 0xc0b7_1c1c);
            b.text(badge, "Vendu", WHITE, true);
        }
        line += 36.0;
    }
}

/// One offer's ad: a chat with the seller, the latest bubble at the bottom.
fn ad(b: &mut Builder, content: Rect, view: &View, id: u32) {
    let [x, y, w, h] = content;
    let Some(offer) = view.shop.offers.iter().find(|o| o.id == id) else {
        header_in(b, content, "leboncoin", ORANGE);
        b.text(
            [x, y + 50.0, w, 9.0],
            "Cette annonce n'existe plus.",
            GREY,
            true,
        );
        return;
    };
    header_in(b, content, &offer.seller, ORANGE);
    // The instrument, its rarity, its condition and its price.
    let strip = y + HEADER + 2.0;
    offer_icon(b, [x + 3.0, strip], offer);
    let rarity = usize::from(offer.rarity.min(4));
    let name = cut(&offer.name, ((w - 30.0) / CHAR) as usize);
    b.text([x + 27.0, strip, w, 9.0], &name, WHITE, false);
    b.text(
        [x + 27.0, strip + 10.0, w, 9.0],
        RARITIES[rarity],
        RARITY_COLOURS[rarity],
        false,
    );
    let condition = CONDITIONS[usize::from(offer.wear.min(2))];
    b.text([x + 27.0, strip + 20.0, w, 9.0], condition, GREY, false);
    let price = offer.price.to_string();
    let price_width = CHAR * price.chars().count() as f32;
    b.text(
        [x + w - price_width - 12.0, strip + 20.0, price_width, 9.0],
        &price,
        0xffff_d54f,
        false,
    );
    cap_icon(b, [x + w - 10.0, strip + 20.0]);

    // The buttons, then the conversation above them.
    let buy = [x + 3.0, y + h - 23.0, w - 6.0, 21.0];
    let haggle = [x + 3.0, buy[1] - 14.0, w - 6.0, 12.0];
    let price_text = format!("({})", caps_text(offer.price));
    if offer.sold {
        for rect in [haggle, buy] {
            b.fill(rect, 0x20ff_ffff);
        }
        b.text(haggle, "Marchander", GREY, true);
        b.text([buy[0], buy[1] + 2.0, buy[2], 9.0], "Acheter", GREY, true);
        b.text(
            [buy[0], buy[1] + 11.0, buy[2], 9.0],
            &price_text,
            GREY,
            true,
        );
    } else {
        b.button(haggle, "Marchander", Click::Haggle(id));
        b.fill(buy, GREEN);
        b.text([buy[0], buy[1] + 2.0, buy[2], 9.0], "Acheter", WHITE, true);
        b.text(
            [buy[0], buy[1] + 11.0, buy[2], 9.0],
            &price_text,
            WHITE,
            true,
        );
        b.click(buy, Click::Buy(id));
    }
    let ad = Say {
        mine: false,
        text: format!(
            "{} ({}, {})",
            offer.text,
            CONDITIONS[usize::from(offer.wear.min(2))],
            caps_text(offer.base)
        ),
    };
    let sold = Say {
        mine: false,
        text: "Désolé, c'est parti !".into(),
    };
    let talk = view.talks.get(&id).map_or(&[][..], Vec::as_slice);
    let says = std::iter::once(&ad)
        .chain(talk)
        .chain(offer.sold.then_some(&sold));
    let says: Vec<&Say> = says.collect();
    let top = strip + 31.0;
    let mut bottom = haggle[1] - 3.0;
    for say in says.iter().rev() {
        let lines = wrap(&say.text, ((w - 14.0) / CHAR) as usize);
        let width = lines
            .iter()
            .map(|l| l.chars().count() as f32 * CHAR)
            .fold(0.0, f32::max)
            + 6.0;
        let height = 9.0 * lines.len() as f32 + 3.0;
        let at_y = bottom - height;
        if at_y < top {
            break;
        }
        let at_x = if say.mine {
            x + w - 3.0 - width
        } else {
            x + 3.0
        };
        let colour = if say.mine { ORANGE } else { 0xff42_4550 };
        b.fill([at_x, at_y, width, height], colour);
        for (i, text) in lines.iter().enumerate() {
            b.text(
                [at_x + 3.0, at_y + 2.0 + 9.0 * i as f32, width, 9.0],
                text,
                WHITE,
                false,
            );
        }
        bottom = at_y - 3.0;
    }
}

fn music(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "Musique et vidéos");
    let [x, y, w, h] = content;
    let music = view.music;
    let mut line = y + HEADER + 3.0;
    let room = ((w - 12.0) / CHAR) as usize;
    if !music.available && music.error.is_empty() && music.playing.is_none() {
        b.text(
            [x, line + 30.0, w, 9.0],
            "Le serveur ne peut pas",
            WHITE,
            true,
        );
        b.text([x, line + 40.0, w, 9.0], "jouer de musique.", WHITE, true);
        return;
    }
    // The field: a link or words to look for.
    let field = [x + 3.0, line, w - 6.0, 13.0];
    text_field(
        b,
        field,
        view.search,
        "Rechercher une vidéo ou un lien",
        view.blink,
    );
    line += 15.0;
    let third = ((w - 12.0) / 3.0).floor();
    if !view.search.is_empty() && !music.busy {
        b.button([x + 3.0, line, third, 14.0], "Chercher", Click::MusicSearch);
        b.button(
            [x + 6.0 + third, line, third, 14.0],
            "Écouter",
            Click::MusicPlayTyped,
        );
        b.button(
            [x + 9.0 + 2.0 * third, line, third, 14.0],
            "Regarder",
            Click::MusicVideoTyped,
        );
    }
    line += 17.0;
    if music.busy {
        b.text([x, line, w, 9.0], "Patiente...", GREY, true);
        line += 11.0;
    } else if !music.error.is_empty() {
        for part in wrap(&music.error, room).iter().take(2) {
            b.text([x + 4.0, line, w - 8.0, 9.0], part, 0xffff_8a80, false);
            line += 9.0;
        }
        line += 2.0;
    }
    if let Some(track) = &music.playing {
        line = now_playing(b, [x + 3.0, line, w - 6.0, 0.0], view, track) + 3.0;
    }
    for (i, track) in music.results.iter().enumerate() {
        let row = [x + 3.0, line, w - 6.0, 19.0];
        if row[1] + row[3] > y + h {
            break;
        }
        b.fill(row, 0x3000_0000);
        b.text(
            [row[0] + 3.0, row[1] + 1.0, row[2] - 26.0, 9.0],
            &cut(&track.title, room - 4),
            WHITE,
            false,
        );
        b.text(
            [row[0] + 3.0, row[1] + 10.0, row[2] - 26.0, 9.0],
            &duration(track.seconds),
            GREY,
            false,
        );
        b.click(row, Click::MusicPlay(i));
        // Its video: a red play button, as YouTube's.
        let play = [row[0] + row[2] - 21.0, row[1] + 3.0, 19.0, 13.0];
        b.fill(play, 0xffe5_3935);
        play_sign(b, [play[0] + 7.0, play[1] + 2.0], WHITE);
        b.click(play, Click::MusicVideo(i));
        line += 21.0;
    }
}

/// What plays, with its buttons, from `at`'s top left and across its
/// width. Where the next thing goes.
fn now_playing(b: &mut Builder, at: Rect, view: &View, track: &crate::proto::Track) -> f32 {
    let music = view.music;
    let [x, y, w, _] = at;
    let room = ((w - 6.0) / CHAR) as usize;
    let card = [x, y, w, 46.0];
    b.fill(card, 0x60ff_8f00);
    let state = if music.paused { "En pause" } else { "En cours" };
    b.text([x + 3.0, y + 2.0, w, 9.0], state, 0xffff_e0b2, false);
    let volume = format!("Volume {} %", music.volume);
    let width = CHAR * volume.chars().count() as f32;
    b.text(
        [x + w - 3.0 - width, y + 2.0, width, 9.0],
        &volume,
        0xffff_e0b2,
        false,
    );
    b.text(
        [x + 3.0, y + 11.0, w - 6.0, 9.0],
        &cut(&track.title, room),
        WHITE,
        false,
    );
    let time = if track.seconds > 0 {
        format!(
            "{} / {}",
            duration(view.elapsed.min(track.seconds)),
            duration(track.seconds)
        )
    } else {
        duration(view.elapsed)
    };
    b.text([x + 3.0, y + 20.0, w, 9.0], &time, GREY, false);
    // A bar of how far it played.
    if track.seconds > 0 {
        let done = (view.elapsed as f32 / track.seconds as f32).min(1.0);
        b.fill([x + 3.0, y + 30.0, w - 6.0, 2.0], 0x40ff_ffff);
        b.fill([x + 3.0, y + 30.0, ((w - 6.0) * done).floor(), 2.0], WHITE);
    }
    let buttons: Vec<(&str, Click)> = [
        Some((
            if music.paused { "Lire" } else { "Pause" },
            Click::MusicPause,
        )),
        Some(("Stop", Click::MusicStop)),
        Some(("-", Click::MusicVolume(false))),
        Some(("+", Click::MusicVolume(true))),
        music.video.then_some(("Écran", Click::Watch)),
    ]
    .into_iter()
    .flatten()
    .collect();
    // The volume's two buttons are small; the others share what's left.
    let gaps = 3.0 * (buttons.len() as f32 + 1.0);
    let wide = ((w - gaps - 28.0) / (buttons.len() as f32 - 2.0)).floor();
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, _)| if label.len() == 1 { 14.0 } else { wide })
        .collect();
    let mut left = x + 3.0;
    for ((label, click), width) in buttons.into_iter().zip(widths) {
        let at = [left, y + 34.0, width, 11.0];
        let colour = if click == Click::MusicStop {
            RED
        } else {
            0x60ff_ffff
        };
        b.fill(at, colour);
        b.text(at, label, WHITE, true);
        b.click(at, click);
        left += width + 3.0;
    }
    y + card[3]
}

/// The video playing, with what plays and its buttons.
fn watch(b: &mut Builder, content: Rect, view: &View) {
    let title = match &view.music.playing {
        Some(_) => "Lecteur",
        None => "Lecteur (fini)",
    };
    header(b, content, title);
    let [x, y, w, _] = content;
    let tw = w - 6.0;
    let screen = [x + 3.0, y + HEADER + 4.0, tw, (tw * 9.0 / 16.0).floor()];
    playing(b, view, screen);
    b.click(screen, Click::WatchFull);
    let mut line = screen[1] + screen[3] + 4.0;
    if let Some(track) = &view.music.playing {
        line = now_playing(b, [x + 3.0, line, w - 6.0, 0.0], view, track);
    }
    b.text(
        [x, line + 4.0, w, 9.0],
        "Clic sur la vidéo : plein écran",
        GREY,
        true,
    );
}

/// The video playing across the whole screen, as the phone turned sideways.
fn full_video(b: &mut Builder, view: &View) {
    let [sw, sh] = view.size;
    let all = [0.0, 0.0, sw, sh];
    b.fill(all, 0xff00_0000);
    let width = sw.min(sh * 16.0 / 9.0).floor();
    let height = (width * 9.0 / 16.0).floor();
    let at = [
        ((sw - width) / 2.0).floor(),
        ((sh - height) / 2.0).floor(),
        width,
        height,
    ];
    playing(b, view, at);
    b.click(all, Click::Back);
}

/// The video the player plays, or the video message's poster until it
/// does.
fn playing(b: &mut Builder, view: &View, at: Rect) {
    match view.watching {
        Some(clip) if !view.videos.contains_key(&PLAYER) => {
            poster(b, view, at, clip);
            let button = [
                at[0] + at[2] / 2.0 - 7.0,
                at[1] + at[3] / 2.0 - 6.0,
                14.0,
                13.0,
            ];
            b.fill(button, 0xb000_0000);
            play_sign(b, [button[0] + 5.0, button[1] + 2.0], WHITE);
        }
        _ => video(b, view, at, PLAYER),
    }
}

/// A video message's poster, or a dark box while it comes.
fn poster(b: &mut Builder, view: &View, at: Rect, clip: u32) {
    match view.posters.get(&clip) {
        Some(&size) => {
            let name = poster_texture(clip);
            b.fill(at, 0xff00_0000);
            b.push(letterbox(at, size), Paint::Sprite { name, size }, None);
        }
        None => b.fill(at, 0xff10_1216),
    }
}

/// A video's latest frame, or a dark box while none came.
fn video(b: &mut Builder, view: &View, at: Rect, key: u128) {
    match view.videos.get(&key) {
        Some(&size) => {
            let name = video_texture(key);
            b.fill(at, 0xff00_0000);
            b.push(letterbox(at, size), Paint::Sprite { name, size }, None);
        }
        None => {
            b.fill(at, 0xff10_1216);
            // The sound plays and no picture came: it won't.
            let late = key == PLAYER && view.music.video && view.elapsed >= NO_PICTURE;
            if late {
                b.text(at, "L'image ne vient pas", 0xffff_b74d, true);
            } else {
                b.text(at, "...", GREY, true);
            }
        }
    }
}

/// Seconds of a video played with no picture before the phone says so.
const NO_PICTURE: u32 = 15;

/// The largest rect with the shape of `size` in the middle of `at`: a
/// picture shown whole, portrait or landscape, with black bands.
pub fn letterbox(at: Rect, size: [f32; 2]) -> Rect {
    let [x, y, w, h] = at;
    let (sw, sh) = (size[0].max(1.0), size[1].max(1.0));
    let (iw, ih) = if w * sh > h * sw {
        ((h * sw / sh).round(), h)
    } else {
        (w, (w * sh / sw).round())
    };
    [
        x + ((w - iw) / 2.0).floor(),
        y + ((h - ih) / 2.0).floor(),
        iw,
        ih,
    ]
}

/// The photo just taken, its caption's field, and what to do with it.
fn caption_page(b: &mut Builder, content: Rect, view: &View) {
    header(b, content, "Légende");
    let [x, y, w, h] = content;
    let bottom = y + h - 3.0;
    let buttons = [x + 3.0, bottom - 15.0, w - 6.0, 15.0];
    let field_h = field_height(view.caption, w - 6.0, 2);
    let field = [x + 3.0, buttons[1] - field_h - 3.0, w - 6.0, field_h];
    let hint = field[1] - 11.0;
    let top = y + HEADER + 3.0;
    let area = [x + 3.0, top, w - 6.0, (hint - top - 2.0).max(10.0)];
    match view.shot {
        Some(size) => {
            let picture = letterbox(area, size);
            let paint = Paint::Sprite {
                name: SHOT_TEXTURE.into(),
                size,
            };
            b.push(picture, paint, Some(Click::Shot));
        }
        None => {
            b.fill(area, 0x6000_0000);
            b.text(area, "...", GREY, true);
        }
    }
    b.text(
        [x, hint, w, 9.0],
        "Glisse le bandeau, ou Haut / Bas",
        GREY,
        true,
    );
    text_field(b, field, view.caption, "Ajouter une légende", view.blink);
    // The shape changes for the next photo, taken again.
    let format_w = 30.0;
    let half = ((buttons[2] - 6.0 - format_w) / 2.0).floor();
    b.button(
        [buttons[0], buttons[1], half, 15.0],
        "Reprendre",
        Click::Retake,
    );
    b.button(
        [buttons[0] + half + 3.0, buttons[1], format_w, 15.0],
        &view.format,
        Click::Format,
    );
    let send = [buttons[0] + half + format_w + 6.0, buttons[1], half, 15.0];
    b.fill(send, BLUE);
    let label = if view.shot_to_chat {
        "Envoyer"
    } else {
        "Enregistrer"
    };
    b.text(send, label, WHITE, true);
    b.click(send, Click::SendShot);
}

/// A voice message: play or pause, its waveform, played so far in white,
/// and its length (or how far it played).
fn memo_bubble(b: &mut Builder, view: &View, bubble: Rect, colour: u32, line: &Line) {
    let [x, y, w, h] = bubble;
    b.fill(bubble, colour);
    let heard = view.heard.filter(|h| h.memo == line.memo);
    if heard.is_some_and(|h| h.playing) {
        b.fill([x + 5.0, y + 5.0, 2.0, 8.0], WHITE);
        b.fill([x + 9.0, y + 5.0, 2.0, 8.0], WHITE);
    } else {
        play_sign(b, [x + 5.0, y + 4.5], WHITE);
    }
    let secs = heard.map_or(0.0, |h| h.secs);
    let length = f32::from(line.seconds.max(1));
    let label = if heard.is_some() {
        duration(secs as u32)
    } else {
        duration(u32::from(line.seconds))
    };
    let label_w = 28.0;
    b.text(
        [x + w - label_w, y + 5.0, label_w, 9.0],
        &label,
        WHITE,
        true,
    );
    let bars = [x + 16.0, y + 3.0, w - 16.0 - label_w, h - 6.0];
    let count = line.wave.len().max(1) as f32;
    let step = bars[2] / count;
    for (i, &level) in line.wave.iter().enumerate() {
        let tall = (2.0 + f32::from(level) / 255.0 * (bars[3] - 2.0)).round();
        let done = (i as f32 + 0.5) / count <= secs / length;
        let shade = if done { WHITE } else { 0x90ff_ffff };
        let at = [
            (bars[0] + i as f32 * step).floor(),
            (bars[1] + (bars[3] - tall) / 2.0).floor(),
            (step - 1.0).max(1.0),
            tall,
        ];
        b.fill(at, shade);
    }
}

/// A voice message being recorded: a red dot, how long, and how loud.
fn recording_bar(b: &mut Builder, bar: Rect, speaking: &Speaking) {
    let [x, y, w, h] = bar;
    b.fill(bar, 0xff5a_1e1e);
    // The dot blinks every half second.
    if ((speaking.secs * 2.0) as u32).is_multiple_of(2) {
        b.fill([x + 4.0, y + 5.0, 4.0, 4.0], RED);
    }
    b.text(
        [x + 11.0, y + 3.0, 26.0, 9.0],
        &duration(speaking.secs as u32),
        WHITE,
        false,
    );
    let left = x + 40.0;
    let room = ((x + w - 3.0 - left) / 3.0).max(0.0) as usize;
    let levels = &speaking.levels[speaking.levels.len().saturating_sub(room)..];
    for (i, &level) in levels.iter().enumerate() {
        let tall = (1.0 + f32::from(level) / 255.0 * (h - 5.0)).round();
        let at = [
            left + 3.0 * i as f32,
            (y + (h - tall) / 2.0).floor(),
            2.0,
            tall,
        ];
        b.fill(at, WHITE);
    }
}

/// The sizes a photo prints at, each with its paper.
fn print_page(b: &mut Builder, content: Rect, view: &View, id: u32, shape: [u32; 2]) {
    header(b, content, "Imprimer");
    let [x, y, w, h] = content;
    let area = photo_area(content);
    shown_photo(b, view, area, id);
    let mut line = area[1] + area[3] + 4.0;
    let sizes = crate::frame::sizes(shape[0], shape[1]);
    let mut texts = vec!["Une photo encadrée à accrocher,", "1 papier par bloc."];
    // A photo of a shape it doesn't print at loses a little of its edges.
    let fits = sizes
        .first()
        .is_some_and(|s| u32::from(s[0]) * shape[1] == u32::from(s[1]) * shape[0]);
    if !fits {
        texts.push("Bords un peu recadrés.");
    }
    for text in texts {
        b.text([x, line, w, 9.0], text, GREY, true);
        line += 10.0;
    }
    line += 3.0;
    for size in sizes {
        if line + 15.0 > y + h - 3.0 {
            break;
        }
        let paper = u32::from(size[0]) * u32::from(size[1]);
        let label = format!(
            "{} × {} · {paper} papier{}",
            size[0],
            size[1],
            if paper > 1 { "s" } else { "" }
        );
        b.button(
            [x + 3.0, line, w - 6.0, 15.0],
            &label,
            Click::PrintAt(id, size),
        );
        line += 18.0;
    }
}

/// A play sign: a triangle 8 pixels high, its left at `at`.
fn play_sign(b: &mut Builder, at: [f32; 2], colour: u32) {
    for i in 0..4 {
        let i = i as f32;
        b.fill([at[0] + i * 2.0, at[1] + i, 2.0, 9.0 - 2.0 * i], colour);
    }
}

/// A photo's thumbnail, or a dark box while it comes.
fn thumbnail(b: &mut Builder, view: &View, at: Rect, id: u32) {
    if let Some(&size) = view.thumbs.get(&id) {
        // In its own shape, on black.
        b.fill(at, 0xff00_0000);
        let name = thumb_texture(id);
        b.push(letterbox(at, size), Paint::Sprite { name, size }, None);
    } else {
        b.fill(at, 0x6000_0000);
        b.text(at, "...", GREY, true);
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

fn full_screen(b: &mut Builder, view: &View, id: u32, click: Click) {
    let [sw, sh] = view.size;
    let all = [0.0, 0.0, sw, sh];
    b.fill(all, 0xf00a_0a0c);
    let at = shown_photo(b, view, [20.0, 20.0, sw - 40.0, sh - 40.0], id);
    b.text(
        [0.0, at[1] + at[3] + 6.0, sw, 9.0],
        "Clic pour revenir",
        GREY,
        true,
    );
    b.click(all, click);
}

/// How high a text field `width` wide is for `field`'s text, `rows`
/// lines at most.
fn field_height(field: &Field, width: f32, rows: usize) -> f32 {
    let room = ((width - 6.0) / CHAR).max(1.0) as usize;
    let lines = field::lines(field.text(), room).len().clamp(1, rows.max(1));
    4.0 + 9.0 * lines as f32
}

/// A text field, as many lines as `at` holds: the hint, greyed, while it
/// is empty and idle; framed in blue with a blinking caret, and no hint,
/// while it has the keys.
/// A click gives it the keys.
fn text_field(b: &mut Builder, at: Rect, field: &Field, hint: &str, blink: bool) {
    let [x, y, w, h] = at;
    let room = ((w - 6.0) / CHAR).max(1.0) as usize;
    let rows = (((h - 4.0) / 9.0) as usize).max(1);
    let (border, inside) = if field.active {
        (BLUE, 0xf00e_1014)
    } else {
        (0xff3a_3d46, 0xc000_0000)
    };
    b.fill(at, border);
    b.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], inside);
    let chars: Vec<char> = field.text().chars().collect();
    let lines = field::lines(field.text(), room);
    let (line, col) = field::caret_at(&lines, field.caret());
    // The lines up to the caret's.
    let first = (line + 1).saturating_sub(rows);
    if field.is_empty() && !field.active {
        b.text([x + 3.0, y + 2.0, w - 6.0, 9.0], hint, HINT, false);
    }
    for (row, &(start, end)) in lines.iter().skip(first).take(rows).enumerate() {
        if start == end {
            continue;
        }
        let text: String = chars[start..end].iter().collect();
        let at = [x + 3.0, y + 2.0 + 9.0 * row as f32, w - 6.0, 9.0];
        b.text(at, &text, WHITE, false);
    }
    if field.active && blink {
        let start = lines[line].0;
        let before: String = chars[start..start + col].iter().collect();
        let at = [x + 3.0, y + 2.0 + 9.0 * (line - first) as f32, 1.0, 9.0];
        b.push(at, Paint::Caret { before }, None);
    }
    b.click(at, Click::Field);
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

/// Whether place `i` of `widgets` lights under the mouse: not over a photo
/// or a video, which show as they are (a light over a whole picture greys
/// it, blacks and all).
pub fn lights(widgets: &[Widget], i: usize) -> bool {
    let [x, y, w, h] = widgets[i].rect;
    !widgets[..i].iter().any(|under| {
        let [ux, uy, uw, uh] = under.rect;
        matches!(under.paint, Paint::Sprite { .. })
            && ux < x + w
            && x < ux + uw
            && uy < y + h
            && y < uy + uh
    })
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
    use crate::proto::{Entry, Listing, Peer};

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
        let locate = Locate::default();
        let music = Music::default();
        full(album, directory, page, draft, call, &locate, &music)
    }

    fn full(
        album: &Album,
        directory: &Directory,
        page: Page,
        draft: &str,
        call: &Call,
        locate: &Locate,
        music: &Music,
    ) -> Vec<Widget> {
        answered(album, directory, page, draft, call, locate, music, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn answered(
        album: &Album,
        directory: &Directory,
        page: Page,
        draft: &str,
        call: &Call,
        locate: &Locate,
        music: &Music,
        dialed: Option<&Dialed>,
    ) -> Vec<Widget> {
        let thumbs = HashMap::new();
        let here = Here {
            dimension: "minecraft:overworld".into(),
            pos: [0.0, 64.0, 0.0],
            yaw: 0.0,
        };
        build(&View {
            album,
            page: &page,
            size: [480.0, 270.0],
            slide: 1.0,
            now: crate::clock::local(0),
            unix: 7200,
            thumbs: &thumbs,
            shown_size: [4.0, 3.0],
            unloadable: &HashMap::new(),
            shown: None,
            directory,
            thread: None,
            older: 0,
            lookup: None,
            dialed,
            draft,
            message: &Field::holding(draft),
            search: &Field::holding(draft),
            caption: &Field::default(),
            blink: true,
            shot: None,
            shot_to_chat: false,
            call,
            call_secs: 65,
            locate,
            music,
            here: Some(&here),
            mouse: [0.0, 0.0],
            game: Some(crate::clock::game_time(6000)),
            videos: &HashMap::new(),
            lens: Lens::Off,
            elapsed: 0,
            posters: &HashMap::new(),
            watching: None,
            shop: &Shop::default(),
            talks: &HashMap::new(),
            shop_renew: 0,
            speaking: None,
            heard: None,
            format: "16:9".into(),
            map: MapView::default(),
            point_name: &Field::default(),
        })
    }

    fn shop_page(shop: &Shop, size: [f32; 2]) -> Vec<Widget> {
        ad_page(shop, &Page::Shop, &HashMap::new(), size)
    }

    fn ad_page(
        shop: &Shop,
        page: &Page,
        talks: &HashMap<u32, Vec<Say>>,
        size: [f32; 2],
    ) -> Vec<Widget> {
        let (album, directory) = (Album::default(), directory());
        let (locate, music) = (Locate::default(), Music::default());
        let thumbs = HashMap::new();
        build(&View {
            album: &album,
            page,
            size,
            slide: 1.0,
            now: crate::clock::local(0),
            unix: 7200,
            thumbs: &thumbs,
            shown_size: [4.0, 3.0],
            unloadable: &HashMap::new(),
            shown: None,
            directory: &directory,
            thread: None,
            older: 0,
            lookup: None,
            dialed: None,
            draft: "",
            message: &Field::default(),
            search: &Field::default(),
            caption: &Field::default(),
            blink: true,
            shot: None,
            shot_to_chat: false,
            call: &Call::Idle,
            call_secs: 0,
            locate: &locate,
            music: &music,
            here: None,
            mouse: [0.0, 0.0],
            game: None,
            videos: &HashMap::new(),
            lens: Lens::Off,
            elapsed: 0,
            posters: &HashMap::new(),
            watching: None,
            shop,
            talks,
            shop_renew: 7200 + 462,
            speaking: None,
            heard: None,
            format: "16:9".into(),
            map: MapView::default(),
            point_name: &Field::default(),
        })
    }

    fn listing(id: u32, name: &str, rarity: u8, wear: u8, price: u32, sold: bool) -> Listing {
        Listing {
            id,
            name: name.into(),
            rarity,
            wear,
            seller: "Mamie Josette".into(),
            text: format!("{name} de mon oncle, quelques bosses, sonne encore"),
            price,
            base: price,
            reply: String::new(),
            sold,
            kind: "trumpet".into(),
        }
    }

    fn some_shop() -> Shop {
        let mut haggled = listing(3, "Caisse claire", 2, 0, 65, false);
        haggled.base = 72;
        haggled.reply = "Allez, parce que c'est toi… −10 %".into();
        Shop {
            open: true,
            caps: 42,
            left: 462,
            offers: vec![
                listing(1, "Trompette", 0, 1, 6, false),
                listing(2, "Soubassophone", 4, 2, 624, true),
                haggled,
            ],
        }
    }

    #[test]
    fn leboncoin_lists_its_offers_one_row_each() {
        let page = shop_page(&some_shop(), [480.0, 270.0]);
        let shown = texts(&page);
        assert!(shown.contains(&"leboncoin"));
        assert!(shown.contains(&"Tes capsules : 42"));
        assert!(shown.contains(&"Nouvelles annonces dans 7:42"));
        assert!(shown.contains(&"Soubassophone") && shown.contains(&"très poqué"));
        assert!(shown.contains(&"624") && shown.contains(&"Vendu"));
        // A haggled price, the one before struck through.
        assert!(shown.contains(&"65") && shown.contains(&"72"));
        // Each row opens its ad, and its instrument's icon is drawn worn.
        for id in [1, 2, 3] {
            assert_eq!(
                click_at(&page, centre(&page, Click::Offer(id))),
                Some(Click::Offer(id))
            );
        }
        assert!(page.iter().any(|w| matches!(
            &w.paint,
            Paint::Stack { item, damage }
                if item == "instruments:trumpet_legendary" && *damage == 1445
        )));
        // The three fit on a small phone, inside its screen.
        let screen = screen_rect(phone_rect([480.0, 270.0], 1.0));
        for w in page
            .iter()
            .filter(|w| matches!(w.click, Some(Click::Offer(_))))
        {
            assert!(w.rect[1] + w.rect[3] <= screen[1] + screen[3]);
        }
        // Without the instruments mod, nothing to buy.
        let closed = shop_page(&Shop::default(), [480.0, 270.0]);
        assert!(texts(&closed).contains(&"Rien à vendre :"));
    }

    #[test]
    fn an_ad_is_a_chat_with_the_seller() {
        let shop = some_shop();
        let mut talks = HashMap::new();
        let mut heard = HashMap::new();
        hear_haggles(&mut talks, &mut heard, &shop);
        // The haggle is heard once, however many times the shop comes.
        hear_haggles(&mut talks, &mut heard, &shop);
        assert_eq!(talks[&3].len(), 2);
        assert!(talks[&3][0].mine && !talks[&3][1].mine);
        let size = [480.0, 270.0];
        let screen = screen_rect(phone_rect(size, 1.0));
        let page = ad_page(&shop, &Page::Ad(3), &talks, size);
        let shown = texts(&page);
        assert!(shown.contains(&"Mamie Josette"));
        assert!(shown.iter().any(|t| t.starts_with("Tu me la fais")));
        assert!(shown.iter().any(|t| t.starts_with("Allez, parce")));
        assert!(shown.contains(&"Acheter") && shown.contains(&"(65 capsules)"));
        for click in [Click::Haggle(3), Click::Buy(3), Click::Back] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        for w in page
            .iter()
            .filter(|w| matches!(w.paint, Paint::Text { .. }))
        {
            assert!(w.rect[1] + w.rect[3] <= screen[1] + screen[3]);
        }
        // Sold: the seller's last word, and nothing left to press.
        let sold = ad_page(&shop, &Page::Ad(2), &talks, size);
        assert!(texts(&sold).iter().any(|t| t.starts_with("Désolé")));
        assert!(
            !sold
                .iter()
                .any(|w| matches!(w.click, Some(Click::Buy(_) | Click::Haggle(_))))
        );
        // New offers: the old talks are forgotten.
        let mut renewed = shop.clone();
        renewed.offers = vec![listing(9, "Tuba", 1, 0, 30, false)];
        hear_haggles(&mut talks, &mut heard, &renewed);
        assert!(talks.is_empty() && heard.is_empty());
    }

    fn texts(widgets: &[Widget]) -> Vec<&str> {
        widgets
            .iter()
            .filter_map(|w| match &w.paint {
                Paint::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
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
                ..Default::default()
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
            Click::Locate,
            Click::Music,
            Click::Shop,
            Click::Home,
        ] {
            assert_eq!(click_at(&home, centre(&home, click)), Some(click));
        }
        // The apps fit on the phone, even a small one.
        let phone = phone_rect([480.0, 270.0], 1.0);
        for w in home.iter().filter(|w| w.click.is_some()) {
            assert!(w.rect[1] + w.rect[3] <= phone[1] + phone[3]);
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
    fn pictures_never_light_under_the_mouse() {
        let mut b = Builder::default();
        let photo = [10.0, 10.0, 100.0, 75.0];
        b.push(
            photo,
            Paint::Sprite {
                name: PHOTO_TEXTURE.into(),
                size: [4.0, 3.0],
            },
            None,
        );
        b.click(photo, Click::Full);
        b.button([10.0, 100.0, 40.0, 12.0], "Envoyer", Click::Send);
        let widgets = b.0;
        let clicks: Vec<usize> = (0..widgets.len())
            .filter(|i| widgets[*i].click.is_some())
            .collect();
        assert_eq!(clicks.len(), 2);
        assert!(!lights(&widgets, clicks[0]));
        assert!(lights(&widgets, clicks[1]));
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
        let page = widgets(
            &album,
            Page::Contacts {
                pick: Pick::Photo(0),
            },
        );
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
            Click::AskPosition(7),
            Click::RemoveContact(7),
        ] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
    }

    #[test]
    fn contacts_take_four_digits_and_the_phone_any_number() {
        let album = album(0);
        let dir = directory();
        let three = with(&album, &dir, Page::AddContact, "123", &Call::Idle);
        for digit in 0..10 {
            let click = Click::Digit(digit);
            assert_eq!(click_at(&three, centre(&three, click)), Some(click));
        }
        assert!(three.iter().all(|w| w.click != Some(Click::Confirm)));
        let two = with(&album, &dir, Page::Dialer, "55", &Call::Idle);
        for click in [Click::Confirm, Click::Digit(0)] {
            assert_eq!(click_at(&two, centre(&two, click)), Some(click));
        }
        // The police's number is for those who know it.
        assert!(texts(&two).iter().all(|t| !t.contains("Police")));
        let empty = with(&album, &dir, Page::Dialer, "", &Call::Idle);
        assert!(empty.iter().all(|w| w.click != Some(Click::Confirm)));
        let four = with(&album, &dir, Page::AddContact, "1234", &Call::Idle);
        assert_eq!(
            click_at(&four, centre(&four, Click::Confirm)),
            Some(Click::Confirm)
        );
    }

    #[test]
    fn contacts_say_who_is_on_and_since_when_not() {
        let person = |uuid, name: &str, online, last_seen| Person {
            uuid,
            name: name.into(),
            number: 7,
            online,
            contact: true,
            last_seen,
            ..Person::default()
        };
        let now = 1_000_000;
        let on = person(1, "Zoé", true, 0);
        assert_eq!(presence(&on, now), Some((true, "En ligne".into())));
        let never = person(2, "Bob", false, 0);
        assert_eq!(presence(&never, now), Some((false, "Hors ligne".into())));
        for (ago, line) in [
            (10, "Hors ligne · vu à l'instant"),
            (300, "Hors ligne · vu il y a 5 min"),
            (7300, "Hors ligne · vu il y a 2 h"),
            (3 * 86_400, "Hors ligne · vu il y a 3 j"),
        ] {
            let away = person(3, "Ana", false, now - ago);
            assert_eq!(presence(&away, now), Some((false, line.into())));
        }
        // Not a contact: nothing is known.
        let stranger = Person {
            contact: false,
            ..on.clone()
        };
        assert_eq!(presence(&stranger, now), None);

        // Online first in the contacts, whatever the names.
        let dir = Directory {
            number: 1,
            people: vec![person(2, "Ana", false, 0), on],
        };
        let page = with(
            &album(0),
            &dir,
            Page::Contacts { pick: Pick::Open },
            "",
            &Call::Idle,
        );
        let names: Vec<&str> = texts(&page)
            .into_iter()
            .filter(|t| *t == "Ana" || *t == "Zoé")
            .collect();
        assert_eq!(names, ["Zoé", "Ana"]);
        assert!(texts(&page).contains(&"En ligne"));
        assert!(texts(&page).contains(&"Hors ligne"));
    }

    #[test]
    fn the_police_answer_on_the_phone() {
        let album = album(0);
        let dir = directory();
        let page = with(&album, &dir, Page::Dialing("55".into()), "", &Call::Idle);
        assert!(texts(&page).contains(&"55"));
        assert!(texts(&page).contains(&"Appel..."));
        let dialed = Dialed {
            number: "55".into(),
            name: "Police".into(),
            ok: true,
            text: "Une patrouille arrive".into(),
        };
        let widgets = answered(
            &album,
            &dir,
            Page::Dialing("55".into()),
            "",
            &Call::Idle,
            &Locate::default(),
            &Music::default(),
            Some(&dialed),
        );
        assert!(texts(&widgets).contains(&"55 · Police"));
        assert!(texts(&widgets).join(" ").contains("Une patrouille arrive"));
    }

    #[test]
    fn a_field_shows_whether_it_takes_the_keys() {
        let mut b = Builder::default();
        let field = Field::default();
        text_field(
            &mut b,
            [0.0, 0.0, 100.0, 13.0],
            &field,
            "Écrire un message",
            true,
        );
        let shown = texts(&b.0);
        assert_eq!(shown, ["Écrire un message"]);
        assert!(b.0.iter().all(|w| !matches!(w.paint, Paint::Caret { .. })));
        assert_eq!(click_at(&b.0, [50.0, 6.0]), Some(Click::Field));
        // Clicked, still empty: the hint goes, the caret shows.
        let mut field = Field::default();
        field.activate();
        let mut b = Builder::default();
        text_field(
            &mut b,
            [0.0, 0.0, 100.0, 13.0],
            &field,
            "Écrire un message",
            true,
        );
        assert!(texts(&b.0).is_empty());
        assert!(b.0.iter().any(|w| matches!(w.paint, Paint::Caret { .. })));
        // Clicked: framed in blue, the caret after what is typed.
        let mut field = Field::holding("bonjour toi");
        field.activate();
        field.key("key.keyboard.left");
        let mut b = Builder::default();
        text_field(
            &mut b,
            [0.0, 0.0, 100.0, 13.0],
            &field,
            "Écrire un message",
            true,
        );
        assert_eq!(b.0[0].paint, Paint::Fill(BLUE));
        assert_eq!(texts(&b.0), ["bonjour toi"]);
        let caret = b.0.iter().find_map(|w| match &w.paint {
            Paint::Caret { before } => Some(before.clone()),
            _ => None,
        });
        assert_eq!(caret.as_deref(), Some("bonjour to"));
        // Between two blinks, no caret.
        let mut b = Builder::default();
        text_field(&mut b, [0.0, 0.0, 100.0, 13.0], &field, "", false);
        assert!(b.0.iter().all(|w| !matches!(w.paint, Paint::Caret { .. })));
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        assert_eq!(
            letterbox([0.0, 0.0, 160.0, 90.0], [108.0, 192.0]),
            [54.0, 0.0, 51.0, 90.0]
        );
        assert_eq!(
            letterbox([10.0, 10.0, 160.0, 90.0], [192.0, 108.0]),
            [10.0, 10.0, 160.0, 90.0]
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
    fn who_called_or_wrote_is_added_in_a_click() {
        let album = album(0);
        let mut dir = directory();
        let open = Page::Contacts { pick: Pick::Open };
        let add = Some(Click::AddPerson(8));
        let none = with(&album, &dir, open.clone(), "", &Call::Idle);
        assert!(none.iter().all(|w| w.click != Some(Click::Strangers)));
        dir.people.push(Person {
            uuid: 8,
            name: "Alice".into(),
            number: 55,
            reached: 7200 - 300,
            called: true,
            ..Person::default()
        });
        let page = with(&album, &dir, open, "", &Call::Idle);
        assert!(texts(&page).contains(&"À ajouter (1)"));
        let call = Call::On {
            people: vec![Peer {
                uuid: 8,
                name: "Alice".into(),
                ringing: false,
            }],
            secs: Some(0),
        };
        for (page, call) in [
            (Page::Strangers, &Call::Idle),
            (Page::Contact(8), &Call::Idle),
            (Page::Chat(8), &Call::Idle),
            (Page::Call, &call),
        ] {
            let page = with(&album, &dir, page, "", call);
            assert_eq!(click_at(&page, centre(&page, Click::AddPerson(8))), add);
        }
        let page = with(&album, &dir, Page::Strangers, "", &Call::Idle);
        assert!(texts(&page).contains(&"Appel, 5 min"));
        // Nothing to add on a contact's pages.
        for page in [Page::Contact(7), Page::Chat(7)] {
            let page = with(&album, &dir, page, "", &Call::Idle);
            assert!(page.iter().all(|w| w.click != Some(Click::AddPerson(7))));
        }
    }

    #[test]
    fn calls_ring_and_hang_up() {
        let album = album(0);
        let dir = directory();
        let ringing = Call::Ringing {
            from: 7,
            name: "Bob".into(),
            others: vec!["Alice".into()],
        };
        let page = with(&album, &dir, Page::Call, "", &ringing);
        for click in [Click::Answer(true), Click::Answer(false)] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        assert!(texts(&page).contains(&"avec Alice"));
        let alone = Call::Ringing {
            from: 7,
            name: "Bob".into(),
            others: vec![],
        };
        let page = with(&album, &dir, Page::Call, "", &alone);
        assert!(texts(&page).iter().all(|t| !t.starts_with("avec")));
        let active = Call::On {
            people: vec![
                Peer {
                    uuid: 7,
                    name: "Bob".into(),
                    ringing: false,
                },
                Peer {
                    uuid: 8,
                    name: "Alice".into(),
                    ringing: true,
                },
            ],
            secs: Some(0),
        };
        let page = with(&album, &dir, Page::Home, "", &active);
        // The status bar leads back to the call, which shows how long it lasts.
        assert_eq!(
            click_at(&page, centre(&page, Click::Phone)),
            Some(Click::Phone)
        );
        assert!(texts(&page).contains(&"1:05"));
        let page = with(&album, &dir, Page::Call, "", &active);
        for click in [Click::HangUp, Click::Pick(Pick::Call)] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        let names = texts(&page);
        assert!(names.contains(&"Bob") && names.contains(&"Alice"));
        assert!(names.contains(&"ça sonne..."));
    }

    fn conversation(
        album: &Album,
        directory: &Directory,
        page: &Page,
        thread: &Thread,
        older: usize,
    ) -> Vec<Widget> {
        let thumbs = HashMap::new();
        let videos = HashMap::new();
        let posters = HashMap::new();
        let shop = Shop::default();
        let talks = HashMap::new();
        let (locate, music) = (Locate::default(), Music::default());
        let empty = Field::default();
        let unloadable = HashMap::new();
        build(&View {
            album,
            page,
            size: [480.0, 270.0],
            slide: 1.0,
            now: crate::clock::local(0),
            unix: 7200,
            thumbs: &thumbs,
            shown_size: [4.0, 3.0],
            unloadable: &unloadable,
            shown: None,
            directory,
            thread: Some(thread),
            older,
            lookup: None,
            dialed: None,
            draft: "",
            message: &empty,
            search: &empty,
            caption: &empty,
            blink: true,
            shot: None,
            shot_to_chat: false,
            call: &Call::Idle,
            call_secs: 0,
            locate: &locate,
            music: &music,
            here: None,
            mouse: [0.0, 0.0],
            game: None,
            videos: &videos,
            lens: Lens::Off,
            elapsed: 0,
            posters: &posters,
            watching: None,
            shop: &shop,
            talks: &talks,
            shop_renew: 0,
            speaking: None,
            heard: None,
            format: "16:9".into(),
            map: MapView::default(),
            point_name: &Field::default(),
        })
    }

    #[test]
    fn photos_show_in_the_conversation_and_open_full_screen() {
        let album = album(0);
        let dir = directory();
        let thread = Thread {
            with: 7,
            lines: vec![crate::proto::Line {
                mine: false,
                sent: 1,
                photo: 42,
                ..crate::proto::Line::default()
            }],
        };
        let view = |page| conversation(&album, &dir, page, &thread, 0);
        let page = view(&Page::Chat(7));
        assert_eq!(
            click_at(&page, centre(&page, Click::Picture(42))),
            Some(Click::Picture(42))
        );
        let picture = view(&Page::Picture { id: 42, chat: 7 });
        // Full screen, opaque: a click anywhere goes back to the conversation.
        assert_eq!(click_at(&picture, [5.0, 5.0]), Some(Click::Back));
        assert!(
            picture
                .iter()
                .any(|w| w.rect == [0.0, 0.0, 480.0, 270.0] && w.paint == Paint::Fill(0xf00a_0a0c))
        );
    }

    #[test]
    fn the_map_lists_requests_and_people_with_their_distance() {
        let album = album(0);
        let dir = directory();
        let locate = Locate {
            seeing: vec![
                Spot {
                    uuid: 1,
                    name: "Musos".into(),
                    dimension: "minecraft:overworld".into(),
                    pos: [0.0, 64.0, 143.0],
                },
                Spot {
                    uuid: 2,
                    name: "Kéro".into(),
                    dimension: "minecraft:the_nether".into(),
                    pos: [0.0, 64.0, 0.0],
                },
            ],
            shown_to: vec![(3, "Bob".into())],
            asked_by: vec![(4, "Alice".into())],
            asking: vec![],
        };
        let page = full(
            &album,
            &dir,
            Page::Locate,
            "",
            &Call::Idle,
            &locate,
            &Music::default(),
        );
        for click in [
            Click::LocateAnswer(4, true),
            Click::LocateAnswer(4, false),
            Click::StopSeeing(1),
            Click::StopSharing(3),
            Click::Pick(Pick::Locate),
        ] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        let lines = texts(&page);
        assert!(lines.contains(&"Musos") && lines.contains(&"143 blocs"));
        assert!(lines.contains(&"! Nether"), "{lines:?}");
        let here = Here {
            dimension: "minecraft:overworld".into(),
            pos: [0.0, 64.0, 0.0],
            yaw: 0.0,
        };
        let line = |i: usize| distance_line(Some(&here), &locate.seeing[i]);
        assert_eq!(line(0), "Musos · 143 blocs");
        assert_eq!(line(1), "Kéro · autre dimension (Nether)");
    }

    #[test]
    fn bearings_turn_with_the_player() {
        let here = |yaw| Here {
            dimension: "d".into(),
            pos: [0.0, 0.0, 0.0],
            yaw,
        };
        let spot = |x, z| Spot {
            uuid: 1,
            name: "M".into(),
            dimension: "d".into(),
            pos: [x, 0.0, z],
        };
        // Looking south (+z): someone south is straight ahead.
        assert_eq!(bearing(&here(0.0), &spot(0.0, 10.0)), Some((10, 0.0)));
        // Close, they are still there, said so.
        let near = distance_line(Some(&here(0.0)), &spot(0.0, 6.0));
        assert_eq!(near, "M · à côté de toi · 6 blocs");
        assert_eq!(
            distance_line(Some(&here(0.0)), &spot(0.0, 30.0)),
            "M · 30 blocs"
        );
        // West (-x) is on the right when looking south.
        let (_, turn) = bearing(&here(0.0), &spot(-10.0, 0.0)).unwrap();
        assert!((turn - 90.0).abs() < 0.01);
        // Looking west, someone south is on the left.
        let (_, turn) = bearing(&here(90.0), &spot(0.0, 10.0)).unwrap();
        assert!((turn + 90.0).abs() < 0.01);
        let (_, turn) = bearing(&here(-720.0 + 180.0), &spot(0.0, 10.0)).unwrap();
        assert!((turn.abs() - 180.0).abs() < 0.01);
        let mut elsewhere = spot(0.0, 0.0);
        elsewhere.dimension = "minecraft:the_end".into();
        assert_eq!(bearing(&here(0.0), &elsewhere), None);
        assert_eq!(dimension_name("minecraft:the_nether"), "Nether");
        assert_eq!(dimension_name("aether:the_aether"), "the aether");
    }

    #[test]
    fn music_searches_plays_and_stops() {
        let album = album(0);
        let dir = directory();
        let track = crate::proto::Track {
            title: "Titre".into(),
            url: "https://youtu.be/a".into(),
            seconds: 61,
        };
        let music = Music {
            available: true,
            busy: false,
            error: String::new(),
            results: vec![track.clone()],
            playing: Some(track),
            video: true,
            volume: 80,
            elapsed: 30,
            ..Music::default()
        };
        let page = full(
            &album,
            &dir,
            Page::Music,
            "daft",
            &Call::Idle,
            &Locate::default(),
            &music,
        );
        for click in [
            Click::MusicSearch,
            Click::MusicPlayTyped,
            Click::MusicStop,
            Click::MusicPlay(0),
            Click::MusicVideo(0),
            Click::MusicVideoTyped,
            Click::MusicPause,
            Click::MusicVolume(true),
            Click::MusicVolume(false),
            Click::Watch,
        ] {
            assert_eq!(click_at(&page, centre(&page, click)), Some(click));
        }
        assert!(texts(&page).contains(&"1:01"), "{:?}", texts(&page));
        let off = full(
            &album,
            &dir,
            Page::Music,
            "",
            &Call::Idle,
            &Locate::default(),
            &Music::default(),
        );
        assert!(
            off.iter()
                .all(|w| w.click.is_none_or(|c| c == Click::Back || c == Click::Home))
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

    fn with_everyone(unread: u16) -> Directory {
        let mut dir = directory();
        dir.people.push(crate::proto::Person {
            uuid: GENERAL,
            name: "Tout le monde".into(),
            unread,
            ..Default::default()
        });
        dir
    }

    #[test]
    fn the_chat_with_everyone_is_first_and_always_there() {
        let (album, dir) = (album(0), with_everyone(3));
        let page = with(&album, &dir, Page::Messages, "", &Call::Idle);
        let everyone = centre(&page, Click::Chat(GENERAL));
        assert!(everyone[1] < centre(&page, Click::Chat(7))[1]);
        // No number, nobody to add, and not among the contacts.
        let chat = with(&album, &dir, Page::Chat(GENERAL), "", &Call::Idle);
        assert!(texts(&chat).contains(&"Tout le monde"));
        assert!(
            chat.iter()
                .all(|w| w.click != Some(Click::AddPerson(GENERAL)))
        );
        let contacts = |pick| with(&album, &dir, Page::Contacts { pick }, "", &Call::Idle);
        let listed = |page: &[Widget]| {
            page.iter()
                .any(|w| w.click == Some(Click::Contact(GENERAL)))
        };
        assert!(!listed(&contacts(Pick::Open)));
        assert!(!listed(&contacts(Pick::Call)));
        assert!(listed(&contacts(Pick::Photo(1))));
    }

    #[test]
    fn messages_to_everyone_say_who_wrote_them() {
        let line = |author: &str, mine, text: &str| Line {
            author: author.into(),
            mine,
            text: text.into(),
            ..Line::default()
        };
        let thread = Thread {
            with: GENERAL,
            lines: vec![line("Léa", false, "salut"), line("Moi", true, "yo")],
        };
        let (album, dir) = (album(0), with_everyone(0));
        let page = Page::Chat(GENERAL);
        let chat = conversation(&album, &dir, &page, &thread, 0);
        let at = |page: &[Widget], text: &str| {
            let found = |w: &&Widget| matches!(&w.paint, Paint::Text { text: t, .. } if t == text);
            page.iter().find(found).map(|w| w.rect)
        };
        let (name, text) = (at(&chat, "Léa").unwrap(), at(&chat, "salut").unwrap());
        assert!(name[1] + 9.0 <= text[1] && name[0] < at(&chat, "Moi").unwrap()[0]);
        // Scrolled past the last one.
        let older = conversation(&album, &dir, &page, &thread, 1);
        assert!(at(&older, "yo").is_none());
        assert!(at(&older, "salut").unwrap()[1] > text[1]);
    }

    #[test]
    fn text_wraps_between_words() {
        assert_eq!(wrap("salut ça va", 8), ["salut ça", "va"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 4), [""]);
        assert_eq!(cut("bonjour à tous", 8), "bonjo...");
        assert_eq!(cut("ok", 8), "ok");
    }

    #[test]
    fn someone_elses_phone_shows_only_what_is_public() {
        let size = crate::screen::OTHER_GUI;
        let at = |glance: &Glance| {
            let widgets = super::glance(glance, size, crate::clock::local(0), 0);
            texts(&widgets)
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
        };
        let music = Glance {
            app: Glance::MUSIC,
            title: "Chanson".into(),
            secs: 65,
            total: 200,
            paused: false,
        };
        let lines = at(&music);
        assert!(lines.iter().any(|t| t.contains("Chanson")), "{lines:?}");
        assert!(lines.iter().any(|t| t.starts_with("1:05")), "{lines:?}");
        let private = Glance {
            app: Glance::PRIVATE,
            title: "Messages".into(),
            ..Glance::default()
        };
        let lines = at(&private);
        // The status bar, the back arrow and the app's name: nothing else.
        assert!(lines.contains(&"Messages".to_string()), "{lines:?}");
        assert!(lines.len() <= 5, "{lines:?}");
        let call = Glance {
            app: Glance::CALL,
            title: "Musos".into(),
            secs: 3,
            ..Glance::default()
        };
        assert!(at(&call).iter().any(|t| t.contains("Musos")));
    }
}
