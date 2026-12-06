// Azan Trainer: listen to the teacher line by line, record yourself, compare
// pitch and length, practise slowly, then save your recording as your azan.
// Everything runs offline with Web Audio.
import { invoke } from "@tauri-apps/api/core";
import teacherUrl from "../src-tauri/resources/adhan.mp3";
import { azanLines, type Line } from "./azan-text";

type Ctx = { back: () => void; malay: boolean; onSaved: () => Promise<void> };

const GAP = 0.7; // seconds of silence between lines in the saved azan

let ac: AudioContext | null = null;
let teacher: AudioBuffer | null = null;
let starts: number[] = [];
let subuh = false;
let idx = 0;
let speed = 1;
let loop = false;
const takes: (Float32Array | null)[] = Array(14).fill(null);
const takesSubuh: (Float32Array | null)[] = Array(14).fill(null);
let source: AudioBufferSourceNode | null = null;
let rec: { stop: () => Promise<Float32Array> } | null = null;

const audio = () => (ac ??= new AudioContext());
const lines = (): Line[] => azanLines(subuh);
const myTakes = () => (subuh ? takesSubuh : takes);

/** Index of the teacher's line for this line (Subuh's extra lines borrow the Falah tune). */
function teacherLine(i: number): { i: number; borrowed: boolean } {
  if (!subuh) return { i, borrowed: false };
  if (i < 10) return { i, borrowed: false };
  if (i < 12) return { i: 9, borrowed: true };
  return { i: i - 2, borrowed: false };
}

function teacherSlice(i: number): [number, number] {
  const t = teacherLine(i).i;
  const a = starts[t] ?? 0;
  const b = starts[t + 1] ?? teacher?.duration ?? a + 5;
  return [Math.max(0, a - 0.1), b - 0.15];
}

async function loadTeacher() {
  if (teacher && starts.length) return;
  const [buf, t] = await Promise.all([
    fetch(teacherUrl).then((r) => r.arrayBuffer()).then((b) => audio().decodeAudioData(b)),
    invoke<number[]>("teacher_timing"),
  ]);
  teacher = buf;
  starts = t;
}

function stopSound() {
  try {
    source?.stop();
  } catch {}
  source = null;
}

function playBuffer(buf: AudioBuffer, from = 0, to = buf.duration, rate = 1, onEnd?: () => void) {
  stopSound();
  const s = audio().createBufferSource();
  s.buffer = buf;
  s.playbackRate.value = rate;
  s.connect(audio().destination);
  s.onended = () => {
    if (source === s) {
      source = null;
      onEnd?.();
    }
  };
  s.start(0, from, Math.max(0.05, to - from));
  source = s;
}

function toBuffer(pcm: Float32Array): AudioBuffer {
  const b = audio().createBuffer(1, pcm.length, audio().sampleRate);
  b.copyToChannel(pcm, 0);
  return b;
}

async function playTeacher(onEnd?: () => void) {
  await loadTeacher();
  const [a, b] = teacherSlice(idx);
  const again = () => (loop ? playTeacher(onEnd) : onEnd?.());
  playBuffer(teacher!, a, b, speed, again);
}

function playMine(onEnd?: () => void) {
  const t = myTakes()[idx];
  if (t) playBuffer(toBuffer(t), 0, t.length / audio().sampleRate, 1, onEnd);
}

async function startRecording(): Promise<{ stop: () => Promise<Float32Array> }> {
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: true, autoGainControl: true } });
  const ctx = audio();
  await ctx.resume();
  const src = ctx.createMediaStreamSource(stream);
  const proc = ctx.createScriptProcessor(4096, 1, 1);
  const chunks: Float32Array[] = [];
  proc.onaudioprocess = (e) => chunks.push(new Float32Array(e.inputBuffer.getChannelData(0)));
  src.connect(proc);
  proc.connect(ctx.destination);
  return {
    stop: async () => {
      proc.disconnect();
      src.disconnect();
      stream.getTracks().forEach((t) => t.stop());
      const n = chunks.reduce((s, c) => s + c.length, 0);
      const out = new Float32Array(n);
      let o = 0;
      for (const c of chunks) {
        out.set(c, o);
        o += c.length;
      }
      return trim(out, ctx.sampleRate);
    },
  };
}

/** Cuts silence at both ends, keeping a short margin. */
function trim(x: Float32Array, sr: number): Float32Array {
  const win = Math.floor(sr * 0.03);
  let peak = 0;
  for (let i = 0; i < x.length; i++) peak = Math.max(peak, Math.abs(x[i]));
  const thr = peak * 0.08;
  const loud = (i: number) => {
    let m = 0;
    for (let j = i; j < Math.min(x.length, i + win); j++) m = Math.max(m, Math.abs(x[j]));
    return m > thr;
  };
  let a = 0;
  while (a < x.length && !loud(a)) a += win;
  let b = x.length - win;
  while (b > a && !loud(b)) b -= win;
  const pad = Math.floor(sr * 0.15);
  return x.slice(Math.max(0, a - pad), Math.min(x.length, b + win + pad));
}

/** Pitch (Hz, or 0 when unvoiced) every 20 ms, using normalised autocorrelation, then smoothed. */
function pitchTrack(x: Float32Array, sr: number): number[] {
  // Work at about 11 kHz: plenty for a voice and much faster.
  const step = Math.max(1, Math.round(sr / 11025));
  const y = new Float32Array(Math.floor(x.length / step));
  for (let i = 0; i < y.length; i++) y[i] = x[i * step];
  const fs = sr / step;
  const size = Math.round(fs * 0.04);
  const hop = Math.round(fs * 0.02);
  const minLag = Math.floor(fs / 600);
  const maxLag = Math.ceil(fs / 70);
  let peak = 0;
  for (let i = 0; i < y.length; i++) peak = Math.max(peak, Math.abs(y[i]));
  const raw: number[] = [];
  for (let s = 0; s + size + maxLag < y.length; s += hop) {
    let e0 = 0;
    for (let i = s; i < s + size; i++) e0 += y[i] * y[i];
    if (Math.sqrt(e0 / size) < peak * 0.08) {
      raw.push(0);
      continue;
    }
    const r: number[] = [];
    let best = 0;
    for (let lag = minLag; lag <= maxLag; lag++) {
      let c = 0;
      let el = 0;
      for (let i = s; i < s + size; i++) {
        c += y[i] * y[i + lag];
        el += y[i + lag] * y[i + lag];
      }
      const v = c / Math.sqrt(e0 * el + 1e-12);
      r.push(v);
      best = Math.max(best, v);
    }
    // First clear peak, which avoids octave errors.
    let lag = 0;
    for (let k = 1; k < r.length - 1; k++) {
      if (r[k] >= best * 0.88 && r[k] >= r[k - 1] && r[k] >= r[k + 1]) {
        lag = k + minLag;
        break;
      }
    }
    raw.push(best > 0.55 && lag ? fs / lag : 0);
  }
  // Median of 5 removes stray jumps; very short voiced bits are dropped.
  return raw.map((v, i) => {
    if (!v) return 0;
    const w = raw.slice(Math.max(0, i - 2), i + 3).filter((u) => u > 0).sort((a, b) => a - b);
    return w.length >= 3 ? w[Math.floor(w.length / 2)] : 0;
  });
}

function teacherPcm(i: number): Float32Array | null {
  if (!teacher) return null;
  const [a, b] = teacherSlice(i);
  const sr = teacher.sampleRate;
  const ch0 = teacher.getChannelData(0);
  const ch1 = teacher.numberOfChannels > 1 ? teacher.getChannelData(1) : ch0;
  const s = Math.floor(a * sr);
  const e = Math.min(ch0.length, Math.floor(b * sr));
  const out = new Float32Array(Math.max(0, e - s));
  for (let k = 0; k < out.length; k++) out[k] = (ch0[s + k] + ch1[s + k]) / 2;
  return trim(out, sr);
}

function drawGraph() {
  const cv = document.getElementById("tr-graph") as HTMLCanvasElement | null;
  if (!cv) return;
  const dpr = window.devicePixelRatio || 1;
  const w = cv.clientWidth;
  const h = cv.clientHeight;
  cv.width = w * dpr;
  cv.height = h * dpr;
  const g = cv.getContext("2d")!;
  g.scale(dpr, dpr);
  g.clearRect(0, 0, w, h);
  const css = getComputedStyle(document.documentElement);
  const muted = css.getPropertyValue("--muted").trim() || "#888";
  const primary = css.getPropertyValue("--primary").trim() || "#63f";

  const tp = teacherPcm(idx);
  const mine = myTakes()[idx];
  const series: { p: number[]; dur: number; color: string; width: number }[] = [];
  if (tp && teacher) series.push({ p: pitchTrack(tp, teacher.sampleRate), dur: tp.length / teacher.sampleRate, color: muted, width: 3 });
  if (mine) series.push({ p: pitchTrack(mine, audio().sampleRate), dur: mine.length / audio().sampleRate, color: primary, width: 2.5 });
  const maxDur = Math.max(1, ...series.map((s) => s.dur));
  const all = series.flatMap((s) => s.p.filter((v) => v > 0).map((v) => 12 * Math.log2(v / 110)));
  // Scale to the middle 90% of notes so a stray point doesn't flatten the curve.
  all.sort((a, b) => a - b);
  const q = (p: number) => all[Math.floor((all.length - 1) * p)];
  const lo = all.length ? q(0.05) - 2 : 0;
  const hi = all.length ? Math.max(q(0.95) + 2, lo + 6) : 24;

  g.strokeStyle = muted;
  g.globalAlpha = 0.2;
  g.lineWidth = 1;
  for (let k = 1; k < 4; k++) {
    g.beginPath();
    g.moveTo(0, (h * k) / 4);
    g.lineTo(w, (h * k) / 4);
    g.stroke();
  }
  g.globalAlpha = 1;
  for (const s of series) {
    g.strokeStyle = s.color;
    g.lineWidth = s.width;
    g.lineCap = "round";
    g.lineJoin = "round";
    g.beginPath();
    let pen = false;
    s.p.forEach((v, k) => {
      const x = ((k * 0.02) / maxDur) * (w - 8) + 4;
      if (v <= 0) {
        pen = false;
        return;
      }
      const y = Math.max(4, Math.min(h - 4, h - ((12 * Math.log2(v / 110) - lo) / (hi - lo)) * (h - 8) - 4));
      pen ? g.lineTo(x, y) : g.moveTo(x, y);
      pen = true;
    });
    g.stroke();
  }
  const fmt = (d: number) => `${d.toFixed(1)}s`;
  const info = document.getElementById("tr-len");
  if (info) {
    const t = series[0];
    const m = mine ? series[series.length - 1] : null;
    info.innerHTML = `<span class="k t"></span>Teacher ${t ? fmt(t.dur) : "–"} &nbsp; <span class="k m"></span>You ${m ? fmt(m.dur) : "not recorded"}`;
  }
}

/** 16-bit mono WAV of all recorded lines with short pauses between. */
function joinTakes(): Uint8Array {
  const sr = audio().sampleRate;
  const parts = myTakes().slice(0, lines().length) as Float32Array[];
  const gap = Math.floor(sr * GAP);
  const n = parts.reduce((s, p) => s + p.length + gap, 0);
  const buf = new ArrayBuffer(44 + n * 2);
  const v = new DataView(buf);
  const str = (o: number, t: string) => [...t].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)));
  str(0, "RIFF");
  v.setUint32(4, 36 + n * 2, true);
  str(8, "WAVE");
  str(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, sr, true);
  v.setUint32(28, sr * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  str(36, "data");
  v.setUint32(40, n * 2, true);
  let o = 44;
  for (const p of parts) {
    for (let i = 0; i < p.length; i++, o += 2) v.setInt16(o, Math.max(-1, Math.min(1, p[i])) * 0x7fff, true);
    o += gap * 2;
  }
  return new Uint8Array(buf);
}

export function renderTrainer(view: HTMLElement, ctx: Ctx, icons: { back: string; play: string }) {
  const L = lines();
  if (idx >= L.length) idx = L.length - 1;
  const line = L[idx];
  const t = myTakes();
  const done = t.slice(0, L.length).filter(Boolean).length;
  const borrowed = teacherLine(idx).borrowed;
  view.innerHTML = `
    <div class="head"><button id="tr-back" class="icon" aria-label="Back">${icons.back}</button><h1>Azan Trainer</h1></div>
    <div class="seg" role="tablist">
      <button role="tab" data-mode="0" class="${subuh ? "" : "on"}">Regular azan</button>
      <button role="tab" data-mode="1" class="${subuh ? "on" : ""}">Subuh azan</button>
    </div>
    <div class="field glass tr-card">
      <div class="tr-top"><span class="eyebrow">Line ${idx + 1} of ${L.length}</span><span class="eyebrow">${done}/${L.length} recorded</span></div>
      <div class="tr-ar" lang="ar">${line.ar}</div>
      <div class="tr-tr">${line.tr}</div>
      <div class="tr-mean">${ctx.malay ? line.ms : line.en}</div>
      ${borrowed ? `<small class="tr-note">The teacher's recording has no Subuh line, so you'll hear the tune of “Ḥayya ʿalal-falāḥ”. Recite these words to it.</small>` : ""}
      <canvas id="tr-graph" class="tr-graph" aria-label="Pitch of the teacher and of your recording"></canvas>
      <div id="tr-len" class="tr-len"></div>
      <div class="row tr-row">
        <button id="tr-listen" class="primary">${icons.play} Listen</button>
        <button id="tr-rec" class="rec">● Record</button>
        <button id="tr-mine" ${t[idx] ? "" : "disabled"}>${icons.play} Mine</button>
      </div>
      <div class="row tr-row">
        <button id="tr-compare" ${t[idx] ? "" : "disabled"}>Teacher, then me</button>
        <label class="tr-opt"><input type="checkbox" id="tr-loop" ${loop ? "checked" : ""}> Loop</label>
        <select id="tr-speed" aria-label="Teacher speed">
          ${[1, 0.75, 0.5].map((s) => `<option value="${s}" ${s === speed ? "selected" : ""}>${s}×</option>`).join("")}
        </select>
      </div>
      <div id="tr-msg" class="msg"></div>
    </div>
    <div class="tr-nav">
      <button id="tr-prev" class="icon" aria-label="Previous line" ${idx === 0 ? "disabled" : ""}>‹</button>
      <div class="dots">${L.map((_, i) => `<button class="dot ${i === idx ? "cur" : ""} ${t[i] ? "ok" : ""}" data-go="${i}" aria-label="Line ${i + 1}"></button>`).join("")}</div>
      <button id="tr-next" class="icon" aria-label="Next line" ${idx === L.length - 1 ? "disabled" : ""}>›</button>
    </div>
    <button id="tr-save" class="primary wide" ${done === L.length ? "" : "disabled"}>Save as my ${subuh ? "Subuh " : ""}azan</button>
    <p class="hint">${done === L.length ? "Saves your recording as the azan for " + (subuh ? "Subuh." : "all prayers.") : "Record every line to save your own azan."}</p>`;

  const rerender = () => renderTrainer(view, ctx, icons);
  const msg = (s: string, err = false) => {
    const m = document.getElementById("tr-msg");
    if (m) {
      m.textContent = s;
      m.className = err ? "msg err" : "msg";
    }
  };
  const $ = (id: string) => document.getElementById(id) as HTMLElement;

  $("tr-back").onclick = () => {
    stopSound();
    ctx.back();
  };
  view.querySelectorAll<HTMLButtonElement>("[data-mode]").forEach(
    (b) =>
      (b.onclick = () => {
        stopSound();
        subuh = b.dataset.mode === "1";
        rerender();
      }),
  );
  view.querySelectorAll<HTMLButtonElement>("[data-go]").forEach(
    (b) =>
      (b.onclick = () => {
        stopSound();
        idx = Number(b.dataset.go);
        rerender();
      }),
  );
  $("tr-prev").onclick = () => {
    stopSound();
    idx--;
    rerender();
  };
  $("tr-next").onclick = () => {
    stopSound();
    idx++;
    rerender();
  };
  ($("tr-loop") as HTMLInputElement).onchange = (e) => (loop = (e.target as HTMLInputElement).checked);
  ($("tr-speed") as HTMLSelectElement).onchange = (e) => (speed = Number((e.target as HTMLSelectElement).value));
  $("tr-listen").onclick = async () => {
    try {
      await audio().resume();
      await playTeacher();
      drawGraph();
    } catch (e) {
      msg("Couldn't play the teacher: " + e, true);
    }
  };
  $("tr-mine").onclick = () => playMine();
  $("tr-compare").onclick = async () => {
    const was = loop;
    loop = false;
    await playTeacher(() => setTimeout(() => playMine(), 400));
    loop = was;
  };
  $("tr-rec").onclick = async () => {
    const b = $("tr-rec");
    if (rec) {
      const r = rec;
      rec = null;
      const pcm = await r.stop();
      if (pcm.length < audio().sampleRate * 0.4) {
        msg("That was too short. Try again.", true);
        b.textContent = "● Record";
        b.classList.remove("live");
        return;
      }
      myTakes()[idx] = pcm;
      rerender();
      drawGraph();
      msg("Recorded. Compare the lines: grey is the teacher, colour is you.");
      return;
    }
    try {
      stopSound();
      rec = await startRecording();
      b.textContent = "■ Stop";
      b.classList.add("live");
      msg("Recording… recite the line, then press Stop.");
    } catch (e) {
      msg("The microphone isn't available. Allow microphone access for Azan and try again.", true);
      console.error(e);
    }
  };
  $("tr-save").onclick = async () => {
    try {
      const wav = joinTakes();
      await invoke("save_recorded_azan", wav, { headers: { slot: subuh ? "fajr" : "all" } });
      await ctx.onSaved();
      msg(`Saved. Your voice is now the azan for ${subuh ? "Subuh" : "all prayers"}.`);
    } catch (e) {
      msg("Couldn't save: " + e, true);
    }
  };
  loadTeacher()
    .then(drawGraph)
    .catch((e) => msg("Couldn't load the teacher: " + e, true));
}
