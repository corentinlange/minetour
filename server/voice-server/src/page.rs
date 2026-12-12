//! The voice page, served as is. It lives in a Rust file because the
//! launcher only takes `.rs` files from `src/` when it builds a mod.

pub const PAGE: &str = r#"<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Voix de proximité</title>
<style>
  body { margin: 0; font: 16px/1.5 system-ui, sans-serif; background: #1d1f21; color: #e6e6e6; }
  main { max-width: 32rem; margin: 0 auto; padding: 1.5rem 1rem; }
  h1 { font-size: 1.4rem; margin: 0 0 .5rem; }
  h2 { font-size: 1rem; margin: 1.5rem 0 .5rem; color: #a0a0a0; }
  button { font: inherit; padding: .5rem 1rem; border: 0; border-radius: 4px; background: #3b7d4f; color: #fff; cursor: pointer; }
  button.coupe { background: #8a3b3b; }
  #commandes { display: flex; flex-wrap: wrap; gap: .75rem; align-items: center; }
  #commandes[hidden] { display: none; }
  meter { width: 6rem; }
  ul { list-style: none; padding: 0; margin: 0; }
  li { display: flex; justify-content: space-between; padding: .4rem .6rem; border-bottom: 1px solid #333; }
  li .info { color: #a0a0a0; }
  li.parle { background: #24402c; }
  li.vide { color: #808080; }
  .note { margin-top: 1.5rem; font-size: .9rem; color: #a0a0a0; }
</style>
</head>
<body>
<main>
  <h1>Voix de proximité</h1>
  <p id="etat">Clique sur « Activer la voix » pour parler aux joueurs proches et les entendre.</p>
  <button id="activer">Activer la voix</button>
  <div id="commandes" hidden>
    <button id="micro">Couper le micro</button>
    <meter id="niveau" min="0" max="1" value="0"></meter>
    <label>Volume <input id="volume" type="range" min="0" max="2" step="0.05" value="1"></label>
  </div>
  <h2>Autour de toi</h2>
  <ul id="proches"><li class="vide">Personne à portée.</li></ul>
  <p class="note">Garde cet onglet ouvert pendant que tu joues. Avec un casque, tu entends d'où viennent les voix.</p>
</main>
<script>
"use strict";

// The server relays 20 ms frames of 16 kHz, 16-bit mono audio.
const RATE = 16000;
const FRAME = 320;

// Turns the microphone into frames at RATE, with each frame's loudness.
const WORKLET = `
class Mic extends AudioWorkletProcessor {
  constructor() {
    super();
    this.frame = new Int16Array(${FRAME});
    this.n = 0;
    this.acc = 0;
    this.count = 0;
    this.phase = 0;
    this.energy = 0;
  }
  process(inputs) {
    const input = inputs[0][0];
    if (!input) return true;
    for (const x of input) {
      this.acc += x;
      this.count++;
      this.phase += ${RATE} / sampleRate;
      if (this.phase < 1) continue;
      this.phase -= 1;
      const v = Math.max(-1, Math.min(1, this.acc / this.count));
      this.acc = 0;
      this.count = 0;
      this.energy += v * v;
      this.frame[this.n++] = v * 32767;
      if (this.n === ${FRAME}) {
        const level = Math.sqrt(this.energy / ${FRAME});
        this.port.postMessage({ pcm: this.frame.buffer, level }, [this.frame.buffer]);
        this.frame = new Int16Array(${FRAME});
        this.n = 0;
        this.energy = 0;
      }
    }
    return true;
  }
}
registerProcessor("mic", Mic);
`;

const $ = (id) => document.getElementById(id);

// The link from the chat ends in the player's token; remember it for next time.
let token = location.hash.slice(1);
if (token) localStorage.setItem("voix", token);
else token = localStorage.getItem("voix") || "";

let ctx, master, socket;
let muted = false;
let openUntil = 0;
let retry = 1000;
let badLink = false;
let distance = 48;
const speakers = new Map();

function status(text) {
  $("etat").textContent = text;
}

if (!token) {
  status("Ouvre cette page avec le lien que le serveur t'envoie dans le chat en te connectant.");
  $("activer").hidden = true;
}

$("activer").onclick = async () => {
  try {
    await start();
    $("activer").hidden = true;
    $("commandes").hidden = false;
  } catch (e) {
    status("Micro indisponible : " + e.message + ". Autorise le micro pour cette page, puis recharge-la.");
  }
};

$("micro").onclick = () => {
  muted = !muted;
  $("micro").textContent = muted ? "Rallumer le micro" : "Couper le micro";
  $("micro").classList.toggle("coupe", muted);
};

$("volume").oninput = (e) => {
  if (master) master.gain.value = e.target.value;
};

async function start() {
  const mic = await navigator.mediaDevices.getUserMedia({
    audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  });
  ctx = new AudioContext();
  master = ctx.createGain();
  master.connect(ctx.destination);

  const url = URL.createObjectURL(new Blob([WORKLET], { type: "application/javascript" }));
  await ctx.audioWorklet.addModule(url);
  const node = new AudioWorkletNode(ctx, "mic");
  ctx.createMediaStreamSource(mic).connect(node);
  // Connected to the output (silently) so the browser keeps running it.
  const silent = ctx.createGain();
  silent.gain.value = 0;
  node.connect(silent).connect(ctx.destination);
  node.port.onmessage = (e) => onMic(e.data);

  connect();
}

function onMic({ pcm, level }) {
  $("niveau").value = Math.min(1, level * 8);
  // Only send while speaking, and a little after.
  if (level > 0.01) openUntil = performance.now() + 400;
  const speaking = !muted && performance.now() < openUntil;
  if (speaking && socket && socket.readyState === WebSocket.OPEN) socket.send(pcm);
}

function connect() {
  const url = new URL("ws", location.href);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  socket = new WebSocket(url);
  socket.binaryType = "arraybuffer";
  socket.onopen = () => {
    socket.send(token);
    retry = 1000;
    status("Connecté.");
  };
  socket.onmessage = (e) => {
    if (typeof e.data === "string") onPositions(JSON.parse(e.data));
    else onVoice(e.data);
  };
  socket.onclose = () => {
    if (badLink) return;
    status("Connexion perdue, nouvel essai…");
    setTimeout(connect, retry);
    retry = Math.min(retry * 2, 10000);
  };
}

function onPositions(msg) {
  if (msg.error) {
    badLink = true;
    status("Ce lien n'est plus valable : reconnecte-toi au serveur et clique sur le nouveau lien du chat.");
    return;
  }
  if (!msg.me) {
    status("Connecté. Rejoins le serveur Minecraft pour entendre les autres.");
    showNear([], null);
    return;
  }
  status("Connecté en tant que " + msg.me.name + ".");
  distance = msg.distance;
  const [x, y, z] = msg.me.pos;
  const yaw = (msg.me.yaw * Math.PI) / 180;
  const pitch = (msg.me.pitch * Math.PI) / 180;
  // Minecraft's axes: x east, y up, z south; yaw 0 looks south.
  const forward = [-Math.sin(yaw) * Math.cos(pitch), -Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)];
  setListener([x, y + 1.6, z], forward);
  for (const p of msg.near) {
    const s = speaker(p.id);
    s.name = p.name;
    s.panner.maxDistance = distance;
    setPosition(s.panner, [p.pos[0], p.pos[1] + 1.6, p.pos[2]]);
  }
  showNear(msg.near, msg.me.pos);
}

function setListener(pos, forward) {
  const l = ctx.listener;
  if (!l.positionX) {
    l.setPosition(...pos);
    l.setOrientation(...forward, 0, 1, 0);
    return;
  }
  const t = ctx.currentTime;
  [l.positionX, l.positionY, l.positionZ].forEach((a, i) => a.setTargetAtTime(pos[i], t, 0.03));
  [l.forwardX, l.forwardY, l.forwardZ].forEach((a, i) => a.setTargetAtTime(forward[i], t, 0.03));
  l.upX.value = 0;
  l.upY.value = 1;
  l.upZ.value = 0;
}

function setPosition(panner, pos) {
  if (!panner.positionX) {
    panner.setPosition(...pos);
    return;
  }
  const t = ctx.currentTime;
  [panner.positionX, panner.positionY, panner.positionZ].forEach((a, i) => a.setTargetAtTime(pos[i], t, 0.03));
}

function speaker(id) {
  let s = speakers.get(id);
  if (!s) {
    const panner = new PannerNode(ctx, {
      panningModel: "HRTF",
      distanceModel: "linear",
      refDistance: 2,
      maxDistance: distance,
      rolloffFactor: 1,
    });
    panner.connect(master);
    s = { panner, next: 0, heard: 0, name: "" };
    speakers.set(id, s);
  }
  return s;
}

function onVoice(data) {
  const id = [...new Uint8Array(data, 0, 16)].map((b) => b.toString(16).padStart(2, "0")).join("");
  const pcm = new Int16Array(data.slice(16));
  const s = speaker(id);
  s.heard = performance.now();

  const audio = ctx.createBuffer(1, pcm.length, RATE);
  const samples = audio.getChannelData(0);
  for (let i = 0; i < pcm.length; i++) samples[i] = pcm[i] / 32768;
  const source = ctx.createBufferSource();
  source.buffer = audio;
  source.connect(s.panner);

  // Frames play back to back, a little behind, to absorb network jitter.
  const now = ctx.currentTime;
  if (s.next < now + 0.02 || s.next > now + 0.5) s.next = now + 0.08;
  source.start(s.next);
  s.next += audio.duration;
}

function showNear(near, me) {
  const list = $("proches");
  list.replaceChildren();
  if (near.length === 0) {
    const li = document.createElement("li");
    li.className = "vide";
    li.textContent = "Personne à portée.";
    list.append(li);
    return;
  }
  const away = (p) => Math.hypot(p.pos[0] - me[0], p.pos[1] - me[1], p.pos[2] - me[2]);
  near.sort((a, b) => away(a) - away(b));
  for (const p of near) {
    const s = speakers.get(p.id);
    const speaking = s && performance.now() - s.heard < 300;
    const li = document.createElement("li");
    li.classList.toggle("parle", speaking);
    const name = document.createElement("span");
    name.textContent = p.name;
    const info = document.createElement("span");
    info.className = "info";
    info.textContent = speaking ? "parle" : p.voice ? Math.round(away(p)) + " blocs" : "pas sur la page";
    li.append(name, info);
    list.append(li);
  }
}
</script>
</body>
</html>
"#;
