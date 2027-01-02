//! The client half: the phone's screen, the camera, the photos it fetches
//! from the server and keeps as textures, messages, calls and their video,
//! video messages, the map, music and videos, and what shows over the game:
//! notifications, the call, the recording, the arrows to the players the
//! player sees.
use crate::caption::{self, MAX_CAPTION};
use crate::capture::{self, Aim};
use crate::chart::{Chart, Signal};
use crate::clock::GameTime;
use crate::crack;
use crate::field::Field;
use crate::frame::{self, Walls};
use crate::image::{self, PHOTO, SHOWN, Shape, THUMB};
use crate::jitter::Jitter;
use crate::lens;
use crate::map::{self, Look, SHEET, Sheet};
use crate::png::{self, Image};
use crate::pose::{self, Arm, Hold};
use crate::proto::{
    self, Album, Ask, Call, Dialed, Directory, GENERAL, Glance, Locate, Lookup, MemoLevel, Music,
    Notice, NoticeKind, Person, Place, Point, Points, Saved, Shop, Thread, Upload,
};
use crate::screen::{self, Icons, Shown};
use crate::store::{MAX_POINT_NAME, MAX_TEXT};
use crate::ui::{self, Click, Here, Lens, Page, Paint, Pick, Widget};
use crate::{clock, memo, movie, server, video};
use mod_api::client::hud_layout::PoseOp;
use mod_api::{
    CameraType, ClientHost, DrawContext, GuiDraw, Hand, HostBlockStates, HudMode, Identifier,
    ItemStack, LivingRef, PayloadBytes, PayloadId, PayloadSendError, SoundPlay, SoundRef,
    SoundSource, SoundState, Text,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The mod's id: it names its screen and its key.
pub const ID: &str = "smartphone";
pub const OPEN_KEY: &str = "open";
/// The key that takes the phone out, unless the player changes it. The
/// game binds it to the social interactions too: while both are on the same
/// key, it takes the phone out (`social_key`).
pub const OPEN_DEFAULT: &str = "key.keyboard.p";
/// In the camera: the front camera and back.
pub const SELFIE_KEY: &str = "selfie";
/// In the camera and while a video message records: portrait or landscape.
pub const ROTATE_KEY: &str = "rotate";
/// In the camera: the next shape, 16:9, 3:2 or 1:1.
pub const FORMAT_KEY: &str = "format";
/// Thumbnails kept as textures at once: 36 KB each.
const THUMBS: usize = 32;
/// PNG files kept in memory.
const FILES: usize = 64;
/// Photos asked for and not received yet.
const IN_FLIGHT: usize = 6;
/// A photo not come this long after it was asked is asked again, this
/// many times in all; then it is « Impossible de charger la photo » for a
/// while, and asked again after it.
const PHOTO_WAIT: Duration = Duration::from_secs(8);
const PHOTO_TRIES: u8 = 3;
const UNLOADABLE_FOR: Duration = Duration::from_secs(30);
/// The small textures are freed for a large one at most this often.
const ROOM_EVERY: Duration = Duration::from_secs(5);
/// The longest the phone waits for a search or a track (two `yt-dlp` of
/// 30 seconds at most on the server, and more).
const BUSY_LONGEST: Duration = Duration::from_secs(75);
const SLIDE: Duration = Duration::from_millis(120);
/// How long a notification shows, and how long it takes to slide in or out.
const POPUP: Duration = Duration::from_secs(5);
const POPUP_SLIDE: f32 = 0.18;
/// Notifications shown at once.
const POPUPS: usize = 3;
const POPUP_WIDTH: f32 = 168.0;
/// Players whose arrow shows at the top of the screen.
const ARROWS: usize = 3;
const FLASH: Duration = Duration::from_millis(250);
const RING_EVERY: Duration = Duration::from_millis(1600);
const MAX_ZOOM: f32 = 8.0;
/// The front camera's wheel widens the view up to this field of view:
/// more and the near ground goes see-through. The picture is then bent
/// towards a fisheye ([`lens`]), on screen and in the photo.
const MAX_FOV: f32 = 110.0;
/// Video messages' posters kept as textures.
const POSTERS: usize = 12;
/// A video stops showing when no frame came for this long.
const VIDEO_GONE: Duration = Duration::from_secs(2);
/// leboncoin open asks for its offers this often.
const SHOP_EVERY: Duration = Duration::from_secs(2);
/// Phone away in a call on the face, the last picture of it goes again
/// this often, well before the other side takes it for gone.
const FACE_AGAIN: Duration = Duration::from_secs(1);
/// The camera of calls and video messages.
const CAMERA_FOV: f32 = 70.0;
/// A standing player's eyes above their feet.
const EYE_HEIGHT: f64 = 1.62;

const SHUTTER: &str = "minecraft:ui.cartography_table.take_result";
const TEXT_SOUND: &str = "minecraft:block.note_block.bell";
const PHOTO_SOUND: &str = "minecraft:block.note_block.chime";
const MISSED_SOUND: &str = "minecraft:block.note_block.bass";
const RING_SOUND: &str = "minecraft:block.note_block.pling";
const RINGBACK_SOUND: &str = "minecraft:block.note_block.hat";
const LOCATE_SOUND: &str = "minecraft:block.note_block.flute";
/// What names a voice message as it plays (it has no sound file).
const MEMO_SOUND: &str = "smartphone:voice_message";
/// The longest side of the photo just taken, as the caption page shows it.
const SHOT_SIDE: u32 = 320;
/// Voice messages kept decoded, to play again.
const MEMOS: usize = 4;
/// Framed photos on the walls around with a texture.
const FRAMED: usize = 4;
/// How often the screens of the phones looked at are painted again.
const OTHERS_EVERY: Duration = Duration::from_millis(250);
/// How often the phone in the hand paints its screen again.
const HAND_EVERY: Duration = Duration::from_millis(50);
/// How often the map is drawn again as the player sees more land.
const MAP_EVERY: Duration = Duration::from_millis(500);
/// A voice message let go of sooner is a click, not a message.
const MEMO_SHORTEST: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct Client {
    album: Album,
    has_album: bool,
    page: Option<Page>,
    /// When the phone came out; None while it is put away.
    opened: Option<Instant>,
    /// The GUI's size at the last frame.
    size: [f32; 2],
    camera: Option<Camera>,
    flash: Option<Instant>,
    /// The notifications on screen, oldest first.
    popups: Vec<Popup>,
    directory: Directory,
    locate: Locate,
    music: Music,
    /// Where the player is, read at each frame.
    here: Option<Here>,
    /// Something is unread: the phone's icon shows a red dot.
    unread: Arc<AtomicBool>,
    /// The conversation last received, and how many of its latest messages
    /// are scrolled past.
    thread: Option<Thread>,
    older: usize,
    lookup: Option<Lookup>,
    dialed: Option<Dialed>,
    /// leboncoin, as last told, when its next offers come (Unix time),
    /// and when it was last asked for.
    shop: Shop,
    shop_renew: i64,
    shop_asked: Option<Instant>,
    /// The haggling with each seller, by offer, and the last price and reply
    /// heard for it.
    talks: HashMap<u32, Vec<ui::Say>>,
    heard: HashMap<u32, (u32, String)>,
    /// The number typed on a keypad.
    draft: String,
    /// The text fields: the message and whom it is for, the music's search.
    message: Field,
    message_to: Option<u128>,
    search: Field,
    /// When a field last changed: its caret shows, then blinks.
    caret_since: Option<Instant>,
    /// The camera, photos and video alike, takes them upright.
    portrait: bool,
    /// The photos' shape.
    shape: Shape,
    /// The photo just taken, before it goes: its caption, where its band
    /// is (0 the top, 1 the bottom), and the caption and band its texture
    /// shows, with the texture's size.
    shot: Option<Image>,
    caption: Field,
    band: f32,
    shot_shown: Option<(String, f32, [u32; 2])>,
    /// How the others hold their phones, by entity id, as the server
    /// tells; how this player does, as last told; each arm as raised now.
    holds: HashMap<u32, Hold>,
    hold_told: Hold,
    arms: HashMap<u32, Arm>,
    /// When this player last clicked or typed on the phone (`pose::now`),
    /// for the finger others see tap in the third person.
    taps: Vec<f32>,
    /// The phone this player uses has its screen cracked (`crack`); when a
    /// press last did nothing, the screen flickering.
    cracked: bool,
    glitch: Option<Instant>,
    cracked_item: Option<mod_api::ItemKey>,
    call: Call,
    /// When the call was picked up.
    call_start: Option<Instant>,
    /// When the phone rings next.
    ring_at: Option<Instant>,
    sounds: Vec<&'static str>,
    /// A photo was just taken: show the gallery, then the photo once kept.
    after_shot: bool,
    show_saved: bool,
    /// PNG files from the server, by photo, oldest first.
    files: HashMap<u32, Vec<u8>>,
    file_order: VecDeque<u32>,
    /// Photos asked for: when last, and how many times.
    asked: HashMap<u32, (Instant, u8)>,
    /// Photos that could not be loaded or shown, and since when.
    unloadable: HashMap<u32, Instant>,
    /// Photos with a thumbnail texture, oldest first.
    thumbs: VecDeque<u32>,
    /// Each thumbnail's size: a photo's shape.
    thumb_sizes: HashMap<u32, [f32; 2]>,
    /// The photo in the big texture, and its size there. The texture is
    /// made once, as large as a photo shows, and each photo goes in it:
    /// its room in the game's atlas stays, as smaller textures come and go
    /// around it.
    shown: Option<u32>,
    shown_size: [u32; 2],
    photo_made: bool,
    /// Since when a search or a track is waited for.
    busy_since: Option<Instant>,
    /// When the small textures were last freed for a large one.
    room_made: Option<Instant>,
    /// Whether the photo just taken has its texture.
    shot_made: bool,
    next_shot: u32,
    upload: Option<Upload>,
    /// The photo being sent, kept to show it once the server names it.
    sending: Option<(u32, Vec<u8>)>,
    /// When the last piece of it went.
    sent_at: Option<Instant>,
    asks: VecDeque<Ask>,
    /// Put the phone away, or switch to the camera, at the next tick.
    close: bool,
    start_camera: bool,
    /// Left a server: its photos' textures go at the next tick.
    forget_textures: bool,
    /// The mouse, at the last frame of the phone, in the phone's pixels.
    mouse: [f32; 2],
    /// How much smaller than the game's the phone draws its text and
    /// everything else, to fit more.
    scale: f32,
    /// The world's time of day, read at each frame.
    game: Option<GameTime>,
    /// The field of view of the last frame drawn.
    fov_seen: f32,
    /// The next photo goes to this player once kept.
    send_to: Option<u128>,
    /// The camera in the call.
    lens: Lens,
    recording: Option<Recording>,
    /// The view the player had before the camera filmed their face.
    view_before: Option<CameraType>,
    /// When the camera last asked for a frame.
    frame_at: Option<Instant>,
    /// Frames come in, decoded, for their textures.
    incoming: HashMap<u128, Image>,
    /// The YouTube video's frames, until their time.
    tube: Jitter<Image>,
    /// The videos with a texture: their size and last frame.
    videos: HashMap<u128, ([f32; 2], Instant)>,
    /// When the music's state came, to count how far it played.
    music_at: Option<Instant>,
    /// The page before the call's, to go back to once it ended.
    before_call: Option<Page>,
    /// The camera films the player's face from close, as a selfie.
    selfie_filming: bool,
    /// The last frame of the player's face sent in a call.
    face_frame: Option<Vec<u8>>,
    /// Video messages' posters with a texture, their size, oldest first.
    posters: HashMap<u32, [f32; 2]>,
    poster_order: VecDeque<u32>,
    posters_asked: HashSet<u32>,
    posters_in: Vec<(u32, Image)>,
    /// The video message played last.
    watching: Option<u32>,
    /// This player's entity; whether the arm holding their phone is the
    /// left one, and whether it's in the off hand, as the game draws them;
    /// and the angles of the arm holding it out for a selfie, as the
    /// selfie camera last placed it.
    me: Option<u32>,
    phone_left: bool,
    phone_off: bool,
    selfie_arm: [f32; 2],
    /// While the selfie camera films the face, where the player aims it
    /// (the mouse turns it), and the look last given to the player so that
    /// their head faces the camera (`selfie_look`).
    selfie_aim: Option<[f32; 2]>,
    selfie_set: Option<[f32; 2]>,
    /// Where the player looks this frame (`camera_pose`), in degrees.
    pub look_yaw: f32,
    /// This player's main hand is the left one, as their game told the
    /// server, or as the game drew them.
    main_left: bool,
    /// A phone held, by entity and arm (true for the left), when the game
    /// last drew it: their screen is lit.
    phones_seen: HashMap<(u32, bool), (Instant, bool)>,
    /// What the phones of the players looked at show, by their entity, as
    /// the server said, and when.
    glances: HashMap<u32, (Glance, Instant)>,
    /// What the player's own phone was said to show, and when.
    glance_sent: Option<(Glance, Instant)>,
    /// Their screens, painted, by entity.
    others: HashMap<u32, (Shown, Icons)>,
    others_at: Option<Instant>,
    /// The phone's item, to draw the phones held by the players.
    phone_item: Option<mod_api::ItemKey>,
    /// A phone is in one of this player's hands.
    phone_held: bool,
    /// The phone's screen in the hand, and when it was last painted.
    hand: Option<Shown>,
    hand_at: Option<Instant>,
    /// The key that takes the phone out, as bound now, read every second;
    /// and that key pressed as the social interactions' (`social_key`).
    open_key: OpenKey,
    key_checked: Option<Instant>,
    open_asked: bool,
    /// The voice message being recorded, and whether the mouse was on its
    /// button at the last frame.
    speaking: Option<Speaking>,
    on_mic: bool,
    /// Voice messages from the server, decoded, oldest first.
    memos: HashMap<u32, Arc<[i16]>>,
    memo_order: VecDeque<u32>,
    memo_asked: HashSet<u32>,
    /// The voice message playing or paused.
    listening: Option<Listening>,
    /// Sounds to stop at the next tick.
    to_stop: Vec<SoundRef>,
    /// The framed photos in view, as their blocks draw them.
    walls: Arc<Mutex<Walls>>,
    /// Framed photos with a texture, oldest first.
    framed: VecDeque<frame::Print>,
    /// A framed photo's texture was refused: none more for a while.
    framed_refused: Option<Instant>,
    /// The land the player saw; the world they are in, as the server names
    /// it, and their points there.
    chart: Chart,
    world: Option<u128>,
    points: Vec<Point>,
    /// Where the phone looks on the map, and the block the mouse holds
    /// while it moves it.
    look: Look,
    grab: Option<[f64; 2]>,
    /// What the map's texture shows, when it was last drawn, and whether
    /// it is made.
    sheet: Option<Sheet>,
    sheet_at: Option<Instant>,
    sheet_made: bool,
    /// The game's map colours, by packed colour.
    map_colours: Option<Box<[[u8; 4]; 256]>>,
    /// The point shown, and its name as it is typed.
    pin: Place,
    point_name: Field,
}

/// A voice message being recorded.
struct Speaking {
    to: u128,
    since: Instant,
    /// How loud the voice was, as the server told, the latest last.
    levels: VecDeque<u8>,
}

/// A voice message played, or paused.
struct Listening {
    memo: u32,
    /// Where it starts or stopped, in samples.
    from: u32,
    /// Playing: since when, and its sound once started.
    since: Option<Instant>,
    sound: Option<SoundRef>,
}

impl Listening {
    /// How far it played, in samples.
    fn at(&self) -> u32 {
        match (self.since, self.sound) {
            (Some(since), Some(_)) => {
                let played = since.elapsed().as_secs_f64() * f64::from(memo::RATE);
                self.from.saturating_add(played as u32)
            }
            _ => self.from,
        }
    }
}

/// A video message being recorded.
struct Recording {
    to: u128,
    since: Instant,
    lens: Lens,
}

struct Camera {
    /// The HUD and the view as the player had them.
    hud: HudMode,
    view: CameraType,
    /// A screenshot is on its way: the viewfinder isn't drawn.
    shooting: bool,
    since: Instant,
    /// 1 to [`MAX_ZOOM`], with the back camera.
    zoom: f32,
    /// The front camera: the player sees themself.
    selfie: bool,
    /// 0 to 1, with the front camera.
    fisheye: f32,
}

/// A notification at the bottom right.
struct Popup {
    title: String,
    text: String,
    /// The item drawn as its icon, on a tile of `colour`.
    icon: &'static str,
    colour: u32,
    /// The photo it shows, 0 for none.
    photo: u32,
    since: Instant,
    /// Where it is drawn now, from the bottom: it glides as others come.
    rise: Option<f32>,
}

impl Client {
    // ---- What the server sends ----

    /// The flag the phone's icon reads for its red dot.
    pub fn unread_flag(&self) -> Arc<AtomicBool> {
        self.unread.clone()
    }

    /// The framed photos' blocks tell what they show here.
    pub fn walls(&self) -> Arc<Mutex<Walls>> {
        self.walls.clone()
    }

    /// How loud the voice message being recorded is; or it stopped.
    pub fn memo_level(&mut self, level: MemoLevel) {
        let Some(speaking) = &mut self.speaking else {
            return;
        };
        if !level.recording {
            // Before any level, it may be the end of the one before.
            if !speaking.levels.is_empty() {
                self.speaking = None;
            }
            return;
        }
        speaking.levels.push_back(level.level);
        while speaking.levels.len() > 64 {
            speaking.levels.pop_front();
        }
    }

    /// A voice message asked for: decoded, it can play.
    pub fn memo_received(&mut self, id: u32, file: &[u8]) {
        self.memo_asked.remove(&id);
        let Some(voice) = memo::Memo::read(file) else {
            self.listening = None;
            return;
        };
        if self.memos.insert(id, voice.decode().into()).is_none() {
            self.memo_order.push_back(id);
        }
        while self.memo_order.len() > MEMOS {
            if let Some(old) = self.memo_order.pop_front() {
                self.memos.remove(&old);
            }
        }
    }

    fn update_unread(&self) {
        let unread = self.album.new_photos() > 0
            || self.directory.unread() > 0
            || !self.locate.asked_by.is_empty();
        self.unread.store(unread, Ordering::Relaxed);
    }

    pub fn album_received(&mut self, album: Album) {
        self.album = album;
        self.has_album = true;
        self.update_unread();
        let present = |id: u32| self.album.photos.iter().any(|p| p.id == id);
        if let Some(Page::Photo { id, .. }) = self.page
            && !present(id)
        {
            self.page = Some(Page::Gallery {
                scroll: 0,
                pick: None,
            });
        }
    }

    pub fn photo_received(&mut self, id: u32, file: &[u8]) {
        self.asked.remove(&id);
        if file.is_empty() {
            log::warn!("smartphone: photo {id}: the server has none to show");
            self.unloadable.insert(id, Instant::now());
            return;
        }
        log::info!("smartphone: photo {id} received, {} bytes", file.len());
        self.unloadable.remove(&id);
        self.keep_file(id, file.to_vec());
    }

    /// Photos asked for that didn't come: asked again, or given up on.
    fn late_photos(&mut self) {
        let now = Instant::now();
        for (&id, (at, tries)) in &mut self.asked {
            if now - *at < PHOTO_WAIT {
                continue;
            }
            if *tries >= PHOTO_TRIES {
                log::warn!("smartphone: photo {id}: nothing came after {tries} asks");
                self.unloadable.insert(id, now);
            } else {
                log::info!("smartphone: photo {id}: nothing came, asking again");
                *at = now;
                *tries += 1;
                self.asks.push_back(Ask::Photo(id));
            }
        }
        let unloadable = &self.unloadable;
        self.asked.retain(|id, _| !unloadable.contains_key(id));
        self.unloadable
            .retain(|_, since| now - *since < UNLOADABLE_FOR);
    }

    /// Asks for the photos `wanted` not here yet, as many at once as
    /// [`IN_FLIGHT`].
    fn ask_photos(&mut self, wanted: &[u32]) {
        for &id in wanted {
            if self.asked.len() >= IN_FLIGHT {
                break;
            }
            if !self.files.contains_key(&id)
                && !self.asked.contains_key(&id)
                && !self.unloadable.contains_key(&id)
            {
                log::info!("smartphone: asking for photo {id}");
                self.asked.insert(id, (Instant::now(), 1));
                self.asks.push_back(Ask::Photo(id));
            }
        }
    }

    /// Frees the small textures (thumbnails, posters, photos on walls), all
    /// made again as they show: room for a large one the game refused. Not
    /// more than once in [`ROOM_EVERY`]: false then.
    fn make_room(&mut self, host: &mut dyn ClientHost) -> bool {
        if self.room_made.is_some_and(|t| t.elapsed() < ROOM_EVERY) {
            return false;
        }
        self.room_made = Some(Instant::now());
        log::info!(
            "smartphone: freeing {} thumbnails, {} posters, {} framed photos for room",
            self.thumbs.len(),
            self.posters.len(),
            self.framed.len()
        );
        for id in std::mem::take(&mut self.thumbs) {
            free(host, &ui::thumb_texture(id));
        }
        self.thumb_sizes.clear();
        for (clip, _) in std::mem::take(&mut self.posters) {
            free(host, &ui::poster_texture(clip));
            self.posters_asked.remove(&clip);
        }
        self.poster_order.clear();
        for print in std::mem::take(&mut self.framed) {
            free(host, &frame::texture(print));
        }
        self.walls.lock().unwrap().ready.clear();
        true
    }

    /// Makes or updates texture `name` (an update takes a new size too),
    /// with room made for it if the game refuses it.
    fn upload(
        &mut self,
        host: &mut dyn ClientHost,
        name: &str,
        picture: &Image,
        exists: bool,
    ) -> bool {
        upload_texture(host, name, picture, exists)
            || (self.make_room(host) && upload_texture(host, name, picture, exists))
    }

    /// `picture` in the big texture, made the first time. False when the
    /// game refused it even with room made.
    fn show_photo(&mut self, host: &mut dyn ClientHost, picture: &Image) -> bool {
        for room_made in [false, true] {
            if room_made && !self.make_room(host) {
                break;
            }
            if !self.photo_made {
                let blank = Image {
                    width: SHOWN,
                    height: SHOWN,
                    rgba: vec![0; (SHOWN * SHOWN * 4) as usize],
                };
                self.photo_made = upload_texture(host, ui::PHOTO_TEXTURE, &blank, false);
            }
            if self.photo_made && upload_texture(host, ui::PHOTO_TEXTURE, picture, true) {
                return true;
            }
        }
        false
    }

    pub fn saved(&mut self, saved: Saved) {
        let Some((shot, file)) = self.sending.take() else {
            return;
        };
        if shot != saved.shot {
            self.sending = Some((shot, file));
            return;
        }
        if saved.id == 0 {
            self.info("La photo n'a pas pu être enregistrée.");
            self.send_to = None;
            return;
        }
        self.keep_file(saved.id, file);
        // Taken from a conversation: it goes there at once.
        if let Some(to) = self.send_to.take() {
            self.show_saved = false;
            self.asks.push_back(Ask::Send {
                photo: saved.id,
                to,
            });
            self.asks.push_back(Ask::Thread(to));
            if self.opened.is_some() {
                self.page = Some(Page::Chat(to));
            }
            return;
        }
        if std::mem::take(&mut self.show_saved)
            && self.opened.is_some()
            && matches!(self.page, Some(Page::Gallery { pick: None, .. }))
        {
            self.page = Some(Page::Photo {
                id: saved.id,
                full: false,
                confirm: false,
            });
        }
    }

    pub fn directory_received(&mut self, directory: Directory) {
        self.directory = directory;
        self.update_unread();
        // Nothing else says that something was said to everyone.
        let reading = self.opened.is_some()
            && matches!(
                self.page,
                Some(Page::Chat(GENERAL) | Page::Picture { chat: GENERAL, .. })
            );
        let unread = |p: &Person| p.unread > 0;
        if reading && self.directory.person(GENERAL).is_some_and(unread) {
            self.asks.push_back(Ask::Thread(GENERAL));
        }
    }

    pub fn locate_received(&mut self, locate: Locate) {
        self.locate = locate;
        self.update_unread();
    }

    /// The server's answer to a search or a track doesn't come: the phone
    /// stops waiting.
    fn music_waits(&mut self) {
        if !self.music.busy {
            self.busy_since = None;
            return;
        }
        let since = *self.busy_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= BUSY_LONGEST {
            log::warn!("smartphone: no answer from the server for the music");
            self.music.busy = false;
            self.music.error = "Le serveur ne répond pas : réessaie.".into();
            self.busy_since = None;
        }
    }

    pub fn music_received(&mut self, music: Music) {
        let video_started = music.video && !self.music.video;
        // What played ended, or something else plays: no poster to show.
        let ended = self.music.playing.is_some() && music.playing.is_none();
        let other = music.playing.as_ref().is_some_and(|t| !t.url.is_empty());
        if ended || other {
            self.watching = None;
        }
        self.music = music;
        self.music_at = Some(Instant::now());
        if video_started && self.page == Some(Page::Music) {
            self.page = Some(Page::Watch { full: false });
        }
    }

    /// A frame came: a call's, or the video the player plays.
    pub fn video_received(&mut self, kind: u8, from: u128, frame: &[u8]) {
        let key = if kind == proto::OF_PLAYER {
            ui::PLAYER
        } else {
            from
        };
        if key == ui::SELF {
            return;
        }
        let first = !self.videos.contains_key(&key) && !self.incoming.contains_key(&key);
        if kind == proto::OF_TUBE {
            match video::decode(frame) {
                Some(image) => self.tube.push(from as u32, image, Instant::now()),
                None if seldom("bad tube frame") => {
                    log::warn!("smartphone: a YouTube frame doesn't decode");
                }
                None => {}
            }
            return;
        }
        match video::decode(frame) {
            Some(image) => {
                if first && seldom(&format!("frame {key:x}")) {
                    log::info!(
                        "smartphone: first video frame of {key:x}, {} x {}, {} bytes",
                        image.width,
                        image.height,
                        frame.len()
                    );
                }
                self.incoming.insert(key, image);
            }
            None if seldom(&format!("bad frame {key:x}")) => {
                log::warn!("smartphone: a video frame of {key:x} doesn't decode");
            }
            None => {}
        }
    }

    /// A video message's poster came.
    pub fn poster_received(&mut self, clip: u32, frame: &[u8]) {
        if let Some(image) = video::decode(frame) {
            self.posters_in.push((clip, image));
        }
    }

    /// The social interactions' key is pressed (`key_mapping_pre`): when the
    /// phone's key is the same, it takes the phone out instead. True when it
    /// does.
    pub fn social_key(&mut self, host: &dyn ClientHost) -> bool {
        let binds = host.all_keybinds();
        let social = binds
            .iter()
            .find(|b| b.owner.is_empty() && b.id == "key.socialInteractions");
        let mine = binds.iter().find(|b| b.owner == ID && b.id == OPEN_KEY);
        let shared =
            matches!((social, mine), (Some(s), Some(m)) if s.key == m.key && m.modifiers == 0);
        if shared {
            self.open_asked = true;
        }
        shared
    }

    /// The game says which is this player's main hand.
    pub fn main_hand_left(&mut self, left: bool) {
        self.main_left = left;
    }

    /// Whether this player's `hand` is on the left.
    pub fn hand_is_left(&self, hand: Hand) -> bool {
        self.main_left != (hand == Hand::Off)
    }

    /// The world's time, `14:05`, as phones show it.
    pub fn time(&self) -> String {
        self.game.as_ref().map(GameTime::time).unwrap_or_default()
    }

    /// The arms of `entity` holding a phone (true for the left), and
    /// whether that is their off hand; none for this player's phone hidden
    /// from the selfie.
    pub fn phones_out(&self, entity: u32) -> Vec<(bool, bool)> {
        if Some(entity) == self.me && self.films_face() {
            return Vec::new();
        }
        let seen = Duration::from_millis(300);
        [false, true]
            .into_iter()
            .filter_map(|left| {
                let (at, off) = self.phones_seen.get(&(entity, left))?;
                (at.elapsed() < seen).then_some((left, *off))
            })
            .collect()
    }

    /// The phone's item, for the phones the players hold.
    pub fn phone_stack(&self) -> Option<mod_api::ItemStack> {
        mod_api::ItemStack::new(self.phone_item?, 1)
    }

    /// What `entity`'s phone shows, painted, and its icons. None when the server said nothing of it: a lit screen.
    pub fn other_screen(&self, entity: u32) -> Option<(Shown, Icons)> {
        self.others.get(&entity).cloned()
    }

    /// What the phone shows now, for the players who look at it: the app,
    /// and only what anyone near could see or hear.
    fn glance(&self) -> Glance {
        if !self.phone_held {
            return Glance::default();
        }
        let app = |app: u8, title: &str| Glance {
            app,
            title: title.to_owned(),
            ..Glance::default()
        };
        if self.camera.is_some() {
            return app(Glance::CAMERA, "");
        }
        if let Call::Ringing { name, .. } = &self.call {
            return app(Glance::RINGING, name);
        }
        let page = self.page.clone().unwrap_or(Page::Home);
        match page {
            Page::Home => app(Glance::HOME, ""),
            Page::Call | Page::Dialing(_) if self.call != Call::Idle => {
                let names: Vec<&str> = match &self.call {
                    Call::On { people, .. } => people.iter().map(|p| p.name.as_str()).collect(),
                    _ => Vec::new(),
                };
                Glance {
                    secs: self.call_secs(),
                    ..app(Glance::CALL, &names.join(", "))
                }
            }
            Page::Music | Page::Watch { .. } => match &self.music.playing {
                Some(track) => Glance {
                    secs: self.elapsed(),
                    total: track.seconds,
                    paused: self.music.paused,
                    ..app(Glance::MUSIC, &track.title)
                },
                None => app(Glance::PRIVATE, "Musique et vidéos"),
            },
            page => app(Glance::PRIVATE, ui::app_name(&page)),
        }
    }

    /// The server is told what the phone shows when it changes; the time
    /// of a song or a call only when it isn't where the others count it.
    fn send_glance(&mut self) {
        let now = self.glance();
        let moved = match &self.glance_sent {
            None => now.app != Glance::LOCKED,
            Some((sent, at)) => {
                let counted = if sent.paused || sent.app == Glance::HOME {
                    sent.secs
                } else {
                    sent.secs + at.elapsed().as_secs() as u32
                };
                Glance {
                    secs: 0,
                    ..sent.clone()
                } != Glance {
                    secs: 0,
                    ..now.clone()
                } || now.secs.abs_diff(counted) > 2
            }
        };
        if moved {
            self.asks.push_back(Ask::Screen(now.clone()));
            self.glance_sent = (now.app != Glance::LOCKED).then(|| (now, Instant::now()));
        }
    }

    /// What the phones of the players looked at show, from the server.
    pub fn glances_received(&mut self, glances: Vec<(u32, Glance)>) {
        let now = Instant::now();
        let before = std::mem::take(&mut self.glances);
        for (entity, glance) in glances {
            // The same as before: its clock goes on.
            let at = match before.get(&entity) {
                Some((old, at)) if *old == glance => *at,
                _ => now,
            };
            self.glances.insert(entity, (glance, at));
        }
    }

    /// Paints the screens of the phones looked at, four times a second;
    /// drops those no more looked at.
    pub fn others_frame(&mut self, host: &mut dyn ClientHost) {
        if self.others_at.is_some_and(|t| t.elapsed() < OTHERS_EVERY) {
            return;
        }
        self.others_at = Some(Instant::now());
        self.others.retain(|e, _| self.glances.contains_key(e));
        let mut entities: Vec<u32> = self.glances.keys().copied().collect();
        entities.sort_unstable();
        for entity in entities.into_iter().take(screen::OTHERS) {
            let (glance, at) = &self.glances[&entity];
            let mut glance = glance.clone();
            let counts = matches!(glance.app, Glance::MUSIC | Glance::CALL) && !glance.paused;
            if counts {
                glance.secs += at.elapsed().as_secs() as u32;
            }
            let unix = clock::now_secs();
            let size = screen::OTHER_GUI;
            let widgets = ui::glance(&glance, size, clock::local(unix), unix);
            let rect = ui::screen_rect(ui::phone_rect(size, 1.0));
            let shown = screen::lay_out(&widgets, rect);
            let icons = screen::icon_stacks(host, &shown);
            self.others.insert(entity, (shown, icons));
        }
    }

    /// How far what plays has played, in seconds.
    fn elapsed(&self) -> u32 {
        let since = match self.music_at {
            Some(at) if !self.music.paused && self.music.playing.is_some() => {
                at.elapsed().as_secs() as u32
            }
            _ => 0,
        };
        self.music.elapsed + since
    }

    pub fn thread_received(&mut self, thread: Thread) {
        // Scrolled up, the conversation stays where it is as others write.
        let before = self.thread.as_ref().filter(|t| t.with == thread.with);
        let last = before.and_then(|t| t.lines.last());
        let new = last.and_then(|last| thread.lines.iter().rev().position(|l| l == last));
        let wrote = new != Some(0) && thread.lines.last().is_some_and(|l| l.mine);
        self.older = match new {
            Some(new) if self.older > 0 && !wrote => {
                (self.older + new).min(thread.lines.len().saturating_sub(1))
            }
            _ => 0,
        };
        self.thread = Some(thread);
    }

    pub fn lookup_received(&mut self, lookup: Lookup) {
        self.lookup = Some(lookup);
    }

    pub fn shop_received(&mut self, shop: Shop) {
        self.shop_renew = clock::now_secs() + i64::from(shop.left);
        ui::hear_haggles(&mut self.talks, &mut self.heard, &shop);
        self.shop = shop;
    }

    pub fn dialed(&mut self, dialed: Dialed) {
        self.dialed = Some(dialed);
    }

    pub fn notice_received(&mut self, notice: Notice) {
        let in_chat = matches!(
            notice.kind,
            NoticeKind::Text | NoticeKind::Photo | NoticeKind::Video
        ) && self.opened.is_some()
            && self.page == Some(Page::Chat(notice.from));
        if in_chat {
            // Already on screen: fetch it, which also marks it read.
            self.asks.push_back(Ask::Thread(notice.from));
            self.sounds.push(TEXT_SOUND);
            return;
        }
        let (sound, icon, colour) = match notice.kind {
            NoticeKind::Text => (Some(TEXT_SOUND), "minecraft:writable_book", 0xff8e_24aa),
            NoticeKind::Photo => (Some(PHOTO_SOUND), "minecraft:painting", 0xff1e_88e5),
            NoticeKind::Video => (Some(PHOTO_SOUND), "minecraft:ender_eye", 0xffe5_3935),
            NoticeKind::MissedCall => (Some(MISSED_SOUND), "minecraft:bell", 0xffe5_3935),
            NoticeKind::Locate => (Some(LOCATE_SOUND), "minecraft:compass", 0xffe5_3935),
            NoticeKind::Music => (None, "minecraft:jukebox", 0xffff_8f00),
            NoticeKind::Info => (None, "minecraft:paper", 0xff54_5a66),
        };
        self.sounds.extend(sound);
        let text = if notice.kind == NoticeKind::Locate && self.opened.is_none() {
            format!("{} · {}", notice.text, self.open_key.label)
        } else {
            notice.text
        };
        self.popup(Popup {
            title: notice.title,
            text,
            icon,
            colour,
            photo: notice.photo,
            since: Instant::now(),
            rise: None,
        });
    }

    fn popup(&mut self, popup: Popup) {
        self.popups.push(popup);
        if self.popups.len() > POPUPS {
            self.popups.remove(0);
        }
    }

    fn info(&mut self, text: &str) {
        self.popup(Popup {
            title: "Téléphone".into(),
            text: text.into(),
            icon: "minecraft:paper",
            colour: 0xff54_5a66,
            photo: 0,
            since: Instant::now(),
            rise: None,
        });
    }

    pub fn call_received(&mut self, call: Call) {
        let now = Instant::now();
        self.call_start = match &call {
            Call::On {
                secs: Some(secs), ..
            } => now.checked_sub(Duration::from_secs(u64::from(*secs))),
            _ => None,
        };
        self.ring_at = match call {
            Call::Ringing { .. } | Call::On { secs: None, .. } => Some(now),
            _ => None,
        };
        let was_idle = self.call == Call::Idle;
        self.call = call;
        // A number typed turned out to be a player's: their call shows.
        if self.call != Call::Idle && matches!(self.page, Some(Page::Dialing(_))) {
            self.page = Some(Page::Call);
        }
        if self.call == Call::Idle {
            self.lens = Lens::Off;
        }
        if self.opened.is_none() {
            return;
        }
        if self.call == Call::Idle {
            if self.page == Some(Page::Call) {
                self.page = Some(Page::Home);
            }
        } else if was_idle || self.page == Some(Page::Dialer) {
            self.page = Some(Page::Call);
        }
    }

    fn call_secs(&self) -> u32 {
        self.call_start.map_or(0, |t| t.elapsed().as_secs() as u32)
    }

    fn keep_file(&mut self, id: u32, file: Vec<u8>) {
        if self.files.insert(id, file).is_none() {
            self.file_order.push_back(id);
        }
        while self.file_order.len() > FILES {
            if let Some(old) = self.file_order.pop_front() {
                self.files.remove(&old);
            }
        }
    }

    pub fn disconnected(&mut self) {
        self.chart.close();
        *self = Client {
            sheet_made: self.sheet_made,
            map_colours: self.map_colours.take(),
            walls: self.walls.clone(),
            framed: std::mem::take(&mut self.framed),
            main_left: self.main_left,
            to_stop: self
                .listening
                .take()
                .and_then(|l| l.sound)
                .into_iter()
                .collect(),
            thumbs: std::mem::take(&mut self.thumbs),
            thumb_sizes: std::mem::take(&mut self.thumb_sizes),
            photo_made: self.photo_made,
            shown_size: self.shown_size,
            next_shot: self.next_shot,
            unread: self.unread.clone(),
            videos: std::mem::take(&mut self.videos),
            posters: std::mem::take(&mut self.posters),
            view_before: self.view_before.take(),
            shot_shown: self.shot_shown.take(),
            shot_made: self.shot_made,
            ..Client::default()
        };
        capture::aim(None);
        lens::set(0.0, [PHOTO.0, PHOTO.1]);
        self.unread.store(false, Ordering::Relaxed);
        // Ids are the server's: another server's photo 3 is another photo.
        self.forget_textures = true;
    }

    // ---- Every tick ----

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        self.music_waits();
        if self.forget_textures {
            self.forget_textures = false;
            for id in std::mem::take(&mut self.thumbs) {
                free(host, &ui::thumb_texture(id));
            }
            self.thumb_sizes.clear();
            self.shown = None;
            for (key, _) in std::mem::take(&mut self.videos) {
                free(host, &ui::video_texture(key));
            }
            for (clip, _) in std::mem::take(&mut self.posters) {
                free(host, &ui::poster_texture(clip));
            }
            for print in std::mem::take(&mut self.framed) {
                free(host, &frame::texture(print));
            }
            self.walls.lock().unwrap().ready.clear();
        }
        self.game = host
            .local_player()
            .and_then(|p| p.dimension(host))
            .and_then(|d| host.level(&d.to_string()))
            .and_then(|level| level.day_time(host))
            .map(clock::game_time);
        if self.opened.is_some() && host.mod_screen() != Some(ID) && !self.start_camera {
            self.opened = None;
        }
        // The phone was dropped while out: it goes with it.
        if self.opened.is_some() && !carries_phone(host) {
            self.close = true;
        }
        // The key may come twice: from its own mapping, and from the social
        // interactions' that shares P by default (`social_key`).
        let mut open = std::mem::take(&mut self.open_asked);
        while host.consume_click(ID, OPEN_KEY) {
            open = true;
        }
        if self
            .key_checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.key_checked = Some(Instant::now());
            self.open_key = open_key(host);
        }
        let free = self.camera.is_none() && self.recording.is_none() && host.playing();
        if open && self.opened.is_none() && free {
            if carries_phone(host) {
                self.open(host);
            } else {
                action_bar(host, "Tu n'as pas de téléphone sur toi : /smartphone");
            }
        }
        // leboncoin open: its offers and the caps kept fresh.
        if self.opened.is_some()
            && matches!(self.page, Some(Page::Shop | Page::Ad(_)))
            && self.shop_asked.is_none_or(|t| t.elapsed() >= SHOP_EVERY)
        {
            self.shop_asked = Some(Instant::now());
            self.asks.push_back(Ask::Shop);
        }
        while host.consume_click(ID, SELFIE_KEY) {
            if let Some(recording) = &mut self.recording {
                recording.lens = match recording.lens {
                    Lens::Face => Lens::View,
                    _ => Lens::Face,
                };
            } else if let Some(camera) = &mut self.camera
                && !camera.shooting
            {
                camera.selfie = !camera.selfie;
                host.set_camera_type(if camera.selfie {
                    CameraType::ThirdPersonFront
                } else {
                    CameraType::FirstPerson
                });
            }
        }
        while host.consume_click(ID, ROTATE_KEY) {
            if self.recording.is_some() || self.camera.as_ref().is_some_and(|c| !c.shooting) {
                self.portrait = !self.portrait;
            }
        }
        while host.consume_click(ID, FORMAT_KEY) {
            if self.camera.as_ref().is_some_and(|c| !c.shooting) {
                self.shape = self.shape.next();
            }
        }
        // A voice message stops with the conversation it is for.
        if let Some(speaking) = &self.speaking
            && (self.opened.is_none() || self.page != Some(Page::Chat(speaking.to)))
        {
            self.stop_speaking(false);
        }
        if std::mem::take(&mut self.after_shot) {
            self.open(host);
            if self.opened.is_some() {
                // The caption, before the photo goes.
                self.page = Some(Page::Caption);
            }
        }
        self.ring(host);
        if self.close {
            self.close = false;
            host.mod_screen_close(ID);
            self.opened = None;
        }
        if self.start_camera {
            self.start_camera = false;
            host.mod_screen_close(ID);
            self.opened = None;
            let hud = host.hud_mode();
            let view = host.camera_type();
            host.set_hud_mode(HudMode::AllHidden);
            host.set_camera_type(CameraType::FirstPerson);
            self.camera = Some(Camera {
                hud,
                view,
                shooting: false,
                since: Instant::now(),
                zoom: 1.0,
                selfie: false,
                fisheye: 0.0,
            });
        }
        // A menu over the world (Escape, chat) leaves the camera.
        let settled = |c: &Camera| !c.shooting && c.since.elapsed() > Duration::from_millis(300);
        if self.camera.as_ref().is_some_and(settled) && !host.playing() {
            self.leave_camera(host);
        }
        // No answer from the server: the phone can take photos again.
        if self
            .sent_at
            .is_some_and(|t| t.elapsed() > Duration::from_secs(15))
        {
            self.sent_at = None;
            self.sending = None;
        }
        self.film(host);
        self.raise_arms(host);
        self.send_upload(host);
        self.send_asks(host);
        self.textures(host);
        self.video_textures(host);
        self.listen(host);
        self.framed_textures(host);
        self.chart.tick(host, self.world);
        self.map_texture(host);
        // The phone in the hand: the main one if both hold one.
        let in_main = holds_phone(host, Hand::Main);
        self.phone_held = in_main || holds_phone(host, Hand::Off);
        if self.phone_held {
            self.phone_off = !in_main;
            self.phone_left = self.hand_is_left(if in_main { Hand::Main } else { Hand::Off });
        }
        self.phones_seen
            .retain(|_, (at, _)| at.elapsed() < Duration::from_secs(1));
        if self.phone_item.is_none() {
            self.phone_item = server::item(host, server::ITEM);
            self.cracked_item = server::item(host, server::CRACKED);
        }
        self.cracked = phone_cracked(host);
        self.send_glance();
    }

    /// The voice message stops recording: it goes, or not.
    fn stop_speaking(&mut self, send: bool) {
        if let Some(speaking) = self.speaking.take() {
            let long_enough = speaking.since.elapsed() >= MEMO_SHORTEST;
            if send && !long_enough {
                self.info("Maintiens le bouton pour parler, relâche pour envoyer.");
            }
            self.asks.push_back(Ask::MemoStop(send && long_enough));
        }
    }

    /// Plays the voice message asked for, once here; notices its end.
    fn listen(&mut self, host: &mut dyn ClientHost) {
        for sound in self.to_stop.drain(..) {
            sound.stop(host);
        }
        let Some(listening) = &mut self.listening else {
            return;
        };
        let id = listening.memo;
        if listening.since.is_some() && listening.sound.is_none() {
            let Some(samples) = self.memos.get(&id) else {
                if self.memo_asked.insert(id) {
                    self.asks.push_back(Ask::Memo(id));
                }
                return;
            };
            if listening.from as usize >= samples.len() {
                listening.from = 0;
            }
            // At the player, on the voice's volume.
            let mut play = SoundPlay::ui(MEMO_SOUND);
            play.source = SoundSource::Voice;
            listening.sound = host.play_local_pcm(&play, samples, memo::RATE, 1, listening.from, 0);
            listening.since = Some(Instant::now());
            if listening.sound.is_none() {
                self.listening = None;
            }
            return;
        }
        // Its end: it shows whole again.
        let ended = listening.sound.is_some_and(|sound| {
            sound.state(host) == Some(SoundState::Stopped)
                && listening
                    .since
                    .is_some_and(|t| t.elapsed() > Duration::from_millis(500))
        });
        if ended {
            self.listening = None;
        }
    }

    /// Plays or pauses voice message `id`.
    fn play_memo(&mut self, id: u32) {
        match &mut self.listening {
            Some(listening) if listening.memo == id => {
                if listening.since.is_some() {
                    listening.from = listening.at();
                    listening.since = None;
                    self.to_stop.extend(listening.sound.take());
                } else {
                    listening.since = Some(Instant::now());
                }
            }
            _ => {
                if let Some(old) = self.listening.take() {
                    self.to_stop.extend(old.sound);
                }
                self.listening = Some(Listening {
                    memo: id,
                    from: 0,
                    since: Some(Instant::now()),
                    sound: None,
                });
            }
        }
    }

    /// Asks for the framed photos on the walls around, and makes their
    /// textures, one a tick.
    fn framed_textures(&mut self, host: &mut dyn ClientHost) {
        let in_view = self.walls.lock().unwrap().in_view();
        if in_view.is_empty() {
            return;
        }
        let wanted = &in_view[..in_view.len().min(FRAMED)];
        let ids: Vec<u32> = wanted.iter().map(|&(id, _)| id).collect();
        self.ask_photos(&ids);
        if self
            .framed_refused
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return;
        }
        let Some((print, picture)) = wanted
            .iter()
            .filter(|print| !self.framed.contains(print))
            .find_map(|&print| Some((print, png::read(self.files.get(&print.0)?)?)))
        else {
            return;
        };
        if self.framed.len() >= FRAMED {
            let Some(old) = self.framed.iter().position(|t| !wanted.contains(t)) else {
                return;
            };
            let Some(old) = self.framed.remove(old) else {
                return;
            };
            self.walls.lock().unwrap().ready.remove(&old);
            free(host, &frame::texture(old));
        }
        let [w, h] = frame::texture_size(print.1);
        let small = image::fit(&picture, w, h);
        if upload_texture(host, &frame::texture(print), &small, false) {
            self.framed.push_back(print);
            self.walls.lock().unwrap().ready.insert(print);
        } else {
            self.framed_refused = Some(Instant::now());
        }
    }

    /// What the phone's camera films: what the player sees or their face,
    /// for the call or a video message, a few frames a second.
    fn film(&mut self, host: &mut dyn ClientHost) {
        if let Some(recording) = &self.recording {
            let over = recording.since.elapsed() > Duration::from_secs(movie::MAX_SECONDS.into());
            if over || !carries_phone(host) {
                self.stop_recording(host, over);
            }
        }
        let in_call = matches!(self.call, Call::On { secs: Some(_), .. });
        let lens = match &self.recording {
            Some(recording) => recording.lens,
            None if in_call => self.lens,
            None => Lens::Off,
        };
        // Filming the face is the selfie camera: the game's front view,
        // close, as in the camera app. The player's own body is drawn only
        // in that view, for the whole frame: the game has no way to draw it
        // in the phone's camera alone. So the selfie view is on only while
        // the player looks at the phone; put away, their eyes are theirs
        // again and the call keeps the last picture of their face.
        // A video message's back camera is the player's eyes.
        let looking = self.opened.is_some() || self.recording.is_some();
        let view = match (lens, &self.recording) {
            (Lens::Face, _) if looking => Some(CameraType::ThirdPersonFront),
            (Lens::View, Some(_)) => Some(CameraType::FirstPerson),
            _ => None,
        };
        let view = view.filter(|_| self.camera.is_none());
        match view {
            Some(view) => {
                self.view_before.get_or_insert(host.camera_type());
                if host.camera_type() != view {
                    host.set_camera_type(view);
                }
            }
            None => {
                if let Some(before) = self.view_before.take() {
                    host.set_camera_type(before);
                }
            }
        }
        self.selfie_filming = view == Some(CameraType::ThirdPersonFront);
        if lens == Lens::Face && !looking {
            capture::aim(None);
            if let Some(frame) = &self.face_frame
                && self.frame_at.is_none_or(|t| t.elapsed() >= FACE_AGAIN)
            {
                self.frame_at = Some(Instant::now());
                let _ = send(
                    host,
                    proto::FRAME,
                    proto::write_frame(proto::FOR_CALL, frame),
                );
            }
            return;
        }
        let size = self.camera_size();
        let aim = match lens {
            Lens::Off => None,
            _ => aim(
                host,
                lens == Lens::Face,
                self.phone_left,
                self.selfie_aim,
                size,
            ),
        };
        capture::aim(aim);
        if aim.is_none() {
            self.frame_at = None;
            self.face_frame = None;
            return;
        }
        if let Some(still) = capture::take()
            && let Some(picture) = capture::to_image(&still)
        {
            let picture = image::fit(&picture, size[0], size[1]);
            if let Some(frame) = video::encode(&picture, proto::MAX_FRAME) {
                let purpose = if self.recording.is_some() {
                    proto::FOR_RECORDING
                } else {
                    proto::FOR_CALL
                };
                // A frame late is a frame lost: the next one comes soon.
                let _ = send(host, proto::FRAME, proto::write_frame(purpose, &frame));
                if lens == Lens::Face && self.recording.is_none() {
                    self.face_frame = Some(frame);
                }
            }
            self.incoming.insert(ui::SELF, picture);
        }
        let every = Duration::from_secs(1) / video::CAMERA_FPS;
        if self.frame_at.is_none_or(|t| t.elapsed() >= every) && !capture::pending() {
            self.frame_at = Some(Instant::now());
            capture::request();
        }
    }

    /// How this player holds the phone: filming with the camera, the arm
    /// out for a selfie, or reading it.
    fn my_hold(&self) -> Hold {
        if let Some(camera) = &self.camera {
            return if camera.selfie {
                Hold::Selfie
            } else {
                Hold::Filming
            };
        }
        if let Some(recording) = &self.recording {
            return match recording.lens {
                Lens::Face => Hold::Selfie,
                _ => Hold::Filming,
            };
        }
        match self.opened {
            Some(_) if self.selfie_filming => Hold::Selfie,
            Some(_) => Hold::Looking,
            None => Hold::None,
        }
    }

    /// Tells the server how this player holds the phone when it changes,
    /// and raises or lowers each player's arm a step.
    fn raise_arms(&mut self, host: &dyn ClientHost) {
        let mine = self.my_hold();
        if mine != self.hold_told {
            self.hold_told = mine;
            self.asks.push_back(Ask::Pose(mine));
        }
        let me = host.local_player().map(|p| p.entity().id());
        self.me = me;
        let now = pose::now();
        self.taps.retain(|t| now - t < 2.5);
        // A phone in the hand is held up in front of the chest: drawn there
        // a moment ago.
        let seen = Duration::from_millis(300);
        let in_hand: HashSet<u32> = self
            .phones_seen
            .iter()
            .filter(|(_, (at, _))| at.elapsed() < seen)
            .map(|((entity, _), _)| *entity)
            .collect();
        let mut entities: HashSet<u32> = self.holds.keys().copied().collect();
        entities.extend(self.arms.keys().copied());
        entities.extend(in_hand.iter().copied());
        entities.extend(me);
        let my_selfie = self.films_face();
        let mut shown = HashMap::new();
        for entity in entities {
            let told = if Some(entity) == me {
                mine
            } else {
                self.holds.get(&entity).copied().unwrap_or_default()
            };
            let wanted = match told {
                Hold::None if in_hand.contains(&entity) => Hold::Held,
                told => told,
            };
            // This player's own selfie: the arm points at the camera.
            let aim = (Some(entity) == me && wanted == Hold::Selfie && my_selfie).then_some([
                self.selfie_arm[0],
                self.selfie_arm[1],
                0.0,
            ]);
            let arm = self.arms.entry(entity).or_default();
            if !arm.tick(wanted, aim) {
                self.arms.remove(&entity);
                continue;
            }
            if arm.both() {
                let taps = (Some(entity) == me).then(|| self.taps.clone());
                shown.insert(entity, pose::Shown { arm: *arm, taps });
            }
        }
        *pose::shown() = Some(shown);
    }

    /// This player clicked or typed on the phone: their finger taps.
    fn tapped(&mut self) {
        self.taps.push(pose::now());
    }

    /// A press on a cracked screen that does nothing, half of the time: the
    /// screen flickers and a dead click sounds.
    fn missed(&mut self) -> bool {
        if !self.cracked || !crack::dead(crack::roll()) {
            return false;
        }
        self.glitch = Some(Instant::now());
        self.sounds.push(crack::DEAD_SOUND);
        true
    }

    /// Other players' holds, as the server tells them.
    pub fn holds_received(&mut self, holds: &[(u32, Hold)]) {
        for &(entity, hold) in holds {
            if hold == Hold::None {
                self.holds.remove(&entity);
            } else {
                self.holds.insert(entity, hold);
            }
        }
    }

    /// A phone drawn in `entity`'s hand (the left arm or the right, in the
    /// off hand or not).
    pub fn phone_seen(&mut self, entity: u32, left: bool, off: bool) {
        self.phones_seen
            .insert((entity, left), (Instant::now(), off));
        if Some(entity) == self.me {
            self.main_left = left != off;
        }
    }

    /// The pose of `entity`'s arms, the phone in that hand.
    pub fn arm_pose(&mut self, entity: u32, left: bool, off: bool) -> Option<mod_api::ArmPose> {
        self.phone_seen(entity, left, off);
        let arm = self.arms.get_mut(&entity)?;
        arm.left = left;
        pose::pose(entity, arm)
    }

    /// The angles of `entity`'s right arm and left one, as posed (NaN: the
    /// game's own).
    pub fn arm_angles(&self, entity: u32) -> Option<[[f32; 3]; 2]> {
        let arm = self.arms.get(&entity)?;
        let mine = (Some(entity) == self.me).then_some(self.taps.as_slice());
        Some(arm.angles(pose::finger(pose::now(), entity, mine)))
    }

    /// Ends the video message: sent, or thrown away.
    fn stop_recording(&mut self, host: &mut dyn ClientHost, send: bool) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        self.asks.push_back(Ask::RecordStop(send));
        if send {
            self.asks.push_back(Ask::Thread(recording.to));
        }
        capture::aim(None);
        self.selfie_filming = false;
        if let Some(view) = self.view_before.take() {
            host.set_camera_type(view);
        }
        self.page = Some(Page::Chat(recording.to));
        self.open(host);
    }

    /// The frames that came become their videos' textures; a video with
    /// no frame for a while goes.
    fn video_textures(&mut self, host: &mut dyn ClientHost) {
        for (clip, picture) in std::mem::take(&mut self.posters_in) {
            let name = ui::poster_texture(clip);
            let size = [picture.width as f32, picture.height as f32];
            let exists = self.posters.contains_key(&clip);
            if exists {
                free(host, &name);
                self.posters.remove(&clip);
                self.poster_order.retain(|c| *c != clip);
            }
            while self.poster_order.len() >= POSTERS {
                let Some(old) = self.poster_order.pop_front() else {
                    break;
                };
                self.posters.remove(&old);
                self.posters_asked.remove(&old);
                free(host, &ui::poster_texture(old));
            }
            if upload_texture(host, &name, &picture, false) {
                self.posters.insert(clip, size);
                self.poster_order.push_back(clip);
            }
        }
        // The posters of the video messages on screen.
        let mut wanted: Vec<u32> = self.watching.into_iter().collect();
        if let Some(Page::Chat(with)) = &self.page
            && self.opened.is_some()
        {
            let lines = self.thread.iter().filter(|t| t.with == *with);
            wanted.extend(
                lines
                    .flat_map(|t| t.lines.iter().rev().skip(self.older))
                    .filter(|l| l.clip != 0)
                    .map(|l| l.clip)
                    .take(POSTERS / 2),
            );
        }
        for clip in wanted {
            if self.posters_asked.insert(clip) {
                self.asks.push_back(Ask::Poster(clip));
            }
        }
        let now = Instant::now();
        let playing = self.music.video && self.music.playing.is_some();
        self.tube.pause(self.music.paused, now);
        if !playing {
            self.tube.clear();
        } else if let Some(picture) = self.tube.due(now) {
            self.incoming.insert(ui::PLAYER, picture);
        }
        for (key, picture) in std::mem::take(&mut self.incoming) {
            let size = [picture.width as f32, picture.height as f32];
            let name = ui::video_texture(key);
            // A new size goes in the same texture: made again, it might
            // find no room.
            let exists = self.videos.contains_key(&key);
            if self.upload(host, &name, &picture, exists) {
                if !exists {
                    log::info!("smartphone: video {name} shows, {size:?}");
                }
                self.videos.insert(key, (size, Instant::now()));
            }
        }
        let filming = self.recording.is_some() || self.lens != Lens::Off;
        let called = self.call != Call::Idle;
        let gone: Vec<u128> = self
            .videos
            .iter()
            .filter(|(key, (_, at))| match **key {
                ui::PLAYER => !playing,
                ui::SELF => !filming,
                _ => !called || at.elapsed() > VIDEO_GONE,
            })
            .map(|(key, _)| *key)
            .collect();
        for key in gone {
            self.videos.remove(&key);
            free(host, &ui::video_texture(key));
        }
    }

    /// Takes the phone out, on the page it was put away on, unless that
    /// page has no sense any more. A ringing phone shows the call.
    fn open(&mut self, host: &mut dyn ClientHost) {
        if host.mod_screen_open(ID) {
            self.opened = Some(Instant::now());
            let page = self.page.take().unwrap_or(Page::Home);
            let page = if matches!(self.call, Call::Ringing { .. }) {
                if page != Page::Call {
                    self.before_call = Some(page);
                }
                Page::Call
            } else {
                self.still(page)
            };
            // What it shows, fresh.
            if let Page::Chat(with) | Page::Picture { chat: with, .. } = page {
                self.asks.push_back(Ask::Thread(with));
            }
            self.page = Some(page);
            self.asks.push_back(Ask::Album);
        }
    }

    /// `page`, or where to go instead now that it shows nothing.
    fn still(&mut self, page: Page) -> Page {
        let gallery = Page::Gallery {
            scroll: 0,
            pick: None,
        };
        let in_album = |id: u32| self.album.photos.iter().any(|p| p.id == id);
        match page {
            Page::Call if self.call == Call::Idle => match self.before_call.take() {
                Some(before) if before != Page::Call => self.still(before),
                _ => Page::Home,
            },
            Page::Watch { .. } if self.music.playing.is_none() => Page::Music,
            Page::Photo { id, full, .. } if in_album(id) => Page::Photo {
                id,
                full,
                confirm: false,
            },
            Page::Photo { .. } => gallery,
            Page::Contacts {
                pick: Pick::Photo(id),
            } if !in_album(id) => gallery,
            Page::Point { id, .. }
            | Page::Contacts {
                pick: Pick::Point(id),
            } if id != 0 && !self.points.iter().any(|p| p.id == id) => Page::Map,
            Page::Contact(who) if self.directory.person(who).is_none() => {
                Page::Contacts { pick: Pick::Open }
            }
            page => page,
        }
    }

    fn leave_camera(&mut self, host: &mut dyn ClientHost) {
        lens::set(0.0, [PHOTO.0, PHOTO.1]);
        if let Some(camera) = self.camera.take() {
            host.set_hud_mode(camera.hud);
            host.set_camera_type(camera.view);
        }
        // Left without a photo: nothing goes to the conversation.
        if self.sending.is_none() && self.shot.is_none() {
            self.send_to = None;
        }
    }

    /// The ringtone while the phone rings, a quieter tone while calling,
    /// and the notification sounds.
    fn ring(&mut self, host: &mut dyn ClientHost) {
        for sound in self.sounds.drain(..) {
            let _ = host.play_local_sound(&SoundPlay::ui(sound), 0);
        }
        let Some(at) = self.ring_at else {
            return;
        };
        if at > Instant::now() {
            return;
        }
        let (sound, volume) = match self.call {
            Call::Ringing { .. } => (RING_SOUND, 1.0),
            Call::On { secs: None, .. } => (RINGBACK_SOUND, 0.4),
            _ => {
                self.ring_at = None;
                return;
            }
        };
        let mut play = SoundPlay::ui(sound);
        play.volume = volume;
        let _ = host.play_local_sound(&play, 0);
        self.ring_at = Some(at + RING_EVERY);
    }

    fn send_upload(&mut self, host: &mut dyn ClientHost) {
        // A few pieces a tick: a photo goes in well under a second.
        for _ in 0..4 {
            let Some(upload) = &mut self.upload else {
                return;
            };
            let Some(file) = self.sending.as_ref().map(|(_, file)| file) else {
                self.upload = None;
                return;
            };
            let start = upload.offset as usize;
            let end = (start + proto::CHUNK).min(file.len());
            let part = Upload {
                bytes: file[start..end].to_vec(),
                ..upload.clone()
            };
            match send(host, proto::UPLOAD, part.write()) {
                Ok(()) => upload.offset = end as u32,
                Err(PayloadSendError::Backpressure) => return,
                Err(e) => {
                    log::warn!("smartphone: sending a photo: {e:?}");
                    self.upload = None;
                    return;
                }
            }
            if end == file.len() {
                self.upload = None;
                self.sent_at = Some(Instant::now());
            }
        }
    }

    fn send_asks(&mut self, host: &mut dyn ClientHost) {
        while let Some(ask) = self.asks.pop_front() {
            match send(host, proto::ASK, ask.write()) {
                Ok(()) => {}
                Err(PayloadSendError::Backpressure) => {
                    self.asks.push_front(ask);
                    return;
                }
                Err(e) => log::warn!("smartphone: asking the server: {e:?}"),
            }
        }
    }

    /// The photos the phone and the notifications show now, the one opened
    /// first.
    fn wanted(&self) -> Vec<u32> {
        let mut wanted = self.on_phone();
        for popup in &self.popups {
            if popup.photo != 0 && !wanted.contains(&popup.photo) {
                wanted.push(popup.photo);
            }
        }
        wanted
    }

    fn on_phone(&self) -> Vec<u32> {
        let photos = &self.album.photos;
        match &self.page {
            Some(Page::Gallery { scroll, .. }) if self.opened.is_some() => {
                let screen = ui::screen_rect(ui::phone_rect(self.phone_size(), 1.0));
                let (visible, _) = ui::gallery_rows(screen, photos.len());
                photos
                    .iter()
                    .skip(scroll * 2)
                    .take((visible + 1) * 2)
                    .map(|p| p.id)
                    .collect()
            }
            Some(Page::Photo { id, .. }) if self.opened.is_some() => {
                let at = photos.iter().position(|p| p.id == *id).unwrap_or(0);
                let mut ids = vec![*id];
                ids.extend(photos.get(at + 1).map(|p| p.id));
                ids.extend(at.checked_sub(1).and_then(|i| photos.get(i)).map(|p| p.id));
                ids
            }
            Some(Page::Picture { id, .. } | Page::Print { id, .. }) if self.opened.is_some() => {
                vec![*id]
            }
            Some(Page::Chat(with)) if self.opened.is_some() => {
                let lines = self.thread.iter().filter(|t| t.with == *with);
                let mut ids: Vec<u32> = lines
                    .flat_map(|t| t.lines.iter().rev().skip(self.older))
                    .filter(|l| l.photo != 0)
                    .map(|l| l.photo)
                    .take(6)
                    .collect();
                ids.dedup();
                ids
            }
            _ => Vec::new(),
        }
    }

    /// Asks for the photos shown, and makes their textures.
    fn textures(&mut self, host: &mut dyn ClientHost) {
        // The photo just taken, with its caption as it will go.
        if let Some(shot) = &self.shot {
            // Shown on the phone only: smaller than the photo.
            let size = image::within([shot.width, shot.height], SHOT_SIDE);
            let now = (self.caption.text().to_owned(), self.band, size);
            if self.shot_shown.as_ref() != Some(&now) {
                let picture = caption::burn(shot, &now.0, now.1);
                let picture = image::fit(&picture, size[0], size[1]);
                let made = self.shot_made;
                self.shot_made = self.upload(host, ui::SHOT_TEXTURE, &picture, made) || made;
                self.shot_shown = self.shot_made.then_some(now);
            }
        } else if self.shot_made {
            self.shot_made = false;
            self.shot_shown = None;
            free(host, ui::SHOT_TEXTURE);
        }
        let wanted = self.wanted();
        self.late_photos();
        self.ask_photos(&wanted);

        let viewing =
            match self.page {
                Some(
                    Page::Photo { id, .. } | Page::Picture { id, .. } | Page::Print { id, .. },
                ) if self.opened.is_some() => Some(id),
                _ => None,
            };
        if let Some(id) = viewing
            && self.shown != Some(id)
            && !self.unloadable.contains_key(&id)
            && let Some(file) = self.files.get(&id)
        {
            match png::read(file) {
                None => {
                    log::warn!("smartphone: photo {id}: not a PNG the phone reads");
                    self.unloadable.insert(id, Instant::now());
                }
                Some(picture) => {
                    // In its own shape, in the big texture.
                    let [w, h] = image::within([picture.width, picture.height], SHOWN);
                    let picture = image::fit(&picture, w, h);
                    if self.show_photo(host, &picture) {
                        log::info!("smartphone: photo {id} shown, {w} x {h}");
                        self.shown = Some(id);
                        self.shown_size = [w, h];
                    } else {
                        log::warn!("smartphone: photo {id}: the game refused its texture");
                        self.unloadable.insert(id, Instant::now());
                    }
                }
            }
        }

        // A few thumbnails a tick at most: each is a PNG to read.
        let mut made = 0;
        for &id in &wanted {
            if made == 4 {
                break;
            }
            if self.thumb_sizes.contains_key(&id) {
                continue;
            }
            let Some(picture) = self.files.get(&id).and_then(|f| png::read(f)) else {
                continue;
            };
            made += 1;
            while self.thumbs.len() >= THUMBS {
                let Some(old) = self.thumbs.iter().position(|t| !wanted.contains(t)) else {
                    break;
                };
                let old = self.thumbs.remove(old).unwrap_or_default();
                self.thumb_sizes.remove(&old);
                free(host, &ui::thumb_texture(old));
            }
            let [w, h] = image::within([picture.width, picture.height], THUMB);
            let thumb = image::fit(&picture, w, h);
            if upload_texture(host, &ui::thumb_texture(id), &thumb, false) {
                self.thumbs.push_back(id);
                self.thumb_sizes.insert(id, [w as f32, h as f32]);
            }
        }
    }

    // ---- Input ----

    /// The use key with the phone in hand takes it out; in the camera, the
    /// attack key takes a photo and the use key goes back to the phone.
    pub fn interaction(
        &mut self,
        host: &mut dyn ClientHost,
        attack: bool,
        press: bool,
        hand: Hand,
    ) -> bool {
        if self.recording.is_some() {
            // Left click sends, right click throws it away.
            if press {
                self.stop_recording(host, attack);
            }
            return true;
        }
        if let Some(camera) = &mut self.camera {
            if !press {
                return true;
            }
            if attack {
                if camera.shooting {
                    return true;
                }
                match host.request_screenshot() {
                    Ok(()) => camera.shooting = true,
                    Err(e) => action_bar(host, &format!("Photo impossible : {e}")),
                }
            } else {
                self.leave_camera(host);
                self.open(host);
                if self.opened.is_some() {
                    self.page = Some(Page::Gallery {
                        scroll: 0,
                        pick: None,
                    });
                }
            }
            return true;
        }
        if attack || !press || !holds_phone(host, hand) {
            return false;
        }
        self.open(host);
        true
    }

    /// A screenshot is ready. True when it was the camera's: it becomes a
    /// photo, and nothing is written to the screenshots folder.
    pub fn screenshot(&mut self, host: &mut dyn ClientHost, frame: &Image) -> bool {
        let Some(camera) = &mut self.camera else {
            return false;
        };
        if !camera.shooting {
            return false;
        }
        camera.shooting = false;
        let fisheye = if camera.selfie { camera.fisheye } else { 0.0 };
        self.flash = Some(Instant::now());
        self.sounds.push(SHUTTER);
        if self.sending.is_some() {
            action_bar(host, "Attends que la photo précédente soit envoyée...");
            return true;
        }
        // The fisheye is in the frame, drawn over the game (`lens`); a frame
        // the pass couldn't draw on gets it here.
        let bent;
        let frame = if fisheye > 0.0 && !lens::drawn() {
            let fov = if self.fov_seen > 0.0 {
                self.fov_seen
            } else {
                70.0
            };
            let tan = (f64::from(fov) / 2.0).to_radians().tan();
            let size = [frame.width, frame.height];
            bent = lens::Lens::new(size, tan, fisheye, self.photo_size()).apply(frame);
            &bent
        } else {
            frame
        };
        let [width, height] = self.photo_size();
        self.shot = Some(image::fit(frame, width, height));
        self.caption.clear();
        self.caption.active = false;
        self.band = caption::START;
        // The caption first, on the phone.
        self.leave_camera(host);
        self.after_shot = true;
        true
    }

    /// The photo just taken goes, with its caption: kept in the gallery,
    /// and sent to the conversation it was taken from.
    fn send_shot(&mut self) -> Page {
        let back = match self.send_to {
            Some(to) => Page::Chat(to),
            None => Page::Gallery {
                scroll: 0,
                pick: None,
            },
        };
        let Some(shot) = self.shot.take() else {
            return back;
        };
        if self.sending.is_some() {
            self.shot = Some(shot);
            self.info("Attends que la photo précédente soit envoyée...");
            return Page::Caption;
        }
        let photo = caption::burn(&shot, self.caption.text(), self.band);
        let file = png::write(&photo);
        if file.len() > proto::MAX_UPLOAD {
            self.info("Photo trop lourde, désolé.");
            self.send_to = None;
            return back;
        }
        self.next_shot = self.next_shot.wrapping_add(1);
        self.upload = Some(Upload {
            shot: self.next_shot,
            total: file.len() as u32,
            offset: 0,
            bytes: Vec::new(),
        });
        self.sending = Some((self.next_shot, file));
        // Taken from a conversation: back to it, where it shows once sent.
        self.show_saved = self.send_to.is_none();
        back
    }

    /// The photo just taken is thrown away.
    fn drop_shot(&mut self) {
        self.shot = None;
        self.caption.clear();
    }

    /// A photo's size: its shape, upright or not.
    fn photo_size(&self) -> [u32; 2] {
        self.shape.size(self.portrait)
    }

    /// The size of the camera's frames in calls and video messages.
    fn camera_size(&self) -> [u32; 2] {
        if self.portrait {
            [video::CAMERA.1, video::CAMERA.0]
        } else {
            [video::CAMERA.0, video::CAMERA.1]
        }
    }

    /// Puts the caption's band where `at` is on the photo, in the phone's
    /// pixels.
    fn place_band(&mut self, widgets: &[Widget], at: [f32; 2]) -> bool {
        let Some(photo) = widgets.iter().find(|w| w.click == Some(Click::Shot)) else {
            return false;
        };
        let [x, y, w, h] = photo.rect;
        if at[0] < x || at[0] > x + w {
            return false;
        }
        self.band = ((at[1] - y) / h.max(1.0)).clamp(0.0, 1.0);
        true
    }

    /// The mouse dragged with a button down: the caption's band, or the
    /// map, follows it.
    pub fn dragged(&mut self, at: [f32; 2]) -> bool {
        if let (Some(spot), Some(Page::Map)) = (self.grab, &self.page) {
            let at = [at[0] / self.scale(), at[1] / self.scale()];
            self.look = self.look();
            self.look.follow = false;
            self.look.hold(self.map_area(), at, spot);
            return true;
        }
        if self.opened.is_none() || self.page != Some(Page::Caption) {
            return false;
        }
        let widgets = self.widgets(Instant::now());
        let at = [at[0] / self.scale(), at[1] / self.scale()];
        self.place_band(&widgets, at)
    }

    /// The wheel in the camera: zoom with the back camera, fisheye with
    /// the front one. True when it was the camera's.
    pub fn camera_scroll(&mut self, amount: f64) -> bool {
        let Some(camera) = &mut self.camera else {
            return false;
        };
        if amount == 0.0 {
            return true;
        }
        let up = amount > 0.0;
        if camera.selfie {
            let step = if up { 1.0 } else { -1.0 };
            camera.fisheye = ((camera.fisheye * 20.0).round() + step).clamp(0.0, 20.0) / 20.0;
        } else {
            let step = if up { 1.25 } else { 1.0 / 1.25 };
            camera.zoom = (camera.zoom * step).clamp(1.0, MAX_ZOOM);
        }
        true
    }

    /// The field of view while the camera is out: narrower when zoomed,
    /// wider with the fisheye.
    pub fn fov(&mut self, degrees: f32) -> Option<f32> {
        let Some(camera) = self.camera.as_ref() else {
            lens::set(0.0, [PHOTO.0, PHOTO.1]);
            return None;
        };
        let fisheye = if camera.selfie { camera.fisheye } else { 0.0 };
        lens::set(fisheye, self.photo_size());
        let fov = if camera.selfie {
            // Most of the widening comes with the first steps, most of
            // the bending with the last ones.
            let wide = 1.0 - (1.0 - camera.fisheye).powi(2);
            degrees + (MAX_FOV - degrees).max(0.0) * wide
        } else {
            degrees / camera.zoom
        };
        // What the photo saw, for its fisheye.
        self.fov_seen = fov;
        Some(fov)
    }

    /// The front camera films the face: from the phone in the hand held
    /// out, the phone and that arm out of the picture.
    pub fn films_face(&self) -> bool {
        self.camera.as_ref().is_some_and(|c| c.selfie) || self.selfie_filming
    }

    /// How far the game's camera is from the player: at their eyes with
    /// the front camera, [`Client::camera_pose`] moving it from there.
    pub fn camera_distance(&self) -> Option<f32> {
        self.films_face().then_some(0.0)
    }

    /// The front camera, at the phone and turned to the face. The game's
    /// The hand slot of this player's phone while the selfie camera films
    /// them: their own phone isn't in its picture.
    pub fn hidden_phone(&self) -> Option<bool> {
        self.films_face().then_some(self.phone_off)
    }

    /// front view has it at the eyes, turned back from where they look.
    pub fn camera_pose(
        &mut self,
        body_yaw: f32,
        position: &mut [f64; 3],
        yaw: &mut f32,
        pitch: &mut f32,
    ) {
        if !self.films_face() {
            return;
        }
        let [aim_yaw, aim_pitch] = self.selfie_aim.unwrap_or([*yaw - 180.0, -*pitch]);
        let shot = capture::selfie(*position, aim_yaw, aim_pitch, body_yaw, self.phone_left);
        self.selfie_arm = shot.arm;
        *position = shot.at;
        *yaw = shot.yaw;
        *pitch = shot.pitch;
    }

    /// Each frame, before it is drawn: while the selfie camera films the
    /// face, the mouse aims the camera, and the player's own look (their
    /// head, as everyone sees it) turns to the camera, so that they look
    /// into it. Their look comes back to where they aimed once it stops.
    pub fn selfie_look(&mut self, host: &mut dyn ClientHost) {
        let Some(player) = host.local_player() else {
            return;
        };
        let entity = player.entity();
        let Some([yaw, pitch]) = entity.rotation(&*host) else {
            return;
        };
        // What the mouse turned since the look was set.
        let turned = |aim: [f32; 2], set: [f32; 2]| {
            [
                aim[0] + yaw - set[0],
                (aim[1] + pitch - set[1]).clamp(-90.0, 90.0),
            ]
        };
        if !self.films_face() {
            if let (Some(aim), Some(set)) = (self.selfie_aim.take(), self.selfie_set.take()) {
                let [y, p] = turned(aim, set);
                let _ = host.set_local_rotation(y, p);
            }
            return;
        }
        let aim = match (self.selfie_aim, self.selfie_set) {
            (Some(aim), Some(set)) => turned(aim, set),
            _ => [yaw, pitch],
        };
        let Some([x, y, z]) = entity.position(&*host) else {
            return;
        };
        let eye = [x, y + EYE_HEIGHT, z];
        let body_yaw = entity.body_yaw(&*host).unwrap_or(aim[0]);
        let shot = capture::selfie(eye, aim[0], aim[1], body_yaw, self.phone_left);
        let (to_yaw, to_pitch) = capture::facing([
            shot.at[0] - eye[0],
            shot.at[1] - eye[1],
            shot.at[2] - eye[2],
        ]);
        // The nearest way round from where the player looks now.
        let to_yaw = yaw + (to_yaw - yaw + 180.0).rem_euclid(360.0) - 180.0;
        if host.set_local_rotation(to_yaw, to_pitch).is_ok() {
            self.selfie_aim = Some(aim);
            self.selfie_set = Some([to_yaw, to_pitch]);
        }
    }

    pub fn clicked(&mut self, at: [f32; 2], button: i32) -> bool {
        if self.opened.is_none() {
            return false;
        }
        self.tapped();
        if button == 1 {
            let at = [at[0] / self.scale(), at[1] / self.scale()];
            if !self.point_at(at) {
                self.back();
            }
            return true;
        }
        if self.missed() {
            return true;
        }
        let widgets = self.widgets(Instant::now());
        let at = [at[0] / self.scale(), at[1] / self.scale()];
        let click = ui::click_at(&widgets, at);
        // The caption keeps the keys while its band is moved.
        if !matches!(
            click,
            Some(Click::Field | Click::Shot | Click::PointColour(_))
        ) {
            self.let_go();
        }
        if click == Some(Click::Shot) {
            self.place_band(&widgets, at);
        }
        if click == Some(Click::Land) {
            self.grab = Some(self.look().spot(self.map_area(), at));
        }
        if let Some(click) = click {
            self.act(click);
        }
        true
    }

    /// The mouse button let go: a voice message being recorded goes if it
    /// is let go on its button.
    pub fn released(&mut self, at: [f32; 2], button: i32) -> bool {
        if button == 0 && self.grab.take().is_some() {
            return true;
        }
        if self.opened.is_none() || button != 0 || self.speaking.is_none() {
            return false;
        }
        let at = [at[0] / self.scale(), at[1] / self.scale()];
        let inside = self.on_mic(at);
        self.stop_speaking(inside);
        true
    }

    /// `at`, in the phone's pixels, is on the voice message's button.
    fn on_mic(&self, at: [f32; 2]) -> bool {
        let widgets = self.widgets(Instant::now());
        matches!(ui::click_at(&widgets, at), Some(Click::Mic(_)))
    }

    pub fn scrolled(&mut self, amount: f64) -> bool {
        if self.opened.is_none() {
            return false;
        }
        let photos = self.album.photos.len();
        let screen = ui::screen_rect(ui::phone_rect(self.phone_size(), 1.0));
        let (visible, rows) = ui::gallery_rows(screen, photos);
        if let Some(Page::Gallery { scroll, .. }) = &mut self.page {
            let last = rows.saturating_sub(visible);
            *scroll = if amount > 0.0 {
                scroll.saturating_sub(1)
            } else {
                (*scroll + 1).min(last)
            };
        }
        if let (Some(Page::Chat(with)), Some(thread)) = (&self.page, &self.thread)
            && thread.with == *with
        {
            let last = thread.lines.len().saturating_sub(1);
            self.older = if amount > 0.0 {
                (self.older + 1).min(last)
            } else {
                self.older.saturating_sub(1)
            };
        }
        if let Some(Page::Points { scroll }) = &mut self.page {
            let last = self.points.len().saturating_sub(1);
            *scroll = if amount > 0.0 {
                scroll.saturating_sub(1)
            } else {
                (*scroll + 1).min(last)
            };
        }
        let area = self.map_area();
        if self.page == Some(Page::Map) && ui::inside(area, self.mouse) {
            self.look = self.look();
            self.look.zoom(area, self.mouse, amount > 0.0);
        }
        true
    }

    // ---- The map ----

    pub fn points_received(&mut self, points: Points) {
        self.world = Some(points.world);
        self.points = points.points;
        if let Some(page @ (Page::Point { .. } | Page::Contacts { .. })) = self.page.clone() {
            self.page = Some(self.still(page));
        }
    }

    /// Where the map is on the phone, all the way up.
    fn map_area(&self) -> ui::Rect {
        let screen = ui::screen_rect(ui::phone_rect(self.phone_size(), 1.0));
        ui::map_area(ui::content_rect(screen))
    }

    /// Where the phone looks on the map now: at the player once put away.
    fn look(&self) -> Look {
        let mut look = self.look;
        look.follow |= self.opened.is_none();
        if let Some(here) = self.here.as_ref().filter(|_| look.follow) {
            look.centre = [here.pos[0], here.pos[2]];
        }
        look
    }

    /// A right click on the map: a new point there. False elsewhere.
    fn point_at(&mut self, at: [f32; 2]) -> bool {
        if self.page != Some(Page::Map) || self.chart.signal != Signal::On {
            return false;
        }
        let click = ui::click_at(&self.widgets(Instant::now()), at);
        if !matches!(click, Some(Click::Land | Click::Point(_))) {
            return false;
        }
        let spot = self.look().spot(self.map_area(), at);
        self.new_point(spot);
        true
    }

    /// The page of a new point at `spot`, its name to type.
    fn new_point(&mut self, spot: [f64; 2]) {
        let Some(here) = &self.here else {
            return;
        };
        self.pin = Place {
            name: String::new(),
            colour: self.pin.colour,
            dimension: here.dimension.clone(),
            at: spot.map(|v| v.floor() as i32),
        };
        self.point_name = Field::default();
        self.point_name.activate();
        self.caret_since = Some(Instant::now());
        self.page = Some(Page::Point {
            id: 0,
            listed: false,
            confirm: false,
        });
    }

    /// The map drawn in its texture, when what it shows moved out of it or
    /// changed.
    fn map_texture(&mut self, host: &mut dyn ClientHost) {
        let shows = self.page == Some(Page::Map)
            && self.chart.signal == Signal::On
            && (self.opened.is_some() || self.phone_held);
        if !shows || self.here.is_none() {
            return;
        }
        let look = self.look();
        let area = self.map_area();
        let drawn = self.sheet.is_some_and(|s| s.covers(&look, area));
        let lately = self.sheet_at.is_some_and(|t| t.elapsed() < MAP_EVERY);
        if (drawn && !self.chart.changed) || (lately && (drawn || self.sheet.is_none())) {
            return;
        }
        let colours = self.map_colours.get_or_insert_with(|| {
            let states = host.block_states();
            let colour = |packed: usize| states.map_color_rgba(packed as u8).unwrap_or_default();
            let mut colours: Box<[[u8; 4]; 256]> = Box::new(std::array::from_fn(colour));
            colours[usize::from(map::VOID)] = [10, 8, 18, 255];
            colours
        });
        self.chart.changed = false;
        let sheet = Sheet::around(&look);
        let picture = Image {
            width: SHEET[0],
            height: SHEET[1],
            rgba: self.chart.paint(&sheet, colours),
        };
        let made = self.upload(host, ui::MAP_TEXTURE, &picture, self.sheet_made);
        self.sheet_made |= made;
        self.sheet = made.then_some(sheet);
        self.sheet_at = Some(Instant::now());
    }

    pub fn key(&mut self, key: &str) -> bool {
        if self.opened.is_none() {
            return false;
        }
        self.tapped();
        if crack::may_miss(key) && self.missed() {
            return true;
        }
        if self.speaking.is_some() {
            if key == "key.keyboard.escape" {
                self.stop_speaking(false);
            }
            return true;
        }
        // The caption's band moves up and down, the field taking keys or not.
        if self.page == Some(Page::Caption) {
            let step = match key {
                "key.keyboard.up" => -0.05,
                "key.keyboard.down" => 0.05,
                _ => 0.0,
            };
            if step != 0.0 {
                self.band = (self.band + step).clamp(0.0, 1.0);
                return true;
            }
        }
        if let Some(field) = self.field()
            && field.active
        {
            match key {
                "key.keyboard.escape" => field.active = false,
                "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                    let click = match self.page {
                        Some(Page::Chat(_)) => Click::SendText,
                        Some(Page::Caption) => Click::SendShot,
                        Some(Page::Point { .. }) => Click::SavePoint,
                        Some(Page::Music) if is_link(self.search.text()) => Click::MusicPlayTyped,
                        _ => Click::MusicSearch,
                    };
                    self.act(click);
                }
                _ => {
                    field.key(key);
                }
            }
            // Keys that would type stay with the field.
            self.caret_since = Some(Instant::now());
            return true;
        }
        let keypad = matches!(self.page, Some(Page::AddContact | Page::Dialer));
        match key {
            "key.keyboard.backspace" if keypad && !self.draft.is_empty() => {
                self.draft.pop();
            }
            "key.keyboard.backspace" => self.back(),
            "key.keyboard.enter" | "key.keyboard.keypad.enter" if keypad => {
                self.act(Click::Confirm)
            }
            "key.keyboard.left" => self.act(Click::Prev),
            "key.keyboard.right" => self.act(Click::Next),
            _ => return false,
        }
        true
    }

    /// The text field of the page shown, if it has one.
    fn field(&mut self) -> Option<&mut Field> {
        match self.page {
            Some(Page::Chat(_)) => Some(&mut self.message),
            Some(Page::Music) => Some(&mut self.search),
            Some(Page::Caption) => Some(&mut self.caption),
            Some(Page::Point { .. }) => Some(&mut self.point_name),
            _ => None,
        }
    }

    /// A character typed: into the field that has the keys, or the number.
    pub fn typed(&mut self, c: char) -> bool {
        if self.opened.is_none() {
            return false;
        }
        self.tapped();
        // A cracked screen misses letters one by one.
        if self.missed() {
            return true;
        }
        let most = match self.page {
            Some(Page::Caption) => MAX_CAPTION,
            Some(Page::Point { .. }) => MAX_POINT_NAME,
            _ => MAX_TEXT,
        };
        if let Some(field) = self.field()
            && field.typed(c, most)
        {
            self.caret_since = Some(Instant::now());
            return true;
        }
        if matches!(self.page, Some(Page::AddContact | Page::Dialer)) {
            if let Some(digit) = c.to_digit(10) {
                self.act(Click::Digit(digit as u8));
            }
            return true;
        }
        false
    }

    /// No field has the keys any more.
    fn let_go(&mut self) {
        self.message.active = false;
        self.search.active = false;
        self.caption.active = false;
        self.point_name.active = false;
    }

    fn back(&mut self) {
        self.let_go();
        let contacts = Page::Contacts { pick: Pick::Open };
        self.page = match self.page.take() {
            Some(Page::Gallery { pick: Some(_), .. }) => Some(contacts),
            Some(Page::Picture { chat, .. }) => Some(Page::Chat(chat)),
            Some(Page::Contacts { pick: Pick::Call }) => Some(Page::Call),
            Some(Page::Contacts { pick: Pick::Locate }) => Some(Page::Locate),
            Some(Page::Contacts {
                pick: Pick::Point(id),
            }) => Some(Page::Point {
                id,
                listed: false,
                confirm: false,
            }),
            Some(Page::Point { listed: true, .. }) => Some(Page::Points { scroll: 0 }),
            Some(Page::Point { .. } | Page::Points { .. }) => Some(Page::Map),
            Some(Page::Photo { full: true, id, .. }) => Some(Page::Photo {
                id,
                full: false,
                confirm: false,
            }),
            Some(Page::Photo { .. }) => Some(Page::Gallery {
                scroll: 0,
                pick: None,
            }),
            Some(Page::Contacts {
                pick: Pick::Photo(id),
            }) => Some(Page::Photo {
                id,
                full: false,
                confirm: false,
            }),
            Some(Page::Contact(_) | Page::AddContact | Page::Strangers) => Some(contacts),
            Some(Page::Chat(_)) => Some(Page::Messages),
            Some(Page::Ad(_)) => Some(Page::Shop),
            Some(Page::Print { id, .. }) => Some(Page::Photo {
                id,
                full: false,
                confirm: false,
            }),
            Some(Page::Watch { full: true }) => Some(Page::Watch { full: false }),
            Some(Page::Watch { full: false }) => Some(Page::Music),
            Some(Page::Caption) => {
                self.drop_shot();
                match self.send_to.take() {
                    Some(to) => Some(Page::Chat(to)),
                    None => Some(Page::Gallery {
                        scroll: 0,
                        pick: None,
                    }),
                }
            }
            Some(Page::Home) | None => {
                self.close = true;
                Some(Page::Home)
            }
            _ => Some(Page::Home),
        };
    }

    fn act(&mut self, click: Click) {
        let photos = &self.album.photos;
        let page = self.page.clone().unwrap_or(Page::Home);
        let before = page.clone();
        let next = match (click, &page) {
            (Click::Camera, _) => {
                self.start_camera = true;
                return;
            }
            (Click::Home, _) => Page::Home,
            (Click::Back, _) => {
                self.back();
                return;
            }
            (Click::Gallery, _) => Page::Gallery {
                scroll: 0,
                pick: None,
            },
            (Click::Contacts, _) => Page::Contacts { pick: Pick::Open },
            (Click::Pick(pick), _) => Page::Contacts { pick },
            (Click::Messages, _) => Page::Messages,
            (Click::Locate, _) => Page::Locate,
            (Click::Map, _) => Page::Map,
            (Click::Land, _) => page,
            (Click::MapZoom(closer), _) => {
                let area = self.map_area();
                let middle = [area[0] + area[2] / 2.0, area[1] + area[3] / 2.0];
                self.look.zoom(area, middle, closer);
                page
            }
            (Click::MapFollow, _) => {
                self.look.follow = true;
                page
            }
            (Click::PointHere, _) => {
                if let Some(here) = &self.here {
                    self.new_point([here.pos[0], here.pos[2]]);
                }
                return;
            }
            (Click::Points, _) => Page::Points { scroll: 0 },
            (Click::Point(id), _) => match self.points.iter().find(|p| p.id == id) {
                Some(point) => {
                    self.pin = point.place.clone();
                    self.point_name = Field::holding(&self.pin.name);
                    Page::Point {
                        id,
                        listed: matches!(page, Page::Points { .. }),
                        confirm: false,
                    }
                }
                None => page,
            },
            (Click::PointColour(colour), _) => {
                self.pin.colour = colour;
                page
            }
            (Click::SavePoint, Page::Point { id, .. }) => {
                let name = self.point_name.text().to_owned();
                let colour = self.pin.colour;
                self.asks.push_back(match *id {
                    0 => Ask::AddPoint(Place {
                        name,
                        ..self.pin.clone()
                    }),
                    id => Ask::EditPoint { id, name, colour },
                });
                self.back();
                return;
            }
            (
                Click::DeletePoint(id),
                Page::Point {
                    listed,
                    confirm: false,
                    ..
                },
            ) => Page::Point {
                id,
                listed: *listed,
                confirm: true,
            },
            (Click::DeletePoint(id), _) => {
                self.asks.push_back(Ask::RemovePoint(id));
                self.back();
                return;
            }
            (Click::ShowPoint, _) => {
                self.look.centre = self.pin.at.map(|v| f64::from(v) + 0.5);
                self.look.follow = false;
                Page::Map
            }
            (Click::AddPoint(i), _) => {
                let line = self.thread.as_ref().and_then(|t| t.lines.get(i));
                if let Some(place) = line.and_then(|l| l.point.clone()) {
                    self.asks.push_back(Ask::AddPoint(place));
                }
                page
            }
            (Click::Shop, _) => {
                self.shop_asked = Some(Instant::now());
                self.asks.push_back(Ask::Shop);
                Page::Shop
            }
            (Click::Offer(id), _) => Page::Ad(id),
            (Click::Buy(id), _) => {
                self.asks.push_back(Ask::Buy(id));
                page
            }
            (Click::Haggle(id), _) => {
                self.asks.push_back(Ask::Haggle(id));
                page
            }
            (Click::Field, _) => {
                if let Some(field) = self.field() {
                    field.activate();
                    self.caret_since = Some(Instant::now());
                }
                return;
            }
            (Click::Music, _) => Page::Music,
            (Click::Shot, _) => page,
            (Click::SendShot, _) => self.send_shot(),
            (Click::Retake, _) => {
                self.drop_shot();
                self.start_camera = true;
                return;
            }
            (Click::Rotate, _) => {
                self.portrait = !self.portrait;
                page
            }
            (Click::Format, _) => {
                self.shape = self.shape.next();
                page
            }
            (Click::Mic(to), _) => {
                if self.speaking.is_none() {
                    self.message.active = false;
                    self.asks.push_back(Ask::MemoStart(to));
                    self.speaking = Some(Speaking {
                        to,
                        since: Instant::now(),
                        levels: VecDeque::new(),
                    });
                }
                page
            }
            (Click::Memo(id), _) => {
                self.play_memo(id);
                page
            }
            (Click::Print(id), _) => {
                let picture = self.files.get(&id).and_then(|f| png::read(f));
                match picture {
                    Some(picture) => Page::Print {
                        id,
                        shape: [picture.width, picture.height],
                    },
                    None => page,
                }
            }
            (Click::PrintAt(id, size), _) => {
                let [width, height] = size;
                self.asks.push_back(Ask::Print {
                    photo: id,
                    width,
                    height,
                });
                Page::Photo {
                    id,
                    full: false,
                    confirm: false,
                }
            }
            (Click::AskPosition(who), _) => {
                self.asks.push_back(Ask::Locate(who));
                Page::Locate
            }
            (Click::LocateAnswer(from, accept), _) => {
                self.asks.push_back(Ask::LocateAnswer { from, accept });
                // Answered here: it leaves the list now.
                self.locate.asked_by.retain(|(who, _)| *who != from);
                self.update_unread();
                page
            }
            (Click::StopSeeing(who), _) => {
                self.asks.push_back(Ask::StopLocate {
                    who,
                    sharing: false,
                });
                page
            }
            (Click::StopSharing(who), _) => {
                self.asks.push_back(Ask::StopLocate { who, sharing: true });
                page
            }
            (Click::MusicSearch | Click::MusicPlayTyped, _) => {
                let query = self.search.text().trim().to_owned();
                if !query.is_empty() && !self.music.busy {
                    self.music.busy = true;
                    self.asks.push_back(if click == Click::MusicSearch {
                        Ask::MusicSearch(query)
                    } else {
                        Ask::MusicPlay(query)
                    });
                }
                page
            }
            (Click::MusicPlay(i), _) => {
                if let Some(track) = self.music.results.get(i)
                    && !self.music.busy
                {
                    self.music.busy = true;
                    self.asks.push_back(Ask::MusicPlay(track.url.clone()));
                }
                page
            }
            (Click::MusicStop, _) => {
                self.asks.push_back(Ask::MusicStop);
                page
            }
            (Click::MusicVideoTyped, _) => {
                let query = self.search.text().trim().to_owned();
                if !query.is_empty() && !self.music.busy {
                    self.music.busy = true;
                    self.asks.push_back(Ask::MusicPlayVideo(query));
                }
                page
            }
            (Click::MusicVideo(i), _) => {
                if let Some(track) = self.music.results.get(i)
                    && !self.music.busy
                {
                    self.music.busy = true;
                    self.asks.push_back(Ask::MusicPlayVideo(track.url.clone()));
                }
                page
            }
            (Click::MusicPause, _) => {
                self.asks.push_back(Ask::MusicPause(!self.music.paused));
                page
            }
            (Click::MusicVolume(up), _) => {
                let volume = if up {
                    self.music.volume.saturating_add(10).min(100)
                } else {
                    self.music.volume.saturating_sub(10)
                };
                self.music.volume = volume;
                self.asks.push_back(Ask::MusicVolume(volume));
                page
            }
            (Click::Watch, _) => Page::Watch { full: false },
            (Click::WatchFull, Page::Watch { full }) => Page::Watch { full: !full },
            (Click::Clip(clip), _) => {
                self.watching = Some(clip);
                self.asks.push_back(Ask::PlayClip(clip));
                Page::Watch { full: false }
            }
            (Click::ChatPhoto, Page::Chat(to)) => {
                self.send_to = Some(*to);
                self.start_camera = true;
                return;
            }
            (Click::ChatVideo, Page::Chat(to)) => {
                self.recording = Some(Recording {
                    to: *to,
                    since: Instant::now(),
                    lens: Lens::Face,
                });
                self.asks.push_back(Ask::RecordStart(*to));
                self.close = true;
                page
            }
            (Click::CallLens(lens), _) => {
                self.lens = lens;
                self.asks.push_back(Ask::CallVideo(lens != Lens::Off));
                page
            }
            (Click::Picture(id), Page::Chat(chat)) => Page::Picture { id, chat: *chat },
            (Click::Phone, _) if self.call != Call::Idle => Page::Call,
            (Click::Phone, _) => {
                self.draft.clear();
                Page::Dialer
            }
            (Click::AddContact, _) => {
                self.draft.clear();
                Page::AddContact
            }
            (Click::Chat(with), _) => {
                // A message started for someone else isn't for them.
                if self.message_to != Some(with) {
                    self.message.clear();
                    self.message_to = Some(with);
                }
                self.older = 0;
                self.asks.push_back(Ask::Thread(with));
                Page::Chat(with)
            }
            (Click::CallPerson(who), _) => self.call(who),
            (Click::Strangers, _) => Page::Strangers,
            (Click::AddPerson(who), _) => {
                if let Some(person) = self.directory.person(who) {
                    self.asks.push_back(Ask::AddContact(person.number));
                }
                page
            }
            (Click::RemoveContact(who), _) => {
                self.asks.push_back(Ask::RemoveContact(who));
                Page::Contacts { pick: Pick::Open }
            }
            (Click::PhotoFor(who), _) => {
                let name = self
                    .directory
                    .person(who)
                    .map_or_else(String::new, |p| p.name.clone());
                Page::Gallery {
                    scroll: 0,
                    pick: Some((who, name)),
                }
            }
            (Click::Digit(digit), _) => {
                if self.draft.len() < 4 {
                    self.draft.push(char::from(b'0' + digit.min(9)));
                    if let Ok(number) = self.draft.parse::<u16>()
                        && self.draft.len() == 4
                    {
                        self.asks.push_back(Ask::Lookup(number));
                    }
                }
                page
            }
            (Click::Erase, _) => {
                self.draft.pop();
                page
            }
            (Click::Confirm, Page::AddContact) => match self.typed_number() {
                Some(number) => {
                    self.asks.push_back(Ask::AddContact(number));
                    Page::Contacts { pick: Pick::Open }
                }
                None => page,
            },
            // The server decides what a number is: a service's, a
            // player's, or nobody's.
            (Click::Confirm, Page::Dialer) if !self.draft.is_empty() => {
                self.dial(self.draft.clone())
            }
            (Click::SendText, Page::Chat(to)) => {
                let text = crate::store::clean_text(self.message.text());
                if !text.is_empty() {
                    self.asks.push_back(Ask::Text { to: *to, text });
                    self.message.clear();
                }
                page
            }
            (Click::Answer(yes), _) => {
                self.asks.push_back(Ask::Answer(yes));
                page
            }
            (Click::HangUp, _) => {
                self.asks.push_back(Ask::HangUp);
                page
            }
            (
                Click::Thumb(id),
                Page::Gallery {
                    pick: Some((to, _)),
                    ..
                },
            ) => self.send_photo(id, *to),
            (Click::Thumb(id), _) => self.view(id),
            (Click::Prev | Click::Next, Page::Photo { id, .. }) => {
                let at = photos.iter().position(|p| p.id == *id).unwrap_or(0);
                let to = if click == Click::Prev {
                    at.checked_sub(1)
                } else {
                    Some(at + 1)
                };
                match to.and_then(|i| photos.get(i)) {
                    Some(photo) => self.view(photo.id),
                    None => page,
                }
            }
            (Click::Full, Page::Photo { id, full, .. }) => Page::Photo {
                id: *id,
                full: !full,
                confirm: false,
            },
            (Click::Send, Page::Photo { id, .. }) => Page::Contacts {
                pick: Pick::Photo(*id),
            },
            (
                Click::Delete,
                Page::Photo {
                    id, confirm: true, ..
                },
            ) => {
                self.asks.push_back(Ask::Delete(*id));
                Page::Gallery {
                    scroll: 0,
                    pick: None,
                }
            }
            (Click::Delete, Page::Photo { id, .. }) => Page::Photo {
                id: *id,
                full: false,
                confirm: true,
            },
            (Click::Contact(to), Page::Contacts { pick }) => match pick {
                Pick::Open => Page::Contact(to),
                Pick::Photo(id) => self.send_photo(*id, to),
                Pick::Call => self.call(to),
                Pick::Locate => {
                    self.asks.push_back(Ask::Locate(to));
                    Page::Locate
                }
                Pick::Point(id) => {
                    self.asks.push_back(Ask::SharePoint { id: *id, to });
                    self.write_to(to)
                }
            },
            (Click::Contact(who), _) => Page::Contact(who),
            _ => page,
        };
        if next == Page::Call && before != Page::Call {
            self.before_call = Some(before.clone());
        }
        if next != before {
            self.let_go();
        }
        self.page = Some(next);
    }

    /// Calls a player; a contact who isn't on doesn't ring: the phone
    /// says so, and since when.
    fn call(&mut self, who: u128) -> Page {
        let person = self.directory.person(who);
        let away = person.and_then(|p| ui::presence(p, clock::now_secs()));
        if let (Some(person), Some((false, state))) = (person, away) {
            // Added to a call going: the call stays on screen.
            if self.call != Call::Idle {
                let line = format!("{} : {}", person.name, state.to_lowercase());
                self.info(&line);
                return Page::Call;
            }
            let number = format!("{:04}", person.number);
            self.dialed = Some(Dialed {
                number: number.clone(),
                name: person.name.clone(),
                ok: false,
                text: state,
            });
            return Page::Dialing(number);
        }
        self.asks.push_back(Ask::Call(who));
        Page::Call
    }

    /// Calls a number that may be nobody's: the server answers.
    fn dial(&mut self, number: String) -> Page {
        self.dialed = None;
        self.draft.clear();
        self.asks.push_back(Ask::Dial(number.clone()));
        Page::Dialing(number)
    }

    /// Sends a photo, and shows it in the conversation.
    fn send_photo(&mut self, photo: u32, to: u128) -> Page {
        self.asks.push_back(Ask::Send { photo, to });
        self.write_to(to)
    }

    /// The conversation with `to`, fresh.
    fn write_to(&mut self, to: u128) -> Page {
        self.asks.push_back(Ask::Thread(to));
        if self.message_to != Some(to) {
            self.message.clear();
            self.message_to = Some(to);
        }
        Page::Chat(to)
    }

    /// The four digits typed, as a number.
    fn typed_number(&self) -> Option<u16> {
        (self.draft.len() == 4)
            .then(|| self.draft.parse().ok())
            .flatten()
    }

    /// Opens a photo, which stops being new.
    fn view(&mut self, id: u32) -> Page {
        if self.album.photos.iter().any(|p| p.id == id && p.new) {
            self.asks.push_back(Ask::Seen(id));
        }
        Page::Photo {
            id,
            full: false,
            confirm: false,
        }
    }

    // ---- Drawing ----

    /// How much smaller than the game's GUI the phone draws: about three
    /// quarters, so each of its pixels stays a whole number of the
    /// screen's.
    fn scale(&self) -> f32 {
        if self.scale > 0.0 {
            self.scale.clamp(0.25, 1.0)
        } else {
            1.0
        }
    }

    /// The screen's size in the phone's pixels.
    fn phone_size(&self) -> [f32; 2] {
        [self.size[0] / self.scale(), self.size[1] / self.scale()]
    }

    fn widgets(&self, now: Instant) -> Vec<Widget> {
        let slide = self
            .opened
            .map_or(0.0, |t| (now - t).as_secs_f32() / SLIDE.as_secs_f32());
        let page = self.page.clone().unwrap_or(Page::Home);
        self.widgets_of(&page, slide, self.mouse)
    }

    /// The phone's widgets for `page`, `slide` of the way up, the mouse at
    /// `mouse`.
    fn widgets_of(&self, page: &Page, slide: f32, mouse: [f32; 2]) -> Vec<Widget> {
        // The compass turns as smoothly as the view.
        let here = self.here.clone().map(|mut h| {
            h.yaw = self.look_yaw;
            h
        });
        let videos: HashMap<u128, [f32; 2]> = self
            .videos
            .iter()
            .map(|(k, (size, _))| (*k, *size))
            .collect();
        let mut widgets = ui::build(&ui::View {
            album: &self.album,
            page,
            size: self.phone_size(),
            slide,
            now: clock::local(clock::now_secs()),
            unix: clock::now_secs(),
            thumbs: &self.thumb_sizes,
            shown_size: self.shown_size.map(|n| n.max(1) as f32),
            unloadable: &self.unloadable,
            shown: self.shown,
            directory: &self.directory,
            thread: self.thread.as_ref(),
            older: self.older,
            lookup: self.lookup.as_ref(),
            dialed: self.dialed.as_ref(),
            draft: &self.draft,
            message: &self.message,
            search: &self.search,
            caption: &self.caption,
            shot: self
                .shot_shown
                .as_ref()
                .map(|s| [s.2[0] as f32, s.2[1] as f32]),
            shot_to_chat: self.send_to.is_some(),
            blink: self
                .caret_since
                .is_none_or(|t| t.elapsed().as_millis() % 1000 < 500),
            call: &self.call,
            call_secs: self.call_secs(),
            locate: &self.locate,
            music: &self.music,
            here: here.as_ref(),
            mouse,
            game: self.game,
            videos: &videos,
            lens: self.lens,
            elapsed: self.elapsed(),
            posters: &self.posters,
            watching: self.watching,
            shop: &self.shop,
            talks: &self.talks,
            shop_renew: self.shop_renew,
            speaking: self.speaking.as_ref().map(|s| ui::Speaking {
                secs: s.since.elapsed().as_secs_f32(),
                levels: s.levels.iter().copied().collect(),
                inside: self.on_mic,
            }),
            heard: self.listening.as_ref().map(|l| ui::Heard {
                memo: l.memo,
                secs: l.at() as f32 / memo::RATE as f32,
                playing: l.since.is_some(),
            }),
            format: image::ratio(self.photo_size()),
            map: ui::MapView {
                signal: self.chart.signal,
                look: self.look(),
                sheet: self.sheet,
                points: &self.points,
                pin: Some(&self.pin),
            },
            point_name: &self.point_name,
        });
        if self.cracked {
            // Over the whole view for a page that fills it.
            let size = self.phone_size();
            let full = matches!(
                page,
                Page::Photo { full: true, .. } | Page::Picture { .. } | Page::Watch { full: true }
            );
            let glass = if full {
                [0.0, 0.0, size[0], size[1]]
            } else {
                ui::screen_rect(ui::phone_rect(size, slide))
            };
            widgets.extend(crack::lines(glass));
        }
        widgets
    }

    /// Each frame: the phone's screen painted for the phone in the hand, in
    /// the first person, twenty times a second at most. Open, it is the
    /// phone as it shows; put away, the page it was left on.
    pub fn hand_frame(&mut self, host: &mut dyn ClientHost) {
        let seen = self.phone_held && host.camera_type() == CameraType::FirstPerson;
        if !seen || self.hand_at.is_some_and(|t| t.elapsed() < HAND_EVERY) {
            return;
        }
        self.hand_at = Some(Instant::now());
        let ringing = matches!(self.call, Call::Ringing { .. });
        let away = self.opened.is_none();
        let page = match self.page.clone().unwrap_or(Page::Home) {
            _ if ringing && away => Page::Call,
            Page::Call if self.call == Call::Idle => Page::Home,
            page => page,
        };
        let mouse = if away { [-1.0; 2] } else { self.mouse };
        let mut widgets = self.widgets_of(&page, 1.0, mouse);
        let screen = ui::screen_rect(ui::phone_rect(self.phone_size(), 1.0));
        if ringing && away {
            // Answered with a click, once out.
            let [x, y, w, h] = screen;
            let band = [x, y + h - 16.0, w, 16.0];
            let text = format!("{} pour voir l'appel", self.open_key.label);
            widgets.push(ui::Widget {
                rect: band,
                paint: ui::Paint::Fill(0xff10_1218),
                click: None,
            });
            widgets.push(ui::Widget {
                rect: band,
                paint: ui::Paint::Text {
                    text,
                    color: 0xffff_ffff,
                    centred: true,
                },
                click: None,
            });
        }
        self.hand = Some(screen::lay_out(&widgets, screen));
    }

    /// What the phone in the hand shows.
    pub fn hand(&self) -> Option<&Shown> {
        self.hand.as_ref()
    }

    /// The phone, over the world (its own screen).
    pub fn draw_phone(
        &mut self,
        draw: &mut dyn DrawContext,
        host: &dyn ClientHost,
        mouse: [f32; 2],
    ) {
        self.size = draw.size();
        self.scale = phone_scale(host);
        let s = self.scale();
        self.mouse = [mouse[0] / s, mouse[1] / s];
        self.here = here(host);
        if self.opened.is_none() {
            return;
        }
        let widgets = self.widgets(Instant::now());
        let hovered = ui::click_at(&widgets, self.mouse);
        self.on_mic = matches!(hovered, Some(Click::Mic(_)));
        let mut painter = Painter::new(s);
        for (i, widget) in widgets.iter().enumerate() {
            painter.paint(draw, host, widget);
            if widget.click.is_some()
                && widget.click == hovered
                && ui::inside(widget.rect, self.mouse)
                && ui::lights(&widgets, i)
            {
                painter.fill(widget.rect, 0x30ff_ffff);
            }
        }
        // A press a cracked screen missed: it flickers.
        if let Some(at) = self.glitch {
            let glass = ui::screen_rect(ui::phone_rect(self.phone_size(), 1.0));
            for (rect, colour) in crack::glitch(glass, at.elapsed().as_secs_f32()) {
                painter.fill(rect, colour);
            }
        }
        painter.flush(draw);
    }

    /// The viewfinder, the flash, the arrows, the notifications and the
    /// call, over everything.
    pub fn draw_overlay(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost) {
        let [w, h] = draw.size();
        self.size = [w, h];
        // The phone's scale, known before it is first taken out: the phone in
        // the hand is laid out as it will show.
        self.scale = phone_scale(host);
        self.here = here(host);
        let now = Instant::now();
        if let Some(camera) = &self.camera
            && !camera.shooting
        {
            viewfinder(draw, w, h, camera, self.photo_size());
        }
        if let Some(flash) = self.flash {
            let t = (now - flash).as_secs_f32() / FLASH.as_secs_f32();
            if t < 1.0 {
                let alpha = ((1.0 - t) * 220.0) as u32;
                draw.fill([0.0, 0.0, w, h], (alpha << 24) | 0x00ff_ffff);
            } else {
                self.flash = None;
            }
        }
        if self.camera.is_some() {
            return;
        }
        if let Some(recording) = &self.recording {
            draw_recording(draw, w, h, recording, self.videos.get(&ui::SELF));
            return;
        }
        // The phone in the hand on « Localiser » shows them on its compass:
        // the arrows are for the other times.
        let compass = self.phone_held
            && host.camera_type() == CameraType::FirstPerson
            && self.page == Some(Page::Locate);
        if !compass {
            self.draw_arrows(draw, w);
        }
        // The call's video, at the top right, while the phone is away.
        if self.opened.is_none()
            && let Call::On { people, .. } = &self.call
            && let Some(peer) = people.iter().find(|p| self.videos.contains_key(&p.uuid))
            && let Some((size, _)) = self.videos.get(&peer.uuid)
        {
            let at = [w - 6.0 - 128.0, 6.0, 128.0, 72.0];
            rounded(draw, [at[0] - 2.0, at[1] - 2.0, 132.0, 76.0], 0xf01c_1e24);
            let name = ui::video_texture(peer.uuid);
            draw.fill(at, 0xff00_0000);
            draw.sprite(
                &name,
                [0.0, 0.0, size[0], size[1]],
                ui::letterbox(at, *size),
                None,
            );
            draw.text(&peer.name, [at[0] + 3.0, at[1] + 62.0], 0xffff_ffff, true);
        }

        // Bottom right, beside the phone when it is out.
        let right = match self.opened {
            Some(_) => ui::phone_rect(self.phone_size(), 1.0)[0] * self.scale() - 6.0,
            None => w - 6.0,
        };
        // Above the hotbar when the cards would reach it.
        let clear = right - POPUP_WIDTH >= w / 2.0 + 100.0;
        let bottom = if clear { h - 6.0 } else { h - 30.0 };
        let bottom = self.draw_call(draw, host, right, bottom);
        self.popups
            .retain(|p| now - p.since < POPUP + Duration::from_secs_f32(POPUP_SLIDE));
        let mut rise = h - bottom;
        let count = self.popups.len();
        for i in (0..count).rev() {
            let popup = &mut self.popups[i];
            let height = if popup.photo != 0 { 34.0 } else { 28.0 };
            // Glide up towards its place as newer ones come below.
            let target = rise;
            let at = popup.rise.map_or(target, |r| r + (target - r) * 0.25);
            popup.rise = Some(at);
            let age = (now - popup.since).as_secs_f32();
            let slide = (age / POPUP_SLIDE)
                .min((POPUP.as_secs_f32() + POPUP_SLIDE - age) / POPUP_SLIDE)
                .clamp(0.0, 1.0);
            let shown = 1.0 - (1.0 - slide).powi(3);
            let x = (right - POPUP_WIDTH + (1.0 - shown) * (w - right + POPUP_WIDTH + 4.0)).floor();
            let card = [x, (h - at - height).floor(), POPUP_WIDTH, height];
            let thumb = (popup.photo != 0)
                .then(|| self.thumb_sizes.get(&popup.photo))
                .flatten()
                .map(|&size| (ui::thumb_texture(popup.photo), size));
            let popup = &self.popups[i];
            card_with(draw, host, card, popup, thumb);
            rise += height + 4.0;
        }
    }

    /// The ringing call, or the call going, as a card or a green pill at
    /// `bottom`, against `right`. Where the next thing up goes.
    fn draw_call(
        &self,
        draw: &mut dyn DrawContext,
        host: &dyn ClientHost,
        right: f32,
        bottom: f32,
    ) -> f32 {
        match &self.call {
            Call::Idle => bottom,
            Call::Ringing { name, others, .. } => {
                let text = match (self.opened, others.is_empty()) {
                    (Some(_), true) => "Appel entrant".to_owned(),
                    (Some(_), false) => format!("avec {}", others.join(", ")),
                    (None, _) => format!("{} : voir l'appel", self.open_key.label),
                };
                // The tile beats like a ringing phone.
                let green = if pulse() > 0.0 {
                    0xff43_a047
                } else {
                    0xff2e_7d32
                };
                let popup = Popup {
                    title: format!("{name} t'appelle"),
                    text,
                    icon: "minecraft:bell",
                    colour: green,
                    photo: 0,
                    since: Instant::now(),
                    rise: None,
                };
                let card = [right - POPUP_WIDTH, bottom - 28.0, POPUP_WIDTH, 28.0];
                card_with(draw, host, card, &popup, None);
                bottom - 32.0
            }
            Call::On { people, secs } => {
                let time = match secs {
                    Some(_) => ui::duration(self.call_secs()),
                    None => "Appel...".to_owned(),
                };
                let names: Vec<&str> = people.iter().map(|p| p.name.as_str()).collect();
                let mut line = format!("{time} · {}", names.join(", "));
                let room = POPUP_WIDTH * 1.4;
                while draw.text_width(&line) > room && line.chars().count() > 4 {
                    line.pop();
                    line.pop();
                    line.push('…');
                }
                let width = (draw.text_width(&line) + 22.0).floor();
                let pill = [right - width, bottom - 15.0, width, 15.0];
                rounded(draw, pill, 0xf02e_7d32);
                // A round white dot, dimmer every other half second.
                let dot = if pulse() > 0.0 || secs.is_some() {
                    0xffff_ffff
                } else {
                    0xffa5_d6a7
                };
                draw.fill([pill[0] + 7.0, pill[1] + 4.0, 3.0, 7.0], dot);
                draw.fill([pill[0] + 6.0, pill[1] + 5.0, 5.0, 5.0], dot);
                draw.fill([pill[0] + 5.0, pill[1] + 6.0, 7.0, 3.0], dot);
                draw.text(&line, [pill[0] + 16.0, pill[1] + 4.0], 0xffff_ffff, false);
                bottom - 19.0
            }
        }
    }

    /// An arrow at the top of the screen towards each player the player
    /// sees, with how far they are.
    fn draw_arrows(&self, draw: &mut dyn DrawContext, w: f32) {
        for (i, spot) in self.locate.seeing.iter().take(ARROWS).enumerate() {
            let line = ui::distance_line(self.here.as_ref(), spot);
            let bearing = self.here.as_ref().and_then(|h| ui::bearing(h, spot));
            let turn = bearing.map(|(_, t)| t);
            let beside = bearing.is_some_and(|(blocks, _)| blocks < ui::BESIDE);
            let width = (draw.text_width(&line) + 30.0).floor();
            let pill = [
                ((w - width) / 2.0).floor(),
                4.0 + 20.0 * i as f32,
                width,
                17.0,
            ];
            rounded(draw, pill, 0xb010_1216);
            let centre = [pill[0] + 11.0, pill[1] + 8.5];
            match turn {
                // Right there: a dot, as an arrow would spin.
                Some(_) if beside => {
                    draw.fill([centre[0] - 2.0, centre[1] - 3.0, 4.0, 6.0], 0xffff_d54f);
                    draw.fill([centre[0] - 3.0, centre[1] - 2.0, 6.0, 4.0], 0xffff_d54f);
                }
                Some(degrees) => {
                    arrow(draw, centre, 8.5, degrees, 0xff00_0000);
                    arrow(draw, centre, 7.0, degrees, 0xffff_d54f);
                }
                None => draw.text("!", [centre[0] - 1.0, pill[1] + 5.0], 0xffff_b74d, true),
            }
            let colour = if turn.is_some() {
                0xffff_ffff
            } else {
                0xffff_b74d
            };
            draw.text(&line, [pill[0] + 24.0, pill[1] + 5.0], colour, true);
        }
    }
}

/// A notification card: a rounded dark card, the app's tile and icon, who
/// it's from, a line of text, and the photo's thumbnail when there is one.
fn card_with(
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    card: ui::Rect,
    popup: &Popup,
    thumb: Option<(String, [f32; 2])>,
) {
    let [x, y, w, h] = card;
    rounded(draw, card, 0xf01c_1e24);
    draw.fill([x + 2.0, y, w - 4.0, 1.0], 0x30ff_ffff);
    let tile = [x + 5.0, y + (h - 20.0) / 2.0, 20.0, 20.0];
    rounded(draw, tile, popup.colour);
    icon(draw, host, popup.icon, [tile[0] + 2.0, tile[1] + 2.0]);
    let mut room = w - 36.0;
    if let Some((name, size)) = thumb {
        let at = ui::letterbox([x + w - 52.0, y + 3.0, 48.0, h - 6.0], size);
        draw.sprite(&name, [0.0, 0.0, size[0], size[1]], at, None);
        room -= 52.0;
    }
    let top = y + (h - 19.0) / 2.0;
    draw.text(
        &fit(draw, &popup.title, room),
        [x + 30.0, top],
        0xffff_ffff,
        false,
    );
    let text = fit(draw, &popup.text, room);
    draw.text(&text, [x + 30.0, top + 11.0], 0xffb8_bcc8, false);
}

/// `text`, cut with an ellipsis to `width` GUI pixels.
fn fit(draw: &dyn DrawContext, text: &str, width: f32) -> String {
    if draw.text_width(text) <= width {
        return text.to_owned();
    }
    let mut short: String = text.to_owned();
    while !short.is_empty() && draw.text_width(&format!("{short}…")) > width {
        short.pop();
    }
    format!("{}…", short.trim_end())
}

/// A rectangle with its corners rounded by two pixels, each pixel drawn
/// once so a see-through colour stays even.
fn rounded(draw: &mut dyn DrawContext, rect: ui::Rect, colour: u32) {
    let [x, y, w, h] = rect;
    draw.fill([x + 2.0, y, w - 4.0, 1.0], colour);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, 1.0], colour);
    draw.fill([x, y + 2.0, w, h - 4.0], colour);
    draw.fill([x + 1.0, y + h - 2.0, w - 2.0, 1.0], colour);
    draw.fill([x + 2.0, y + h - 1.0, w - 4.0, 1.0], colour);
}

/// An arrowhead of radius `size` round `centre`, turned `degrees`
/// clockwise from up.
fn arrow(draw: &mut dyn DrawContext, centre: [f32; 2], size: f32, degrees: f32, colour: u32) {
    draw.quad(screen::arrow(centre, size, degrees), colour);
}

/// The phone draws at about three quarters of the game's GUI scale,
/// rounded so that its pixels stay whole on screen.
fn phone_scale(host: &dyn ClientHost) -> f32 {
    let gui = host.gui_scale().unwrap_or(2).max(1) as f32;
    (gui * 0.75).round().max(1.0) / gui
}

/// Where the player is and looks.
fn here(host: &dyn ClientHost) -> Option<Here> {
    let player = host.local_player()?;
    let entity = player.entity();
    Some(Here {
        dimension: player.dimension(host)?.to_string(),
        pos: entity.position(host)?,
        yaw: entity.rotation(host)?[0],
    })
}

/// The key that takes the phone out: its name as the game knows it, and
/// as the phone says it (`P`).
#[derive(Clone, Debug, PartialEq)]
pub struct OpenKey {
    pub key: String,
    pub label: String,
}

impl Default for OpenKey {
    fn default() -> Self {
        OpenKey {
            key: OPEN_DEFAULT.into(),
            label: key_label(OPEN_DEFAULT),
        }
    }
}

/// `key.keyboard.p` as `P`, `key.keyboard.left.shift` as `LEFT SHIFT`.
pub fn key_label(key: &str) -> String {
    let name = key
        .strip_prefix("key.keyboard.")
        .or_else(|| key.strip_prefix("key."))
        .unwrap_or(key);
    name.replace('.', " ").to_uppercase()
}

fn open_key(host: &dyn ClientHost) -> OpenKey {
    let binds = host.all_keybinds();
    let mine = binds.iter().find(|b| b.owner == ID && b.id == OPEN_KEY);
    match mine {
        Some(bind) => OpenKey {
            key: bind.key.clone(),
            label: key_label(&bind.key),
        },
        None => OpenKey::default(),
    }
}

/// Goes from 1 to -1 and back every [`RING_EVERY`].
fn pulse() -> f32 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let phase = now.as_millis() % RING_EVERY.as_millis();
    (phase as f32 / RING_EVERY.as_millis() as f32 * std::f32::consts::TAU).cos()
}

/// A link rather than words to look for.
fn is_link(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("http://") || text.starts_with("https://") || text.starts_with("www.")
}

fn viewfinder(draw: &mut dyn DrawContext, w: f32, h: f32, camera: &Camera, photo: [u32; 2]) {
    let white = 0xd0ff_ffff;
    // What the photo keeps: the rest of the screen is dimmed.
    let (half_w, half_h) = lens::crop([f64::from(w), f64::from(h)], photo);
    let (cw, ch) = ((half_w * 2.0) as f32, (half_h * 2.0) as f32);
    let (left, top) = (((w - cw) / 2.0).floor(), ((h - ch) / 2.0).floor());
    let dim = 0xa000_0000;
    draw.fill([0.0, 0.0, w, top], dim);
    draw.fill([0.0, top + ch, w, h - top - ch], dim);
    draw.fill([0.0, top, left, ch], dim);
    draw.fill([left + cw, top, w - left - cw, ch], dim);
    let (mx, my) = (left + (cw * 0.06).floor(), top + (ch * 0.06).floor());
    let (right, bottom) = (
        left + cw - (cw * 0.06).floor(),
        top + ch - (ch * 0.06).floor(),
    );
    let arm = 14.0;
    for (x, y, dx, dy) in [
        (mx, my, 1.0, 1.0),
        (right, my, -1.0, 1.0),
        (mx, bottom, 1.0, -1.0),
        (right, bottom, -1.0, -1.0),
    ] {
        let horizontal = if dx > 0.0 { x } else { x - arm };
        let vertical = if dy > 0.0 { y } else { y - arm };
        draw.fill(
            [horizontal, if dy > 0.0 { y } else { y - 1.0 }, arm, 1.0],
            white,
        );
        draw.fill(
            [if dx > 0.0 { x } else { x - 1.0 }, vertical, 1.0, arm],
            white,
        );
    }
    if !camera.selfie {
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        draw.fill([cx - 6.0, cy, 4.0, 1.0], white);
        draw.fill([cx + 3.0, cy, 4.0, 1.0], white);
        draw.fill([cx, cy - 6.0, 1.0, 4.0], white);
        draw.fill([cx, cy + 3.0, 1.0, 4.0], white);
    }
    draw.fill([mx + 4.0, my + 4.0, 5.0, 5.0], 0xffe5_3935);
    let mode = if camera.selfie {
        format!(
            "SELFIE   grand angle {} %",
            (camera.fisheye * 100.0).round()
        )
    } else {
        format!("PHOTO   x{:.1}", camera.zoom)
    };
    draw.text(&mode, [mx + 12.0, my + 3.0], white, true);
    let wheel = if camera.selfie { "grand angle" } else { "zoom" };
    let format = if photo[0] < photo[1] {
        "3:4   O : paysage   G : carré"
    } else if photo[0] > photo[1] {
        "4:3   O : portrait   G : carré"
    } else {
        "1:1   G : 4:3"
    };
    let hints = [
        format!("Clic gauche : photo   Molette : {wheel}   R : selfie"),
        format!("{format}   Clic droit : galerie"),
    ];
    for (i, hint) in hints.iter().enumerate() {
        let width = draw.text_width(hint);
        let y = (h - 24.0 + 11.0 * i as f32).min(bottom + 6.0 + 11.0 * i as f32);
        draw.text(hint, [((w - width) / 2.0).floor(), y], white, true);
    }
}

/// Draws the phone's widgets at its own scale: fills and text go to the
/// game in batches, scaled whole; pictures, icons and clips are drawn where
/// the scale puts them.
struct Painter {
    scale: f32,
    batch: Vec<GuiDraw>,
}

impl Painter {
    fn new(scale: f32) -> Painter {
        Painter {
            scale,
            batch: Vec::new(),
        }
    }

    fn at(&self, rect: ui::Rect) -> ui::Rect {
        rect.map(|v| v * self.scale)
    }

    fn fill(&mut self, rect: ui::Rect, colour: u32) {
        let [x, y, w, h] = rect.map(|v| v.round() as i32);
        self.batch.push(GuiDraw::Fill {
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
            color: colour,
        });
    }

    fn flush(&mut self, draw: &mut dyn DrawContext) {
        if self.batch.is_empty() {
            return;
        }
        let mut draws = vec![GuiDraw::Push(vec![PoseOp::Scale(self.scale, self.scale)])];
        draws.append(&mut self.batch);
        draws.push(GuiDraw::Pop);
        if let Err(e) = draw.gui_paint(&draws) {
            log::warn!("smartphone: drawing the phone: {e:?}");
        }
    }

    fn paint(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost, widget: &Widget) {
        let rect = widget.rect;
        match &widget.paint {
            Paint::Fill(0) => {}
            Paint::Fill(colour) => self.fill(rect, *colour),
            Paint::Gradient(top, bottom) => {
                let [x, y, w, h] = rect.map(|v| v.round() as i32);
                self.batch.push(GuiDraw::FillGradient {
                    x0: x,
                    y0: y,
                    x1: x + w,
                    y1: y + h,
                    top: *top,
                    bottom: *bottom,
                });
            }
            Paint::Text {
                text,
                color,
                centred,
            } => {
                let width = draw.text_width(text);
                let x = if *centred {
                    rect[0] + ((rect[2] - width) / 2.0).floor()
                } else {
                    rect[0]
                };
                let y = if *centred {
                    rect[1] + ((rect[3] - 8.0) / 2.0).floor()
                } else {
                    rect[1]
                };
                self.batch.push(GuiDraw::Text {
                    text: Text::literal(text),
                    x: x.round() as i32,
                    y: y.round() as i32,
                    color: *color,
                    shadow: true,
                });
            }
            Paint::Sprite { name, size } => {
                self.flush(draw);
                draw.sprite(name, [0.0, 0.0, size[0], size[1]], self.at(rect), None);
            }
            Paint::Item(item) => {
                self.flush(draw);
                let [x, y, _, _] = self.at(rect);
                if let Some(key) = server::item(host, item) {
                    draw.item(key, [x, y], 16.0 * self.scale);
                }
            }
            Paint::Stack { item, damage } => {
                self.flush(draw);
                let [x, y, _, _] = self.at(rect);
                let stack = server::item(host, item).and_then(|key| {
                    let mut stack = ItemStack::new(key, 1)?;
                    stack.set_damage(*damage);
                    Some(stack)
                });
                if let Some(stack) = stack {
                    draw.item_stack(&stack, [x, y], 16.0 * self.scale);
                }
            }
            Paint::Arrow { degrees, colour } => {
                self.flush(draw);
                let rect = self.at(rect);
                let centre = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
                let size = rect[2].min(rect[3]) / 2.0;
                arrow(draw, centre, size, *degrees, 0xff00_0000);
                arrow(draw, centre, size - 1.5, *degrees, *colour);
            }
            Paint::Ring(colour) | Paint::Disc(colour) => {
                self.flush(draw);
                let [x, y, w, h] = self.at(rect);
                let centre = [x + w / 2.0, y + h / 2.0];
                let outer = w.min(h) / 2.0;
                let inner = match &widget.paint {
                    Paint::Ring(_) => outer - 2.0 * self.scale,
                    _ => 0.0,
                };
                for piece in screen::ring(centre, inner, outer) {
                    draw.quad(piece, *colour);
                }
            }
            Paint::Caret { before } => {
                let x = rect[0] + draw.text_width(before);
                self.fill([x, rect[1] - 1.0, 1.0, rect[3] + 1.0], 0xffff_ffff);
            }
            Paint::Clip => {
                self.flush(draw);
                let _ = draw.push_clip(self.at(rect));
            }
            Paint::Unclip => {
                self.flush(draw);
                let _ = draw.pop_clip();
            }
        }
    }
}

/// Over the game while a video message is recorded: what the camera
/// films, how long, and the keys.
fn draw_recording(
    draw: &mut dyn DrawContext,
    w: f32,
    h: f32,
    recording: &Recording,
    preview: Option<&([f32; 2], Instant)>,
) {
    let secs = recording.since.elapsed().as_secs();
    let line = format!(
        "REC {}  /  {}",
        ui::duration(secs as u32),
        ui::duration(movie::MAX_SECONDS)
    );
    let width = (draw.text_width(&line) + 22.0).floor();
    let pill = [((w - width) / 2.0).floor(), 6.0, width, 15.0];
    rounded(draw, pill, 0xd01c_1e24);
    if pulse() > 0.0 {
        draw.fill([pill[0] + 6.0, pill[1] + 4.0, 7.0, 7.0], 0xffe5_3935);
    }
    draw.text(&line, [pill[0] + 17.0, pill[1] + 4.0], 0xffff_ffff, true);
    if let Some((size, _)) = preview {
        let at = [w - 6.0 - 160.0, 6.0, 160.0, 90.0];
        rounded(draw, [at[0] - 2.0, at[1] - 2.0, 164.0, 94.0], 0xffe5_3935);
        let name = ui::video_texture(ui::SELF);
        draw.fill(at, 0xff00_0000);
        draw.sprite(
            &name,
            [0.0, 0.0, size[0], size[1]],
            ui::letterbox(at, *size),
            None,
        );
    }
    let lens = match recording.lens {
        Lens::Face => "R : filmer ce que je vois",
        _ => "R : me filmer",
    };
    let hint = format!("Clic gauche : envoyer   Clic droit : annuler   {lens}   O : tourner");
    let width = draw.text_width(&hint);
    draw.text(
        &hint,
        [((w - width) / 2.0).floor(), h - 70.0],
        0xffff_ffff,
        true,
    );
}

/// Where the phone's camera is and looks: at the player's eyes, or in
/// front of their face and turned to it.
fn aim(
    host: &dyn ClientHost,
    face: bool,
    left: bool,
    selfie_aim: Option<[f32; 2]>,
    size: [u32; 2],
) -> Option<Aim> {
    let player = host.local_player()?;
    let entity = player.entity();
    let [x, y, z] = entity.position(host)?;
    let [yaw, pitch] = match selfie_aim {
        Some(aim) if face => aim,
        _ => entity.rotation(host)?,
    };
    let eye = [x, y + EYE_HEIGHT, z];
    let (camera, yaw, pitch) = if face {
        let body_yaw = entity.body_yaw(host).unwrap_or(yaw);
        let shot = capture::selfie(eye, yaw, pitch, body_yaw, left);
        (shot.at, shot.yaw, shot.pitch)
    } else {
        (eye, yaw, pitch)
    };
    Some(Aim {
        camera,
        yaw,
        pitch,
        fov: CAMERA_FOV,
        size,
    })
}

/// Draws a vanilla item's icon by its id.
fn icon(draw: &mut dyn DrawContext, host: &dyn ClientHost, item: &str, at: [f32; 2]) {
    if let Some(key) = server::item(host, item) {
        draw.item(key, at, 16.0);
    }
}

fn holds_phone(host: &dyn ClientHost, hand: Hand) -> bool {
    host.local_player().is_some_and(|player| {
        LivingRef::new(player.entity())
            .hand_item(host, hand)
            .is_some_and(|stack| server::is_phone(host, &stack))
    })
}

/// The phone this player uses has its screen cracked: the one in a hand
/// (the main one first), or, in the pockets, when none of them is intact.
fn phone_cracked(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else {
        return false;
    };
    let living = LivingRef::new(player.entity());
    for hand in [Hand::Main, Hand::Off] {
        if let Some(stack) = living.hand_item(host, hand)
            && server::is_phone(host, &stack)
        {
            return server::is_cracked(host, &stack);
        }
    }
    let items = player.inventory(host).unwrap_or_default();
    let mut phones = items
        .iter()
        .filter(|s| server::is_phone(host, s))
        .peekable();
    phones.peek().is_some() && phones.all(|s| server::is_cracked(host, s))
}

fn carries_phone(host: &dyn ClientHost) -> bool {
    let in_inventory = host
        .local_player()
        .and_then(|player| player.inventory(host))
        .is_some_and(|items| items.iter().any(|s| server::is_phone(host, s)));
    // The main inventory leaves the off hand out.
    in_inventory || holds_phone(host, Hand::Off)
}

fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) -> Result<(), PayloadSendError> {
    host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes))
        .map(drop)
}

fn action_bar(host: &mut dyn ClientHost, line: &str) {
    let _ = host.show_action_bar(Text::literal(line));
}

/// Creates or updates a texture. False when the game refused it.
fn upload_texture(host: &mut dyn ClientHost, name: &str, picture: &Image, exists: bool) -> bool {
    let Ok(id) = Identifier::parse(name) else {
        return false;
    };
    let result = if exists {
        host.update_dynamic_texture(&id, picture.width, picture.height, &picture.rgba)
    } else {
        host.create_dynamic_texture(&id, picture.width, picture.height, &picture.rgba)
    };
    match result {
        Ok(()) => {
            screen::keep(name, picture);
            true
        }
        Err(e) => {
            if seldom(name) {
                log::warn!(
                    "smartphone: texture {name} ({} x {}): {e:?}",
                    picture.width,
                    picture.height
                );
            }
            false
        }
    }
}

/// True at most once in 10 seconds for each `what`: for what would be
/// written in the log on each frame.
fn seldom(what: &str) -> bool {
    static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let last = last.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    if last
        .get(what)
        .is_some_and(|t| now - *t < Duration::from_secs(10))
    {
        return false;
    }
    last.insert(what.to_owned(), now);
    true
}

fn free(host: &mut dyn ClientHost, name: &str) {
    screen::forget(name);
    if let Ok(id) = Identifier::parse(name) {
        let _ = host.free_dynamic_texture(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Line;

    const BOB: u128 = 7;

    fn texts(widgets: &[Widget]) -> Vec<String> {
        widgets
            .iter()
            .filter_map(|w| match &w.paint {
                Paint::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// A photo opened from a conversation, as its receiver sees it.
    fn viewing(id: u32) -> Client {
        Client {
            page: Some(Page::Picture { id, chat: BOB }),
            opened: Some(Instant::now()),
            size: [960.0, 540.0],
            scale: 1.0,
            ..Client::default()
        }
    }

    #[test]
    fn a_photo_that_does_not_come_is_asked_again_then_given_up() {
        let mut client = viewing(4);
        let wanted = client.wanted();
        client.ask_photos(&wanted);
        assert_eq!(client.asks.pop_front(), Some(Ask::Photo(4)));
        // Asked again while it doesn't come, three times in all.
        for tries in 2..=PHOTO_TRIES {
            client.asked.get_mut(&4).unwrap().0 -= PHOTO_WAIT;
            client.late_photos();
            assert_eq!(client.asks.pop_front(), Some(Ask::Photo(4)));
            assert_eq!(client.asked[&4].1, tries);
        }
        client.asked.get_mut(&4).unwrap().0 -= PHOTO_WAIT;
        client.late_photos();
        assert!(client.asks.is_empty() && client.asked.is_empty());
        assert!(client.unloadable.contains_key(&4));
        // Not asked again for a while, and said so.
        client.ask_photos(&wanted);
        assert!(client.asks.is_empty());
        let shown = texts(&client.widgets(Instant::now()));
        assert!(
            shown.iter().any(|t| t == "Impossible de charger la photo"),
            "{shown:?}"
        );
    }

    #[test]
    fn a_photo_the_server_has_not_is_not_waited_for() {
        let mut client = viewing(4);
        let wanted = client.wanted();
        client.ask_photos(&wanted);
        client.photo_received(4, &[]);
        assert!(client.asked.is_empty() && client.unloadable.contains_key(&4));
        let shown = texts(&client.widgets(Instant::now()));
        assert!(shown.iter().any(|t| t == "Impossible de charger la photo"));
        // It comes after all: it shows.
        client.photo_received(4, &[1, 2, 3]);
        assert!(client.files.contains_key(&4) && client.unloadable.is_empty());
    }

    /// The game's room for a mod's textures, as Horizon packs it: a square
    /// of 1056 texels cut in rectangles, each image taking the smallest
    /// free one it fits with a texel more each way, cut across at its
    /// height, then along at its width. A freed one joins its free
    /// neighbour back.
    #[derive(Default)]
    struct Atlas(Vec<Room>);

    struct Room {
        at: [u32; 2],
        size: [u32; 2],
        parent: Option<usize>,
        cut: Option<[usize; 2]>,
        free: bool,
    }

    impl Atlas {
        fn take(&mut self, size: [u32; 2]) -> Option<usize> {
            if self.0.is_empty() {
                self.room([0, 0], [1056, 1056], None);
            }
            let [w, h] = size.map(|s| s + 1);
            let (mut i, room) = self
                .0
                .iter()
                .enumerate()
                .filter(|(_, r)| r.free && r.cut.is_none() && r.size[0] >= w && r.size[1] >= h)
                .min_by_key(|(_, r)| (r.size[0] * r.size[1], r.at[1], r.at[0]))?;
            let ([x, y], [width, height]) = (room.at, room.size);
            if height > h {
                i = self.cut(i, [[x, y], [width, h]], [[x, y + h], [width, height - h]]);
            }
            if width > w {
                i = self.cut(i, [[x, y], [w, h]], [[x + w, y], [width - w, h]]);
            }
            self.0[i].free = false;
            Some(i)
        }

        fn room(&mut self, at: [u32; 2], size: [u32; 2], parent: Option<usize>) -> usize {
            self.0.push(Room {
                at,
                size,
                parent,
                cut: None,
                free: true,
            });
            self.0.len() - 1
        }

        fn cut(
            &mut self,
            i: usize,
            [a, a_size]: [[u32; 2]; 2],
            [b, b_size]: [[u32; 2]; 2],
        ) -> usize {
            let first = self.room(a, a_size, Some(i));
            let second = self.room(b, b_size, Some(i));
            self.0[i].cut = Some([first, second]);
            first
        }

        fn give_back(&mut self, mut i: usize) {
            self.0[i].free = true;
            while let Some(parent) = self.0[i].parent {
                let [a, b] = self.0[parent].cut.unwrap();
                let free = |n: usize| self.0[n].free && self.0[n].cut.is_none();
                if !free(a) || !free(b) {
                    break;
                }
                self.0[a].free = false;
                self.0[b].free = false;
                self.0[parent].cut = None;
                i = parent;
            }
        }
    }

    #[test]
    fn the_big_photo_keeps_its_room_among_thumbnails() {
        // As a player saw it: the screen in the hand, then thumbnails, and a
        // photo opened made a texture of its own at last: no room was left
        // as tall as it, though more than enough room in all.
        let mut atlas = Atlas::default();
        atlas.take([4, 4]);
        atlas.take([206, 453]);
        for _ in 0..40 {
            atlas.take([112, 84]);
        }
        assert_eq!(atlas.take([384, 512]), None);
        // Made first, as the phone now does, it stays whatever comes and
        // goes around it, and each photo goes in it.
        let mut atlas = Atlas::default();
        atlas.take([4, 4]);
        atlas.take([SHOWN, SHOWN]).unwrap();
        atlas.take([206, 453]).unwrap();
        let mut thumbs = VecDeque::new();
        for i in 0..400 {
            let size = if i % 3 == 0 { [84, 112] } else { [112, 84] };
            if let Some(t) = atlas.take(size) {
                thumbs.push_back(t);
            }
            if thumbs.len() > THUMBS {
                atlas.give_back(thumbs.pop_front().unwrap());
            }
        }
    }

    #[test]
    fn the_others_are_told_what_the_phone_shows_when_it_changes() {
        let mut client = Client {
            phone_held: true,
            page: Some(Page::Chat(BOB)),
            ..Client::default()
        };
        client.send_glance();
        let Some(Ask::Screen(glance)) = client.asks.pop_front() else {
            panic!("nothing said");
        };
        assert_eq!(
            (glance.app, glance.title.as_str()),
            (Glance::PRIVATE, "Messages")
        );
        client.send_glance();
        assert!(client.asks.is_empty(), "the same: nothing again");
        client.page = Some(Page::Home);
        client.send_glance();
        assert!(matches!(client.asks.pop_front(), Some(Ask::Screen(g)) if g.app == Glance::HOME));
        // Put away: the server forgets it.
        client.phone_held = false;
        client.send_glance();
        assert!(matches!(client.asks.pop_front(), Some(Ask::Screen(g)) if g.app == Glance::LOCKED));
        client.send_glance();
        assert!(client.asks.is_empty());
    }

    #[test]
    fn photos_wait_their_turn_and_frees_slots_for_the_next() {
        let mut client = Client::default();
        let wanted: Vec<u32> = (1..=8).collect();
        client.ask_photos(&wanted);
        assert_eq!(client.asked.len(), IN_FLIGHT);
        // Given up on, they leave room for the others.
        for _ in 0..PHOTO_TRIES {
            for (at, _) in client.asked.values_mut() {
                *at -= PHOTO_WAIT;
            }
            client.late_photos();
        }
        client.asks.clear();
        client.ask_photos(&wanted);
        assert_eq!(client.asks.len(), 2, "{:?}", client.asks);
    }

    /// The map open, the player at block 10, -20 looking south.
    fn on_map() -> Client {
        let mut client = Client {
            page: Some(Page::Map),
            opened: Instant::now().checked_sub(SLIDE),
            here: Some(Here {
                dimension: "minecraft:overworld".into(),
                pos: [10.5, 64.0, -19.5],
                yaw: 0.0,
            }),
            ..viewing(0)
        };
        client.chart.signal = Signal::On;
        client.points_received(Points {
            world: 1,
            points: vec![
                point(3, "La buvette", "minecraft:overworld", [40, -20]),
                point(4, "Enfer", "minecraft:the_nether", [0, 0]),
            ],
        });
        client
    }

    fn point(id: u32, name: &str, dimension: &str, at: [i32; 2]) -> Point {
        let place = Place {
            name: name.into(),
            colour: 2,
            dimension: dimension.into(),
            at,
        };
        Point { id, place }
    }

    fn at_of(client: &Client, click: Click) -> [f32; 2] {
        let widgets = client.widgets(Instant::now());
        let place = widgets.iter().find(|w| w.click == Some(click));
        let [x, y, w, h] = place.unwrap_or_else(|| panic!("no {click:?}")).rect;
        [x + w / 2.0, y + h / 2.0]
    }

    fn shown(client: &Client) -> Vec<String> {
        texts(&client.widgets(Instant::now()))
    }

    #[test]
    fn the_map_moves_with_the_mouse_until_followed_again() {
        let mut client = on_map();
        let start = client.look().centre;
        assert_eq!(start, [10.5, -19.5]);
        let [x, y] = at_of(&client, Click::Land);
        let at = [x - 30.0, y + 20.0];
        client.clicked(at, 0);
        assert!(client.look.follow, "only held");
        assert!(client.dragged([at[0] + 12.0, at[1] - 5.0]));
        assert_eq!(client.look().centre, [start[0] - 12.0, start[1] + 5.0]);
        assert!(client.released(at, 0));
        assert!(!client.dragged(at));
        // The wheel over the map; the button brings back the player.
        client.mouse = at;
        let spot = client.look().spot(client.map_area(), at);
        client.scrolled(1.0);
        assert_eq!(client.look().spot(client.map_area(), at), spot);
        client.opened = None;
        assert_eq!(client.look().centre, start, "in the hand");
        client.opened = Some(Instant::now());
        assert_ne!(client.look().centre, start);
        client.act(Click::MapFollow);
        assert_eq!(client.look().centre, start);
    }

    #[test]
    fn a_right_click_puts_a_point_on_the_map() {
        let mut client = on_map();
        let [x, y] = at_of(&client, Click::Land);
        client.clicked([x - 30.0, y + 20.0], 1);
        assert_eq!(client.pin.at, [-20, 0]);
        "Le PMU".chars().for_each(|c| assert!(client.typed(c)));
        client.clicked(at_of(&client, Click::PointColour(5)), 0);
        client.typed('!');
        client.key("key.keyboard.enter");
        let wanted = Place {
            colour: 5,
            ..point(0, "Le PMU!", "minecraft:overworld", [-20, 0]).place
        };
        assert_eq!(client.asks.pop_back(), Some(Ask::AddPoint(wanted)));
        assert_eq!(client.page, Some(Page::Map));
        // Elsewhere, a right click goes back.
        client.clicked([1.0, 1.0], 1);
        assert_eq!(client.page, Some(Page::Home));
    }

    #[test]
    fn points_are_changed_shared_and_deleted() {
        let mut client = on_map();
        // Only those of this dimension are on the map.
        let clicks = |client: &Client| {
            let widgets = client.widgets(Instant::now());
            let points = widgets.iter().filter_map(|w| match w.click {
                Some(Click::Point(id)) => Some(id),
                _ => None,
            });
            points.collect::<Vec<u32>>()
        };
        assert_eq!(clicks(&client), [3]);
        client.act(Click::Points);
        assert_eq!(clicks(&client), [3, 4]);
        let lines = shown(&client);
        assert!(lines.iter().any(|l| l == "30 blocs"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "Nether"));

        client.act(Click::Point(3));
        assert!(!shown(&client).contains(&"Enregistrer".to_owned()));
        client.clicked(at_of(&client, Click::Field), 0);
        client.typed('s');
        client.act(Click::SavePoint);
        let edit = Ask::EditPoint {
            id: 3,
            name: "La buvettes".into(),
            colour: 2,
        };
        assert_eq!(client.asks.pop_back(), Some(edit));
        assert_eq!(client.page, Some(Page::Points { scroll: 0 }));

        client.act(Click::Point(3));
        client.act(Click::Pick(Pick::Point(3)));
        client.act(Click::Contact(GENERAL));
        assert_eq!(client.page, Some(Page::Chat(GENERAL)));
        assert!(
            client
                .asks
                .contains(&Ask::SharePoint { id: 3, to: GENERAL })
        );

        client.act(Click::Point(3));
        client.clicked(at_of(&client, Click::DeletePoint(3)), 0);
        assert!(!client.asks.contains(&Ask::RemovePoint(3)), "asked first");
        client.clicked(at_of(&client, Click::DeletePoint(3)), 0);
        assert_eq!(client.asks.pop_back(), Some(Ask::RemovePoint(3)));
    }

    #[test]
    fn a_point_sent_is_added_in_a_click() {
        let mut client = on_map();
        client.page = Some(Page::Chat(BOB));
        let fete = point(0, "La fête", "minecraft:overworld", [110, -20]).place;
        let line = |mine, place: &Place| Line {
            mine,
            point: Some(place.clone()),
            ..Line::default()
        };
        let mine = client.points[0].place.clone();
        client.thread_received(Thread {
            with: BOB,
            lines: vec![line(false, &fete), line(false, &mine), line(true, &fete)],
        });
        let lines = shown(&client);
        assert_eq!(lines.iter().filter(|l| *l == "La fête").count(), 2);
        assert!(lines.iter().any(|l| l == "100 blocs"));
        let offers = lines.iter().filter(|l| *l == "Ajouter à ma carte");
        assert_eq!(offers.count(), 1, "not one's own, nor one already there");
        client.clicked(at_of(&client, Click::AddPoint(0)), 0);
        assert_eq!(client.asks.pop_back(), Some(Ask::AddPoint(fete)));
    }

    #[test]
    fn the_nether_has_no_map() {
        let mut client = on_map();
        client.chart.signal = Signal::Lost;
        assert!(shown(&client).contains(&"Pas de réseau ici.".to_owned()));
        client.clicked([850.0, 300.0], 1);
        assert_eq!(client.page, Some(Page::Home));
    }

    #[test]
    fn a_photo_taken_from_a_conversation_goes_to_it() {
        let mut client = Client {
            page: Some(Page::Chat(BOB)),
            opened: Some(Instant::now()),
            ..Client::default()
        };
        client.act(Click::ChatPhoto);
        assert!(client.start_camera);
        assert_eq!(client.send_to, Some(BOB));
        // The camera took it, and it is on its way (as `screenshot` does).
        client.sending = Some((1, b"png".to_vec()));
        client.saved(Saved { shot: 1, id: 42 });
        let asks: Vec<Ask> = client.asks.drain(..).collect();
        assert_eq!(asks, [Ask::Send { photo: 42, to: BOB }, Ask::Thread(BOB)]);
        assert_eq!(client.page, Some(Page::Chat(BOB)));
        assert_eq!(client.send_to, None);
        // The next photo, from the camera app, stays in the gallery.
        client.sending = Some((2, b"png".to_vec()));
        client.saved(Saved { shot: 2, id: 43 });
        assert!(client.asks.iter().all(|a| !matches!(a, Ask::Send { .. })));
    }

    fn everyone(unread: u16) -> Directory {
        let person = Person {
            uuid: GENERAL,
            unread,
            ..Person::default()
        };
        Directory {
            number: 1,
            people: vec![person],
        }
    }

    #[test]
    fn what_is_said_to_everyone_is_fetched_once_on_screen() {
        let mut client = Client {
            page: Some(Page::Chat(GENERAL)),
            ..Client::default()
        };
        // The phone put away: a count, no sound, no banner.
        client.directory_received(everyone(2));
        assert!(client.asks.is_empty() && client.sounds.is_empty() && client.popups.is_empty());
        assert!(client.unread.load(Ordering::Relaxed));
        client.opened = Some(Instant::now());
        client.directory_received(everyone(2));
        assert_eq!(client.asks.pop_front(), Some(Ask::Thread(GENERAL)));
        client.directory_received(everyone(0));
        assert!(client.asks.is_empty());
    }

    #[test]
    fn a_conversation_scrolled_up_stays_where_it_is() {
        let thread = |said: &[(&str, bool)]| Thread {
            with: GENERAL,
            lines: said
                .iter()
                .map(|&(text, mine)| proto::Line {
                    text: text.into(),
                    mine,
                    ..proto::Line::default()
                })
                .collect(),
        };
        let mut client = Client {
            page: Some(Page::Chat(GENERAL)),
            opened: Some(Instant::now()),
            size: [480.0, 270.0],
            ..Client::default()
        };
        client.thread_received(thread(&[("a", false), ("b", false), ("c", false)]));
        for _ in 0..5 {
            client.scrolled(1.0);
        }
        assert_eq!(client.older, 2, "the oldest one still shows");
        client.scrolled(-1.0);
        client.thread_received(thread(&[("b", false), ("c", false), ("d", false)]));
        assert_eq!(client.older, 2, "b is still the last shown");
        // The player's own message shows.
        client.thread_received(thread(&[("c", false), ("d", false), ("e", true)]));
        assert_eq!(client.older, 0);
    }

    #[test]
    fn a_voice_message_goes_only_once_held_long_enough() {
        let mut client = Client {
            page: Some(Page::Chat(BOB)),
            opened: Some(Instant::now()),
            ..Client::default()
        };
        client.act(Click::Mic(BOB));
        client.act(Click::Mic(BOB));
        // Let go at once: a click, nothing goes.
        client.stop_speaking(true);
        client.speaking = None;
        client.act(Click::Mic(BOB));
        client.speaking.as_mut().unwrap().since -= Duration::from_secs(2);
        // The end of the one before doesn't stop this one.
        client.memo_level(MemoLevel::STOPPED);
        client.memo_level(MemoLevel {
            recording: true,
            level: 90,
        });
        assert_eq!(client.speaking.as_ref().unwrap().levels, [90]);
        client.stop_speaking(true);
        let asks: Vec<Ask> = client.asks.drain(..).collect();
        assert_eq!(
            asks,
            [
                Ask::MemoStart(BOB),
                Ask::MemoStop(false),
                Ask::MemoStart(BOB),
                Ask::MemoStop(true)
            ]
        );
    }

    #[test]
    fn a_voice_message_pauses_where_it_is() {
        let mut client = Client::default();
        client.play_memo(5);
        assert!(client.listening.as_ref().unwrap().since.is_some());
        let listening = client.listening.as_mut().unwrap();
        listening.from = 48_000;
        client.play_memo(5);
        let listening = client.listening.as_ref().unwrap();
        assert!(listening.since.is_none());
        assert_eq!(listening.at(), 48_000);
        // Another one starts from its beginning.
        client.play_memo(6);
        let listening = client.listening.as_ref().unwrap();
        assert_eq!((listening.memo, listening.from), (6, 0));
    }

    #[test]
    fn a_field_writes_only_once_clicked_and_keeps_its_text() {
        let mut client = Client {
            page: Some(Page::Chat(BOB)),
            opened: Some(Instant::now()),
            ..Client::default()
        };
        // Not clicked: typing writes nowhere.
        assert!(!client.typed('a'));
        client.act(Click::Field);
        for c in "salut".chars() {
            assert!(client.typed(c));
        }
        client.key("key.keyboard.left");
        client.key("key.keyboard.backspace");
        assert_eq!(client.message.text(), "salt");
        // Escape lets it go, and the text stays; clicking it again adds to it.
        assert!(client.key("key.keyboard.escape"));
        assert!(!client.message.active);
        client.act(Click::Field);
        client.typed('!');
        assert_eq!(client.message.text(), "salt!");
        client.key("key.keyboard.enter");
        assert_eq!(
            client.asks.pop_front(),
            Some(Ask::Text {
                to: BOB,
                text: "salt!".into()
            })
        );
        assert!(client.message.is_empty());
        // Another page: the field lets go.
        client.act(Click::Field);
        client.act(Click::Home);
        assert!(!client.message.active);
    }

    #[test]
    fn a_photo_goes_with_its_caption() {
        let grey = Image {
            width: 360,
            height: 640,
            rgba: [128, 128, 128, 255].repeat(360 * 640),
        };
        let mut client = Client {
            page: Some(Page::Caption),
            opened: Some(Instant::now()),
            send_to: Some(BOB),
            shot: Some(grey),
            band: caption::START,
            ..Client::default()
        };
        client.act(Click::Field);
        for c in "coucou".chars() {
            client.typed(c);
        }
        // Up, to the top of the photo.
        for _ in 0..30 {
            client.key("key.keyboard.up");
        }
        assert_eq!(client.band, 0.0);
        client.key("key.keyboard.enter");
        assert_eq!(client.page, Some(Page::Chat(BOB)));
        assert!(client.shot.is_none());
        let (_, file) = client.sending.clone().unwrap();
        let photo = png::read(&file).unwrap();
        assert_eq!((photo.width, photo.height), (360, 640));
        // The band at the top, the photo as it was below.
        assert_eq!(&photo.rgba[..3], &[51, 51, 51]);
        assert_eq!(&photo.rgba[photo.rgba.len() - 4..], &[128, 128, 128, 255]);
        // Its conversation is still where it goes once kept.
        assert_eq!(client.send_to, Some(BOB));
    }

    #[test]
    fn a_photo_thrown_away_goes_nowhere() {
        let mut client = Client {
            page: Some(Page::Caption),
            opened: Some(Instant::now()),
            send_to: Some(BOB),
            shot: Some(Image {
                width: 2,
                height: 2,
                rgba: vec![0; 16],
            }),
            ..Client::default()
        };
        client.back();
        assert!(client.shot.is_none() && client.sending.is_none());
        assert_eq!(client.page, Some(Page::Chat(BOB)));
        assert_eq!(client.send_to, None);
    }

    #[test]
    fn an_offline_contact_does_not_ring() {
        let person = |uuid, online| crate::proto::Person {
            uuid,
            name: "Bob".into(),
            number: 42,
            online,
            contact: true,
            last_seen: clock::now_secs() - 2 * 3600 - 30,
            ..crate::proto::Person::default()
        };
        let mut client = Client {
            directory: Directory {
                number: 1,
                people: vec![person(BOB, false), person(8, true)],
            },
            ..Client::default()
        };
        client.act(Click::CallPerson(BOB));
        assert_eq!(client.page, Some(Page::Dialing("0042".into())));
        let dialed = client.dialed.clone().unwrap();
        assert_eq!(dialed.text, "Hors ligne · vu il y a 2 h");
        assert!(!dialed.ok);
        assert!(client.asks.is_empty());
        // Online, it rings.
        client.act(Click::CallPerson(8));
        assert_eq!(client.page, Some(Page::Call));
        assert_eq!(client.asks.pop_front(), Some(Ask::Call(8)));
    }

    #[test]
    fn the_phone_opens_where_it_was_put_away() {
        let mut client = Client {
            page: Some(Page::Chat(BOB)),
            ..Client::default()
        };
        assert_eq!(client.still(Page::Chat(BOB)), Page::Chat(BOB));
        let gallery = Page::Gallery {
            scroll: 3,
            pick: None,
        };
        assert_eq!(client.still(gallery.clone()), gallery);
        // The call ended: back where the player was before it.
        client.act(Click::CallPerson(BOB));
        assert_eq!(client.page, Some(Page::Call));
        assert_eq!(client.still(Page::Call), Page::Chat(BOB));
        assert_eq!(client.still(Page::Call), Page::Home);
        // A photo no longer in the gallery: the gallery.
        let photo = Page::Photo {
            id: 5,
            full: false,
            confirm: true,
        };
        assert!(matches!(client.still(photo), Page::Gallery { .. }));
        assert_eq!(client.still(Page::Watch { full: true }), Page::Music);
    }
}
