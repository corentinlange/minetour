//! The client half: the phone's screen, the camera, the photos it fetches
//! from the server and keeps as textures, messages, calls and
//! notifications.
use crate::image::{self, PHOTO, THUMB};
use crate::png::{self, Image};
use crate::proto::{
    self, Album, Ask, Call, Directory, Lookup, Notice, NoticeKind, Saved, Thread, Upload,
};
use crate::store::MAX_TEXT;
use crate::ui::{self, Click, Page, Paint, Widget};
use crate::{clock, server};
use mod_api::{
    CameraType, ClientHost, DrawContext, Hand, HudMode, Identifier, LivingRef, PayloadBytes,
    PayloadId, PayloadSendError, SoundPlay, Text,
};
use std::collections::{HashMap, HashSet, VecDeque};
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
const BANNER: Duration = Duration::from_secs(4);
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
    banner: Option<Banner>,
    directory: Directory,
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

struct Banner {
    title: String,
    text: String,
    /// The item drawn as its icon.
    icon: &'static str,
    since: Instant,
}

impl Client {
    // ---- What the server sends ----

    pub fn album_received(&mut self, album: Album) {
        self.album = album;
        self.has_album = true;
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
            self.show_banner("Photo", "La photo n'a pas pu être envoyée");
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
    }

    pub fn thread_received(&mut self, thread: Thread) {
        self.thread = Some(thread);
    }

    pub fn lookup_received(&mut self, lookup: Lookup) {
        self.lookup = Some(lookup);
    }

    pub fn notice_received(&mut self, notice: Notice) {
        let reading = notice.kind == NoticeKind::Text
            && self.opened.is_some()
            && self.page == Some(Page::Chat(notice.from));
        if reading {
            // Already on screen: fetch it, which also marks it read.
            self.asks.push_back(Ask::Thread(notice.from));
            self.sounds.push(TEXT_SOUND);
            return;
        }
        let (sound, icon) = match notice.kind {
            NoticeKind::Text => (Some(TEXT_SOUND), "minecraft:writable_book"),
            NoticeKind::Photo => (Some(PHOTO_SOUND), "minecraft:painting"),
            NoticeKind::MissedCall => (Some(MISSED_SOUND), "minecraft:bell"),
            NoticeKind::Info => (None, "minecraft:paper"),
        };
        self.sounds.extend(sound);
        self.banner = Some(Banner {
            title: notice.title,
            text: notice.text,
            icon,
            since: Instant::now(),
        });
    }

    pub fn call_received(&mut self, call: Call) {
        let now = Instant::now();
        self.call_start = match &call {
            Call::Active { secs, .. } => now.checked_sub(Duration::from_secs(u64::from(*secs))),
            _ => None,
        };
        self.ring_at = match call {
            Call::Ringing { .. } | Call::Calling { .. } => Some(now),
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

    fn show_banner(&mut self, title: &str, text: &str) {
        self.banner = Some(Banner {
            title: title.to_owned(),
            text: text.to_owned(),
            icon: "minecraft:paper",
            since: Instant::now(),
        });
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
            ..Client::default()
        };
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
            self.page = Some(if self.call == Call::Idle {
                Page::Home
            } else {
                Page::Call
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
            Call::Calling { .. } => (RINGBACK_SOUND, 0.4),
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

    /// The photos the phone shows now, the one opened first.
    fn wanted(&self) -> Vec<u32> {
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
            Some(Page::Photo { id, .. }) if self.opened.is_some() => Some(id),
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
            Some(Page::Chat(_) | Page::AddContact | Page::Dialer)
        );
        match key {
            "key.keyboard.backspace" if typing && !self.draft.is_empty() => {
                self.draft.pop();
            }
            "key.keyboard.backspace" => self.back(),
            "key.keyboard.enter" | "key.keyboard.keypad.enter" if typing => {
                let click = if matches!(self.page, Some(Page::Chat(_))) {
                    Click::SendText
                } else {
                    Click::Confirm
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
            Some(Page::Chat(_)) => {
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
        let contacts = Page::Contacts { photo: None };
        self.page = match self.page.take() {
            Some(Page::Gallery { pick: Some(_), .. }) => Some(contacts),
            Some(Page::Photo { full: true, id, .. }) => Some(Page::Photo {
                id,
                full: false,
                confirm: false,
            }),
            Some(Page::Photo { .. }) => Some(Page::Gallery {
                scroll: 0,
                pick: None,
            }),
            Some(Page::Contacts { photo: Some(id) }) => Some(Page::Photo {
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
            (Click::Contacts, _) => Page::Contacts { photo: None },
            (Click::Messages, _) => Page::Messages,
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
                Page::Contacts { photo: None }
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
                    Page::Contacts { photo: None }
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
            ) => {
                self.asks.push_back(Ask::Send { photo: id, to: *to });
                Page::Photo {
                    id,
                    full: false,
                    confirm: false,
                }
            }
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
            (Click::Send, Page::Photo { id, .. }) => Page::Contacts { photo: Some(*id) },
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
            (Click::Contact(to), Page::Contacts { photo: Some(id) }) => {
                self.asks.push_back(Ask::Send { photo: *id, to });
                Page::Photo {
                    id: *id,
                    full: false,
                    confirm: false,
                }
            }
            (Click::Contact(who), _) => Page::Contact(who),
            _ => page,
        };
        self.page = Some(next);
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

    /// The viewfinder, the flash, the notices and the call, over everything.
    pub fn draw_overlay(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost) {
        let [w, h] = draw.size();
        self.size = [w, h];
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
        let phone_open = self.opened.is_some();
        match &self.call {
            Call::Ringing { name, .. } if !phone_open => {
                let title = format!("{name} t'appelle");
                let text = "Flèche du haut : répondre";
                banner(draw, host, w, &title, text, "minecraft:bell", 1.0);
                return;
            }
            Call::Active { name, .. } if !phone_open => {
                let line = format!("En ligne : {name}  {}", ui::duration(self.call_secs()));
                let width = draw.text_width(&line) + 10.0;
                let at = [((w - width) / 2.0).floor(), 4.0, width, 13.0];
                draw.fill(at, 0xd043_a047);
                draw.text(&line, [at[0] + 5.0, 7.0], 0xffff_ffff, true);
            }
            _ => {}
        }
        if let Some(b) = &self.banner {
            let age = (now - b.since).as_secs_f32();
            let end = BANNER.as_secs_f32();
            if age > end {
                self.banner = None;
            } else {
                // In for 0.2 s, out over the last 0.3 s.
                let shown = (age / 0.2).min((end - age) / 0.3);
                banner(draw, host, w, &b.title, &b.text, b.icon, shown);
            }
        }
    }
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

/// A notification sliding in at the top right, `shown` 0 (out) to 1.
fn banner(
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    w: f32,
    title: &str,
    text: &str,
    item: &str,
    shown: f32,
) {
    let width = draw.text_width(title).max(draw.text_width(text)).max(110.0) + 34.0;
    let x = (w - (width + 8.0) * shown.clamp(0.0, 1.0)).floor();
    draw.fill([x, 8.0, width, 28.0], 0xe01f_2026);
    draw.fill([x, 8.0, 2.0, 28.0], 0xff1e_88e5);
    icon(draw, host, item, [x + 6.0, 14.0]);
    draw.text(title, [x + 26.0, 12.0], 0xffff_ffff, false);
    draw.text(text, [x + 26.0, 23.0], 0xffb8_bcc8, false);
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
