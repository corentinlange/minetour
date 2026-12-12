//! The client half: the phone's screen, the camera, and the photos it
//! fetches from the server and keeps as textures.
use crate::image::{self, PHOTO, THUMB};
use crate::png::{self, Image};
use crate::proto::{self, Album, Ask, Saved, Upload};
use crate::ui::{self, Click, Page, Paint, Widget};
use crate::{clock, server};
use mod_api::{
    ClientHost, DrawContext, Hand, HudMode, Identifier, LivingRef, PayloadBytes, PayloadId,
    PayloadSendError, Text,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// The mod's id: it names its screen and its key.
pub const ID: &str = "smartphone";
pub const OPEN_KEY: &str = "open";
/// Thumbnails kept as textures at once: 36 KB each.
const THUMBS: usize = 48;
/// PNG files kept in memory.
const FILES: usize = 64;
/// Photos asked for and not received yet.
const IN_FLIGHT: usize = 3;
const SLIDE: Duration = Duration::from_millis(180);
const BANNER: Duration = Duration::from_secs(4);
const FLASH: Duration = Duration::from_millis(250);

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
    banner: Option<(String, Instant)>,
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
    /// The HUD as the player had it.
    hud: HudMode,
    /// A screenshot is on its way: the viewfinder isn't drawn.
    shooting: bool,
    since: Instant,
}

impl Client {
    // ---- What the server sends ----

    pub fn album_received(&mut self, album: Album) {
        let before = self.album.new_photos();
        if self.has_album && album.new_photos() > before {
            let from = album
                .photos
                .iter()
                .find(|p| p.new)
                .map_or("?", |p| p.author.as_str());
            self.banner = Some((format!("Nouvelle photo de {from}"), Instant::now()));
        }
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
            self.banner = Some(("La photo n'a pas pu être envoyée".into(), Instant::now()));
            return;
        }
        self.keep_file(saved.id, file);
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
            host.set_hud_mode(HudMode::AllHidden);
            self.camera = Some(Camera {
                hud,
                shooting: false,
                since: Instant::now(),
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
            self.page = Some(Page::Home);
            self.asks.push_back(Ask::Album);
        }
    }

    fn leave_camera(&mut self, host: &mut dyn ClientHost) {
        if let Some(camera) = self.camera.take() {
            host.set_hud_mode(camera.hud);
        }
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
        self.flash = Some(Instant::now());
        if self.sending.is_some() {
            action_bar(host, "Attends que la photo précédente soit envoyée...");
            return true;
        }
        let photo = image::fit(frame, PHOTO.0, PHOTO.1);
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
        action_bar(
            host,
            "Photo enregistrée ! Clic droit : galerie, clic gauche : encore",
        );
        true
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
        match key {
            "key.keyboard.backspace" => self.back(),
            "key.keyboard.left" => self.act(Click::Prev),
            "key.keyboard.right" => self.act(Click::Next),
            _ => return false,
        }
        true
    }

    fn back(&mut self) {
        self.page = match self.page.take() {
            Some(Page::Gallery { pick: Some(_), .. }) => Some(Page::Contacts { photo: None }),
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
            (Click::Contact(to), _) => {
                let name = self
                    .album
                    .players
                    .iter()
                    .find(|(uuid, _)| *uuid == to)
                    .map_or_else(String::new, |(_, name)| name.clone());
                Page::Gallery {
                    scroll: 0,
                    pick: Some((to, name)),
                }
            }
            _ => page,
        };
        self.page = Some(next);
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

    /// The viewfinder, the flash and the new photo notice, over everything.
    pub fn draw_overlay(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost) {
        let [w, h] = draw.size();
        self.size = [w, h];
        let now = Instant::now();
        if let Some(camera) = &self.camera
            && !camera.shooting
        {
            viewfinder(draw, w, h);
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
        if let Some((text, since)) = &self.banner {
            let age = now - *since;
            if age > BANNER {
                self.banner = None;
            } else if self.opened.is_none() && self.camera.is_none() {
                banner(draw, host, w, text, age);
            }
        }
    }
}

fn viewfinder(draw: &mut dyn DrawContext, w: f32, h: f32) {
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
    let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
    draw.fill([cx - 6.0, cy, 4.0, 1.0], white);
    draw.fill([cx + 3.0, cy, 4.0, 1.0], white);
    draw.fill([cx, cy - 6.0, 1.0, 4.0], white);
    draw.fill([cx, cy + 3.0, 1.0, 4.0], white);
    draw.fill([mx + 4.0, my + 4.0, 5.0, 5.0], 0xffe5_3935);
    draw.text("PHOTO", [mx + 12.0, my + 3.0], white, true);
    let hint = "Clic gauche : photo   Clic droit : galerie   Échap : quitter";
    let width = draw.text_width(hint);
    draw.text(
        hint,
        [((w - width) / 2.0).floor(), h - my + 6.0],
        white,
        true,
    );
}

fn banner(draw: &mut dyn DrawContext, host: &dyn ClientHost, w: f32, text: &str, age: Duration) {
    let width = draw.text_width(text).max(110.0) + 34.0;
    let t = age.as_secs_f32();
    // In for 0.2 s, out over the last 0.3 s.
    let shown = (t / 0.2).min(1.0).min((BANNER.as_secs_f32() - t) / 0.3);
    let x = (w - (width + 8.0) * shown.clamp(0.0, 1.0)).floor();
    draw.fill([x, 8.0, width, 28.0], 0xe01f_2026);
    draw.fill([x, 8.0, 2.0, 28.0], 0xff1e_88e5);
    icon(draw, host, "minecraft:painting", [x + 6.0, 14.0]);
    draw.text(text, [x + 26.0, 12.0], 0xffff_ffff, false);
    draw.text(
        "Flèche du haut : ouvrir",
        [x + 26.0, 23.0],
        0xffb8_bcc8,
        false,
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
