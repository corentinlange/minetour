//! The client half: the phone's screen, the camera, the photos it fetches
//! from the server and keeps as textures, messages, calls, the map, music,
//! and what shows over the game: notifications, the call, the arrows to
//! the players the player sees.
use crate::image::{self, PHOTO, THUMB};
use crate::png::{self, Image};
use crate::proto::{
    self, Album, Ask, Call, Directory, Locate, Lookup, Music, Notice, NoticeKind, Saved, Thread,
    Upload,
};
use crate::store::MAX_TEXT;
use crate::ui::{self, Click, Here, Page, Paint, Pick, Widget};
use crate::{clock, server};
use mod_api::{
    CameraType, ClientHost, DrawContext, Hand, HudMode, Identifier, LivingRef, PayloadBytes,
    PayloadId, PayloadSendError, SoundPlay, Text,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The mod's id: it names its screen and its key.
pub const ID: &str = "smartphone";
pub const OPEN_KEY: &str = "open";
/// In the camera: the front camera and back.
pub const SELFIE_KEY: &str = "selfie";
/// Thumbnails kept as textures at once: 36 KB each.
const THUMBS: usize = 48;
/// PNG files kept in memory.
const FILES: usize = 64;
/// Photos asked for and not received yet.
const IN_FLIGHT: usize = 3;
const SLIDE: Duration = Duration::from_millis(180);
/// How long a notification shows, and how long it takes to slide in or out.
const POPUP: Duration = Duration::from_secs(5);
const POPUP_SLIDE: f32 = 0.25;
/// Notifications shown at once.
const POPUPS: usize = 3;
const POPUP_WIDTH: f32 = 168.0;
/// Players whose arrow shows at the top of the screen.
const ARROWS: usize = 3;
const FLASH: Duration = Duration::from_millis(250);
const RING_EVERY: Duration = Duration::from_millis(1600);
const MAX_ZOOM: f32 = 8.0;
/// The front camera, at arm's length from the face, in blocks.
const SELFIE_DISTANCE: f32 = 1.2;
/// The fisheye widens the view up to this many degrees, at most
/// [`MAX_FOV`]: more and the near ground goes see-through.
const FISHEYE_FOV: f32 = 35.0;
const MAX_FOV: f32 = 110.0;

const SHUTTER: &str = "minecraft:ui.cartography_table.take_result";
const TEXT_SOUND: &str = "minecraft:block.note_block.bell";
const PHOTO_SOUND: &str = "minecraft:block.note_block.chime";
const MISSED_SOUND: &str = "minecraft:block.note_block.bass";
const RING_SOUND: &str = "minecraft:block.note_block.pling";
const RINGBACK_SOUND: &str = "minecraft:block.note_block.hat";
const LOCATE_SOUND: &str = "minecraft:block.note_block.flute";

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
    /// The conversation last received.
    thread: Option<Thread>,
    lookup: Option<Lookup>,
    /// What is being typed: a number or a message.
    draft: String,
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
    asked: HashSet<u32>,
    /// Photos with a thumbnail texture, oldest first.
    thumbs: VecDeque<u32>,
    thumb_set: HashSet<u32>,
    /// The photo in the big texture, and whether that texture exists.
    shown: Option<u32>,
    photo_made: bool,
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
    /// The mouse, at the last frame of the phone.
    mouse: [f32; 2],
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
        self.keep_file(id, file.to_vec());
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
            return;
        }
        self.keep_file(saved.id, file);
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
    }

    pub fn locate_received(&mut self, locate: Locate) {
        self.locate = locate;
        self.update_unread();
    }

    pub fn music_received(&mut self, music: Music) {
        self.music = music;
    }

    pub fn thread_received(&mut self, thread: Thread) {
        self.thread = Some(thread);
    }

    pub fn lookup_received(&mut self, lookup: Lookup) {
        self.lookup = Some(lookup);
    }

    pub fn notice_received(&mut self, notice: Notice) {
        let in_chat = matches!(notice.kind, NoticeKind::Text | NoticeKind::Photo)
            && self.opened.is_some()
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
            NoticeKind::MissedCall => (Some(MISSED_SOUND), "minecraft:bell", 0xffe5_3935),
            NoticeKind::Locate => (Some(LOCATE_SOUND), "minecraft:compass", 0xffe5_3935),
            NoticeKind::Music => (None, "minecraft:jukebox", 0xffff_8f00),
            NoticeKind::Info => (None, "minecraft:paper", 0xff54_5a66),
        };
        self.sounds.extend(sound);
        let text = if notice.kind == NoticeKind::Locate && self.opened.is_none() {
            format!("{} · flèche du haut", notice.text)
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
        *self = Client {
            thumbs: std::mem::take(&mut self.thumbs),
            thumb_set: std::mem::take(&mut self.thumb_set),
            photo_made: self.photo_made,
            next_shot: self.next_shot,
            unread: self.unread.clone(),
            ..Client::default()
        };
        self.unread.store(false, Ordering::Relaxed);
        // Ids are the server's: another server's photo 3 is another photo.
        self.forget_textures = true;
    }

    // ---- Every tick ----

    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        if self.forget_textures {
            self.forget_textures = false;
            for id in std::mem::take(&mut self.thumbs) {
                free(host, &ui::thumb_texture(id));
            }
            self.thumb_set.clear();
            self.shown = None;
        }
        if self.opened.is_some() && host.mod_screen() != Some(ID) && !self.start_camera {
            self.opened = None;
        }
        // The phone was dropped while out: it goes with it.
        if self.opened.is_some() && !carries_phone(host) {
            self.close = true;
        }
        while host.consume_click(ID, OPEN_KEY) {
            if self.camera.is_none() && host.playing() {
                if carries_phone(host) {
                    self.open(host);
                } else {
                    action_bar(host, "Tu n'as pas de téléphone sur toi : /smartphone");
                }
            }
        }
        while host.consume_click(ID, SELFIE_KEY) {
            if let Some(camera) = &mut self.camera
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
        if std::mem::take(&mut self.after_shot) {
            self.open(host);
            if self.opened.is_some() {
                self.page = Some(Page::Gallery {
                    scroll: 0,
                    pick: None,
                });
                self.show_saved = true;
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
        self.send_upload(host);
        self.send_asks(host);
        self.textures(host);
    }

    fn open(&mut self, host: &mut dyn ClientHost) {
        if host.mod_screen_open(ID) {
            self.opened = Some(Instant::now());
            self.page = Some(if self.call != Call::Idle {
                Page::Call
            } else if !self.locate.asked_by.is_empty() {
                Page::Locate
            } else {
                Page::Home
            });
            self.asks.push_back(Ask::Album);
        }
    }

    fn leave_camera(&mut self, host: &mut dyn ClientHost) {
        if let Some(camera) = self.camera.take() {
            host.set_hud_mode(camera.hud);
            host.set_camera_type(camera.view);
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
                let screen = ui::screen_rect(ui::phone_rect(self.size, 1.0));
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
            Some(Page::Picture { id, .. }) if self.opened.is_some() => vec![*id],
            Some(Page::Chat(with)) if self.opened.is_some() => {
                let lines = self.thread.iter().filter(|t| t.with == *with);
                let mut ids: Vec<u32> = lines
                    .flat_map(|t| t.lines.iter().rev())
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
        let wanted = self.wanted();
        for &id in &wanted {
            if !self.files.contains_key(&id)
                && !self.asked.contains(&id)
                && self.asked.len() < IN_FLIGHT
            {
                self.asked.insert(id);
                self.asks.push_back(Ask::Photo(id));
            }
        }

        let viewing = match self.page {
            Some(Page::Photo { id, .. } | Page::Picture { id, .. }) if self.opened.is_some() => {
                Some(id)
            }
            _ => None,
        };
        if let Some(id) = viewing
            && self.shown != Some(id)
            && let Some(picture) = self.files.get(&id).and_then(|f| png::read(f))
        {
            let picture = image::fit(&picture, PHOTO.0, PHOTO.1);
            if upload_texture(host, ui::PHOTO_TEXTURE, &picture, self.photo_made) {
                self.photo_made = true;
                self.shown = Some(id);
            }
        }

        // Two thumbnails a tick at most: each is a PNG to read.
        let mut made = 0;
        for &id in &wanted {
            if made == 2 {
                break;
            }
            if self.thumb_set.contains(&id) {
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
                self.thumb_set.remove(&old);
                free(host, &ui::thumb_texture(old));
            }
            let thumb = image::fit(&picture, THUMB.0, THUMB.1);
            if upload_texture(host, &ui::thumb_texture(id), &thumb, false) {
                self.thumbs.push_back(id);
                self.thumb_set.insert(id);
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
        if attack || !press || hand != Hand::Main || !holds_phone(host) {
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
        let photo = image::fisheye(&image::fit(frame, PHOTO.0, PHOTO.1), fisheye);
        let file = png::write(&photo);
        if file.len() > proto::MAX_UPLOAD {
            action_bar(host, "Photo trop lourde, désolé.");
            return true;
        }
        self.next_shot = self.next_shot.wrapping_add(1);
        self.upload = Some(Upload {
            shot: self.next_shot,
            total: file.len() as u32,
            offset: 0,
            bytes: Vec::new(),
        });
        self.sending = Some((self.next_shot, file));
        // Back to the gallery, where the photo shows once it is kept.
        self.leave_camera(host);
        self.after_shot = true;
        true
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
    pub fn fov(&self, degrees: f32) -> Option<f32> {
        let camera = self.camera.as_ref()?;
        Some(if camera.selfie {
            (degrees + FISHEYE_FOV * camera.fisheye).min(MAX_FOV.max(degrees))
        } else {
            degrees / camera.zoom
        })
    }

    /// How far the camera is from the player: close with the front camera.
    pub fn camera_distance(&self) -> Option<f32> {
        self.camera
            .as_ref()
            .filter(|c| c.selfie)
            .map(|_| SELFIE_DISTANCE)
    }

    pub fn clicked(&mut self, at: [f32; 2], button: i32) -> bool {
        if self.opened.is_none() {
            return false;
        }
        if button == 1 {
            self.back();
            return true;
        }
        let widgets = self.widgets(Instant::now());
        if let Some(click) = ui::click_at(&widgets, at) {
            self.act(click);
        }
        true
    }

    pub fn scrolled(&mut self, amount: f64) -> bool {
        if self.opened.is_none() {
            return false;
        }
        let photos = self.album.photos.len();
        let screen = ui::screen_rect(ui::phone_rect(self.size, 1.0));
        let (visible, rows) = ui::gallery_rows(screen, photos);
        if let Some(Page::Gallery { scroll, .. }) = &mut self.page {
            let last = rows.saturating_sub(visible);
            *scroll = if amount > 0.0 {
                scroll.saturating_sub(1)
            } else {
                (*scroll + 1).min(last)
            };
        }
        true
    }

    pub fn key(&mut self, key: &str) -> bool {
        if self.opened.is_none() {
            return false;
        }
        let typing = matches!(
            self.page,
            Some(Page::Chat(_) | Page::AddContact | Page::Dialer | Page::Music)
        );
        match key {
            "key.keyboard.backspace" if typing && !self.draft.is_empty() => {
                self.draft.pop();
            }
            "key.keyboard.backspace" => self.back(),
            "key.keyboard.enter" | "key.keyboard.keypad.enter" if typing => {
                let click = match self.page {
                    Some(Page::Chat(_)) => Click::SendText,
                    Some(Page::Music) if is_link(&self.draft) => Click::MusicPlayTyped,
                    Some(Page::Music) => Click::MusicSearch,
                    _ => Click::Confirm,
                };
                self.act(click);
            }
            "key.keyboard.left" => self.act(Click::Prev),
            "key.keyboard.right" => self.act(Click::Next),
            // Keys that would type in the message stay with it.
            _ => return typing && key != "key.keyboard.escape",
        }
        true
    }

    /// A character typed: into the message, or the number.
    pub fn typed(&mut self, c: char) -> bool {
        if self.opened.is_none() {
            return false;
        }
        match self.page {
            Some(Page::Chat(_) | Page::Music) => {
                if !c.is_control() && self.draft.chars().count() < MAX_TEXT {
                    self.draft.push(c);
                }
                true
            }
            Some(Page::AddContact | Page::Dialer) => {
                if let Some(digit) = c.to_digit(10) {
                    self.act(Click::Digit(digit as u8));
                }
                true
            }
            _ => false,
        }
    }

    fn back(&mut self) {
        let contacts = Page::Contacts { pick: Pick::Open };
        self.page = match self.page.take() {
            Some(Page::Gallery { pick: Some(_), .. }) => Some(contacts),
            Some(Page::Picture { chat, .. }) => Some(Page::Chat(chat)),
            Some(Page::Contacts { pick: Pick::Call }) => Some(Page::Call),
            Some(Page::Contacts { pick: Pick::Locate }) => Some(Page::Locate),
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
            Some(Page::Contact(_) | Page::AddContact) => Some(contacts),
            Some(Page::Chat(_)) => Some(Page::Messages),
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
            (Click::Music, _) => {
                self.draft.clear();
                Page::Music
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
                let query = self.draft.trim().to_owned();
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
                self.draft.clear();
                self.asks.push_back(Ask::Thread(with));
                Page::Chat(with)
            }
            (Click::CallPerson(who), _) => {
                self.asks.push_back(Ask::Call(who));
                Page::Call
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
            (Click::Confirm, Page::Dialer) => {
                let found = self
                    .typed_number()
                    .and(self.lookup.as_ref())
                    .filter(|l| Some(l.number) == self.typed_number())
                    .and_then(|l| l.found.as_ref());
                match found {
                    Some((who, _)) => {
                        self.asks.push_back(Ask::Call(*who));
                        Page::Call
                    }
                    None => page,
                }
            }
            (Click::SendText, Page::Chat(to)) => {
                let text = crate::store::clean_text(&self.draft);
                if !text.is_empty() {
                    self.asks.push_back(Ask::Text { to: *to, text });
                    self.draft.clear();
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
                Pick::Call => {
                    self.asks.push_back(Ask::Call(to));
                    Page::Call
                }
                Pick::Locate => {
                    self.asks.push_back(Ask::Locate(to));
                    Page::Locate
                }
            },
            (Click::Contact(who), _) => Page::Contact(who),
            _ => page,
        };
        self.page = Some(next);
    }

    /// Sends a photo, and shows it in the conversation.
    fn send_photo(&mut self, photo: u32, to: u128) -> Page {
        self.asks.push_back(Ask::Send { photo, to });
        self.asks.push_back(Ask::Thread(to));
        self.draft.clear();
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

    fn widgets(&self, now: Instant) -> Vec<Widget> {
        let slide = self
            .opened
            .map_or(0.0, |t| (now - t).as_secs_f32() / SLIDE.as_secs_f32());
        let page = self.page.clone().unwrap_or(Page::Home);
        ui::build(&ui::View {
            album: &self.album,
            page: &page,
            size: self.size,
            slide,
            now: clock::local(clock::now_secs()),
            thumbs: &self.thumb_set,
            shown: self.shown,
            directory: &self.directory,
            thread: self.thread.as_ref(),
            lookup: self.lookup.as_ref(),
            draft: &self.draft,
            call: &self.call,
            call_secs: self.call_secs(),
            locate: &self.locate,
            music: &self.music,
            here: self.here.as_ref(),
            mouse: self.mouse,
        })
    }

    /// The phone, over the world (its own screen).
    pub fn draw_phone(
        &mut self,
        draw: &mut dyn DrawContext,
        host: &dyn ClientHost,
        mouse: [f32; 2],
    ) {
        self.size = draw.size();
        self.mouse = mouse;
        self.here = here(host);
        if self.opened.is_none() {
            return;
        }
        let widgets = self.widgets(Instant::now());
        let hovered = ui::click_at(&widgets, mouse);
        for widget in &widgets {
            paint(draw, host, widget);
            if widget.click.is_some() && widget.click == hovered && ui::inside(widget.rect, mouse) {
                draw.fill(widget.rect, 0x30ff_ffff);
            }
        }
    }

    /// The viewfinder, the flash, the arrows, the notifications and the
    /// call, over everything.
    pub fn draw_overlay(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost) {
        let [w, h] = draw.size();
        self.size = [w, h];
        self.here = here(host);
        let now = Instant::now();
        if let Some(camera) = &self.camera
            && !camera.shooting
        {
            viewfinder(draw, w, h, camera);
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
        self.draw_arrows(draw, w);

        // Bottom right, beside the phone when it is out.
        let right = match self.opened {
            Some(_) => ui::phone_rect(self.size, 1.0)[0] - 6.0,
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
            let thumb = (popup.photo != 0 && self.thumb_set.contains(&popup.photo))
                .then(|| ui::thumb_texture(popup.photo));
            let popup = &self.popups[i];
            card_with(draw, host, card, popup, thumb.as_deref());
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
                    (None, _) => "Flèche du haut : répondre".to_owned(),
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
            let turn = self
                .here
                .as_ref()
                .and_then(|h| ui::bearing(h, spot))
                .map(|(_, t)| t);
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
    thumb: Option<&str>,
) {
    let [x, y, w, h] = card;
    rounded(draw, card, 0xf01c_1e24);
    draw.fill([x + 2.0, y, w - 4.0, 1.0], 0x30ff_ffff);
    let tile = [x + 5.0, y + (h - 20.0) / 2.0, 20.0, 20.0];
    rounded(draw, tile, popup.colour);
    icon(draw, host, popup.icon, [tile[0] + 2.0, tile[1] + 2.0]);
    let mut room = w - 36.0;
    if let Some(name) = thumb {
        let at = [x + w - 52.0, y + 3.0, 48.0, 27.0];
        let size = [THUMB.0 as f32, THUMB.1 as f32];
        draw.sprite(name, [0.0, 0.0, size[0], size[1]], at, None);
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
    let (sin, cos) = degrees.to_radians().sin_cos();
    let point = |x: f32, y: f32| {
        let (x, y) = (x * size, y * size);
        [centre[0] + x * cos - y * sin, centre[1] + x * sin + y * cos]
    };
    draw.quad(
        [
            point(0.0, -1.0),
            point(0.75, 0.7),
            point(0.0, 0.3),
            point(-0.75, 0.7),
        ],
        colour,
    );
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

fn viewfinder(draw: &mut dyn DrawContext, w: f32, h: f32, camera: &Camera) {
    let white = 0xd0ff_ffff;
    let (mx, my) = ((w * 0.08).floor(), (h * 0.1).floor());
    let arm = 14.0;
    for (x, y, dx, dy) in [
        (mx, my, 1.0, 1.0),
        (w - mx, my, -1.0, 1.0),
        (mx, h - my, 1.0, -1.0),
        (w - mx, h - my, -1.0, -1.0),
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
        format!("SELFIE   fisheye {} %", (camera.fisheye * 100.0).round())
    } else {
        format!("PHOTO   x{:.1}", camera.zoom)
    };
    draw.text(&mode, [mx + 12.0, my + 3.0], white, true);
    let wheel = if camera.selfie { "fisheye" } else { "zoom" };
    let hint =
        format!("Clic gauche : photo   Molette : {wheel}   R : selfie   Clic droit : galerie");
    let width = draw.text_width(&hint);
    draw.text(
        &hint,
        [((w - width) / 2.0).floor(), h - my + 6.0],
        white,
        true,
    );
}

fn paint(draw: &mut dyn DrawContext, host: &dyn ClientHost, widget: &Widget) {
    let rect = widget.rect;
    match &widget.paint {
        Paint::Fill(0) => {}
        Paint::Fill(colour) => draw.fill(rect, *colour),
        Paint::Gradient(top, bottom) => draw.fill_gradient(rect, *top, *bottom),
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
            draw.text(text, [x, y], *color, true);
        }
        Paint::Sprite { name, size } => {
            draw.sprite(name, [0.0, 0.0, size[0], size[1]], rect, None);
        }
        Paint::Item(item) => icon(draw, host, item, [rect[0], rect[1]]),
        Paint::Arrow { degrees, colour } => {
            let centre = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
            let size = rect[2].min(rect[3]) / 2.0;
            arrow(draw, centre, size, *degrees, 0xff00_0000);
            arrow(draw, centre, size - 1.5, *degrees, *colour);
        }
        Paint::Clip => {
            let _ = draw.push_clip(rect);
        }
        Paint::Unclip => {
            let _ = draw.pop_clip();
        }
    }
}

/// Draws a vanilla item's icon by its id.
fn icon(draw: &mut dyn DrawContext, host: &dyn ClientHost, item: &str, at: [f32; 2]) {
    if let Some(key) = server::item(host, item) {
        draw.item(key, at, 16.0);
    }
}

fn holds_phone(host: &dyn ClientHost) -> bool {
    host.local_player().is_some_and(|player| {
        LivingRef::new(player.entity())
            .hand_item(host, Hand::Main)
            .is_some_and(|stack| server::is_phone(host, &stack))
    })
}

fn carries_phone(host: &dyn ClientHost) -> bool {
    host.local_player()
        .and_then(|player| player.inventory(host))
        .is_some_and(|items| items.iter().any(|s| server::is_phone(host, s)))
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
        Ok(()) => true,
        Err(e) => {
            log::warn!("smartphone: texture {name}: {e:?}");
            false
        }
    }
}

fn free(host: &mut dyn ClientHost, name: &str) {
    if let Ok(id) = Identifier::parse(name) {
        let _ = host.free_dynamic_texture(&id);
    }
}
