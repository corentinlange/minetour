//! The voice port: one thread reading datagrams and sending what the hub
//! answers, with keep-alives every `keep_alive_ms`.
use crate::hub::Hub;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub struct Udp {
    socket: UdpSocket,
    quit: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Udp {
    pub fn start(hub: Arc<Mutex<Hub>>) -> std::io::Result<Self> {
        let (port, every) = {
            let hub = hub.lock().unwrap();
            let ms = hub.config.keep_alive_ms.max(100) as u64;
            (hub.config.port, Duration::from_millis(ms))
        };
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        // Short, so a stop is noticed and keep-alives leave on time.
        socket.set_read_timeout(Some(Duration::from_millis(50)))?;
        let quit = Arc::new(AtomicBool::new(false));
        let stop = quit.clone();
        let reader = socket.try_clone()?;
        let thread = std::thread::Builder::new()
            .name("voice_server-udp".into())
            .spawn(move || run(&reader, &hub, &stop, every))?;
        Ok(Self {
            socket,
            quit,
            thread,
        })
    }

    /// The voice port, for others to send through it (music).
    pub fn socket(&self) -> std::io::Result<UdpSocket> {
        self.socket.try_clone()
    }

    pub fn stop(self) {
        self.quit.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

fn run(socket: &UdpSocket, hub: &Mutex<Hub>, quit: &AtomicBool, every: Duration) {
    let mut buf = vec![0u8; 4096];
    let mut last_keep_alive = Instant::now();
    while !quit.load(Ordering::Relaxed) {
        let now = Instant::now();
        let mut out = Vec::new();
        if let Ok((n, from)) = socket.recv_from(&mut buf) {
            out = hub.lock().unwrap().receive(&buf[..n], from, now);
        }
        if now.duration_since(last_keep_alive) >= every {
            last_keep_alive = now;
            out.extend(hub.lock().unwrap().keep_alive(now));
        }
        for (to, bytes) in out {
            let _ = socket.send_to(&bytes, to);
        }
    }
}
