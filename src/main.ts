import { azanLines, type Line } from "./azan-text";
import { renderTrainer } from "./trainer";
import { renderSync } from "./sync";
import { DUA, duaCard } from "./dua";
import { TV, tvBackgroundRows, tvBridge, tvFocus, tvInit, tvKeepOn, tvRedraw } from "./tv";
import duaAudioUrl from "./assets/dua-taha-20-25-28.mp3";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import "@fontsource/manrope/400.css";
import "@fontsource/manrope/500.css";
import "@fontsource/manrope/600.css";
import "@fontsource/manrope/700.css";
import "@fontsource/manrope/800.css";
import "@fontsource/amiri/400.css";
import "@fontsource/inter/300.css";
import "@fontsource/inter/400.css";
import "@fontsource/inter/600.css";
import "@fontsource/space-grotesk/600.css";
import "@fontsource/cormorant-garamond/500.css";
import "@fontsource/cormorant-garamond/600.css";
import "@fontsource/source-sans-3/400.css";
import "@fontsource/source-sans-3/600.css";
import "@fontsource/fraunces/600.css";
import "@fontsource/lora/400.css";
import "@fontsource/lora/600.css";
import "./style.css";
import logoColor from "./assets/logo.png";
import logoWhite from "./assets/logo-white.png";
import { CITIES, cityFromTimeZone, madhabFor, methodFor } from "./cities";

type Key = "fajr" | "sunrise" | "dhuhr" | "asr" | "maghrib" | "isha";
const KEYS: Key[] = ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"];

interface Settings {
  location_mode: string;
  city: string;
  country: string;
  latitude: number;
  longitude: number;
  method: string;
  madhab: string;
  offsets: Record<Key, number>;
  azan_enabled: Record<Key, boolean>;
  volume: number;
  custom_audio: string | null;
  custom_audio_fajr: string | null;
  line_timings: Record<string, number[]>;
  popup: boolean;
  notifications: boolean;
  hijri_offset: number;
  names: string;
  use_24h: boolean;
  theme: string;
  muted_date: string | null;
  first_run_done: boolean;
  dua_on_start: boolean;
  tv_keep_on: boolean;
}
interface PrayerTime { key: Key; name: string; ts: number }
interface Overview {
  today: { date: string; source: string; estimated: boolean; prayers: PrayerTime[] };
  next: PrayerTime | null;
  now: number;
  playing: boolean;
  muted_today: boolean;
  muis_until: string | null;
}

const METHODS: [string, string, string][] = [
  ["MUIS", "MUIS (Singapore)", "MUIS"],
  ["JAKIM", "JAKIM (Malaysia)", "JAKIM"],
  ["KEMENAG", "KEMENAG (Indonesia)", "KEMENAG"],
  ["Makkah", "Umm al-Qura (Makkah)", "Umm al-Qura"],
  ["MWL", "Muslim World League", "MWL"],
  ["ISNA", "ISNA (North America)", "ISNA"],
  ["Egypt", "Egyptian General Authority", "Egyptian"],
  ["Karachi", "University of Karachi", "Karachi"],
  ["Turkey", "Diyanet (Turkey)", "Diyanet"],
  ["Dubai", "Dubai", "Dubai"],
  ["Qatar", "Qatar", "Qatar"],
  ["Kuwait", "Kuwait", "Kuwait"],
  ["Moonsighting", "Moonsighting Committee (UK)", "Moonsighting"],
  ["Tehran", "Tehran", "Tehran"],
];
const methodShort = (k: string) => METHODS.find((m) => m[0] === k)?.[2] ?? k;
const placeLabel = () => `${settings.city || "Custom location"} · ${methodShort(settings.method)}`;

/** In "detect automatically" mode, follow the computer's time zone. */
async function autoDetect() {
  if (settings.location_mode === "manual" || settings.location_mode === "custom") return;
  const c = cityFromTimeZone();
  if (!c || c[0] === settings.city) return;
  settings = await invoke<Settings>("save_settings", {
    settings: {
      ...settings, location_mode: "auto", city: c[0], country: c[1], latitude: c[2], longitude: c[3],
      method: methodFor(c[1]), madhab: madhabFor(c[1]),
    },
  });
}

const ICON = {
  pin: `<svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 21s-7-6.2-7-11a7 7 0 0 1 14 0c0 4.8-7 11-7 11z"/><circle cx="12" cy="10" r="2.5"/></svg>`,
  sound: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M19 5a10 10 0 0 1 0 14"/></svg>`,
  muted: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="m23 9-6 6"/><path d="m17 9 6 6"/></svg>`,
  small: (on: boolean) => `<svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5z"/>${on ? '<path d="M15.5 8.5a5 5 0 0 1 0 7"/>' : '<path d="m23 9-6 6"/><path d="m17 9 6 6"/>'}</svg>`,
  gear: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/></svg>`,
  back: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m15 18-6-6 6-6"/></svg>`,
  play: `<svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5z"/></svg>`,
  stop: `<svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>`,
};

const THEMES: [string, string][] = [
  ["kaca", "Kaca (glass)"],
  ["sejuk", "Sejuk (light, minimal)"],
  ["malam", "Malam (dark)"],
  ["zellige", "Zellige (green and gold)"],
  ["kampung", "Kampung (warm, classic)"],
];
const ARABIC: Record<Key, string> = { fajr: "الصبح", sunrise: "الشروق", dhuhr: "الظهر", asr: "العصر", maghrib: "المغرب", isha: "العشاء" };
const LOGO = `<img class="logo color" src="${logoColor}" alt="IslamicEvents.SG"><img class="logo white" src="${logoWhite}" alt="IslamicEvents.SG">`;

function applyTheme() {
  const t = THEMES.some(([k]) => k === settings.theme) ? settings.theme : "kaca";
  document.documentElement.dataset.theme = t;
  document.documentElement.dataset.layout = TV || t === "kaca" || t === "malam" ? "tiles" : "list";
}

const MALAY_MONTHS = ["Muharam", "Safar", "Rabiulawal", "Rabiulakhir", "Jamadilawal", "Jamadilakhir", "Rejab", "Syaaban", "Ramadan", "Syawal", "Zulkaedah", "Zulhijah"];

let settings: Settings;
let overview: Overview;
let tab = "today";
let now = Math.floor(Date.now() / 1000);
let playing = false;

const $ = <T extends HTMLElement>(sel: string) => document.querySelector(sel) as T;

/** Phone or tablet: no tray, no window buttons, no start-at-login. */
const MOBILE = TV || /Android|iPhone|iPad/i.test(navigator.userAgent);
document.documentElement.classList.toggle("mobile", MOBILE);
const DEVICE = TV ? "TV" : MOBILE ? "phone" : "computer";

/** Phones hand out content links, not file paths, so the page reads the file itself. */
function pickAudioFile(): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "audio/*,.mp3,.m4a,.wav";
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });
}
const view = $("#view");

function fmtTime(ts: number): string {
  return new Date(ts * 1000).toLocaleTimeString([], {
    hour: settings.use_24h ? "2-digit" : "numeric",
    minute: "2-digit",
    hour12: !settings.use_24h,
  });
}

/** Current time, large, with smaller seconds and AM/PM. */
function fmtClock(ts: number): string {
  const d = new Date(ts * 1000);
  const h = d.getHours();
  const mm = String(d.getMinutes()).padStart(2, "0");
  const ss = String(d.getSeconds()).padStart(2, "0");
  if (settings.use_24h) return `${String(h).padStart(2, "0")}:${mm}<span class="sec">:${ss}</span>`;
  return `${h % 12 || 12}:${mm}<span class="sec">:${ss} ${h < 12 ? "AM" : "PM"}</span>`;
}

/** "1h 12m 59s" style countdown. */
function fmtLeft(secs: number): string {
  secs = Math.max(0, secs);
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  return h > 0 ? `${h}h ${m}m ${s}s` : m > 0 ? `${m}m ${s}s` : `${s}s`;
}

function hijri(): string {
  const d = new Date(Date.now() + settings.hijri_offset * 86400000);
  try {
    const parts = new Intl.DateTimeFormat("en-u-ca-islamic-umalqura-nu-latn", {
      day: "numeric",
      month: "numeric",
      year: "numeric",
    }).formatToParts(d);
    const get = (t: string) => parseInt(parts.find((p) => p.type === t)?.value ?? "", 10);
    const [day, month, year] = [get("day"), get("month"), get("year")];
    if (!day || !month || !year) throw new Error("no hijri");
    if (settings.names !== "english") return `${day} ${MALAY_MONTHS[month - 1]} ${year}H`;
    return new Intl.DateTimeFormat("en-u-ca-islamic-umalqura", { day: "numeric", month: "long", year: "numeric" }).format(d);
  } catch {
    return "";
  }
}

function gregorian(): string {
  return new Date().toLocaleDateString([], { weekday: "long", day: "numeric", month: "long", year: "numeric" });
}

async function save(patch: Partial<Settings>) {
  settings = await invoke<Settings>("save_settings", { settings: { ...settings, ...patch } });
  await refresh();
}

async function refresh() {
  applyTheme();
  overview = await invoke<Overview>("get_overview");
  playing = overview.playing;
  render();
}

// ---------- Today ----------

function renderToday() {
  const next = overview.next;
  const place = placeLabel();
  const muted = overview.muted_today;
  view.innerHTML = `
    <div class="top">
      <div>${gregorian()}<br>${hijri()}</div>
      <div class="place">${ICON.pin} ${place}</div>
    </div>
    <section class="hero glass">
      <div class="eyebrow">Next prayer</div>
      <div class="name">${next ? `${next.name} @ ${fmtTime(next.ts)}<span class="ar" lang="ar">${ARABIC[next.key]}</span>` : "–"}</div>
      <div class="at">(${settings.city || "Custom location"})</div>
      <div class="eyebrow" style="margin-top:14px">Time now</div>
      <div class="count" id="clock">${fmtClock(now)}</div>
      <div class="left" id="count">${next ? `${next.name} in ${fmtLeft(next.ts - now)}` : ""}</div>
    </section>
    <div class="tiles">
      ${overview.today.prayers
        .map((p) => {
          const state = next && p.ts === next.ts ? "next" : p.ts < now ? "past" : "";
          const on = settings.azan_enabled[p.key];
          const what = p.key === "sunrise" ? "notification" : "azan";
          return `<button class="tile ${state} ${on ? "" : "off"}" data-key="${p.key}"
              aria-label="${p.name} ${fmtTime(p.ts)}, ${what} ${on ? "on" : "off"}. Click to turn ${on ? "off" : "on"}."
              title="Turn ${what} ${on ? "off" : "on"}">
            <span class="tbell">${ICON.small(on)}</span>
            <div class="tname">${p.name}<span class="ar" lang="ar">${ARABIC[p.key]}</span></div>
            <span class="dots"></span>
            <div class="ttime">${fmtTime(p.ts)}</div>
          </button>`;
        })
        .join("")}
    </div>
    <div class="hint ${overview.today.estimated ? "warn" : ""}">${overview.today.source}.${overview.today.estimated ? "" : TV ? " Press OK on a prayer to turn its azan on or off." : " Click a tile to turn its azan on or off."}</div>
    <div class="bar">
      <button id="mute" aria-label="${muted ? "Unmute azan for today" : "Mute azan for today"}">${muted ? ICON.muted + " Unmute" : ICON.sound + " Mute today"}</button>
      <button id="stop" class="primary" ${playing ? "" : "hidden"}>${ICON.stop} Stop azan</button>
      <span class="logo-wrap">${playing ? "" : LOGO}</span>
      <button id="settings" class="icon" aria-label="Settings">${ICON.gear}</button>
    </div>`;

  $("#stop").onclick = async () => {
    await invoke("stop_azan");
    playing = false;
    render();
  };
  $("#mute").onclick = async () => {
    await invoke("toggle_mute_today");
    settings = await invoke<Settings>("get_settings");
    await refresh();
  };
  $("#settings").onclick = () => go("settings");
  view.querySelectorAll<HTMLButtonElement>(".tile").forEach((b) => {
    b.onclick = () => {
      const key = b.dataset.key as Key;
      save({ azan_enabled: { ...settings.azan_enabled, [key]: !settings.azan_enabled[key] } });
    };
  });
}

function tickToday() {
  const c = document.getElementById("count");
  if (c && overview?.next) c.textContent = `${overview.next.name} in ${fmtLeft(overview.next.ts - now)}`;
  const k = document.getElementById("clock");
  if (k) k.innerHTML = fmtClock(now);
  const stop = document.getElementById("stop") as HTMLButtonElement | null;
  if (stop) stop.hidden = !playing;
}

// ---------- Settings ----------

async function renderSettings() {
  const autostart = await invoke<boolean>("get_autostart").catch(() => false);
  const auto = settings.location_mode !== "manual" && settings.location_mode !== "custom";
  const known = CITIES.some((c) => c[0] === settings.city);
  const names = settings.names === "english"
    ? { fajr: "Fajr", sunrise: "Sunrise", dhuhr: "Dhuhr", asr: "Asr", maghrib: "Maghrib", isha: "Isha" }
    : { fajr: "Subuh", sunrise: "Syuruk", dhuhr: "Zohor", asr: "Asar", maghrib: "Maghrib", isha: "Isyak" };

  view.innerHTML = `
    <div class="head"><button id="back" class="icon" aria-label="Back">${ICON.back}</button><h1>Settings</h1></div>
    <h2>Look</h2>
    <div class="field glass">
      <label>Design
        <select id="theme">${THEMES.map(([k, l]) => `<option value="${k}" ${k === (settings.theme || "kaca") ? "selected" : ""}>${l}</option>`).join("")}</select>
      </label>
    </div>

    <h2>Location</h2>
    <div class="field glass">
      <label>Location
        <select id="mode">
          <option value="auto" ${auto ? "selected" : ""}>Detect automatically</option>
          <option value="manual" ${!auto ? "selected" : ""}>Choose city</option>
        </select>
      </label>
      ${auto ? `<small>Using ${settings.city}, from your ${DEVICE}'s time zone.</small>` : `
      <label style="margin-top:8px">City
        <select id="city">
          ${CITIES.map((c) => `<option value="${c[0]}" ${c[0] === settings.city ? "selected" : ""}>${c[0]}, ${c[1]}</option>`).join("")}
          ${TV && known ? "" : `<option value="__other" ${known ? "" : "selected"}>Other (enter coordinates)</option>`}
        </select>
      </label>
      ${known ? "" : `
      <label style="margin-top:8px">Latitude <input type="number" step="0.0001" id="lat" value="${settings.latitude}"></label>
      <label style="margin-top:8px">Longitude <input type="number" step="0.0001" id="lng" value="${settings.longitude}"></label>
      <small>Find coordinates by right-clicking a place in Google Maps.</small>`}`}
    </div>
    <div class="field glass">
      <label>Method
        <select id="method">${METHODS.map(([k, l]) => `<option value="${k}" ${k === settings.method ? "selected" : ""}>${l}</option>`).join("")}</select>
      </label>
      <small>${settings.method === "MUIS"
        ? `Official MUIS timetable${overview.muis_until ? `, loaded up to ${overview.muis_until}` : ""}. The app downloads each new year's timetable when it is published. Until then it shows estimated times.`
        : "Set from your country. Change it to match your local mosque."}</small>
    </div>
    <div class="field glass">
      <label>Asar (mazhab)
        <select id="madhab">
          <option value="shafi" ${settings.madhab !== "hanafi" ? "selected" : ""}>Standard (Shafi'i, Maliki, Hanbali)</option>
          <option value="hanafi" ${settings.madhab === "hanafi" ? "selected" : ""}>Hanafi</option>
        </select>
      </label>
    </div>

    <h2>Adjust times (minutes)</h2>
    <div class="field glass">
      <div class="offsets">
        ${KEYS.map((k) => `<label>${names[k]} <input type="number" step="1" min="-30" max="30" data-offset="${k}" value="${settings.offsets[k] ?? 0}"></label>`).join("")}
      </div>
      <small>Add or subtract minutes to match your local mosque.${TV ? " Press left or right to change." : ""}</small>
    </div>
    <div class="field glass">
      <label>Hijri date
        <select id="hijri">
          ${[-2, -1, 0, 1, 2].map((v) => `<option value="${v}" ${v === settings.hijri_offset ? "selected" : ""}>${v > 0 ? "+" : ""}${v} day${Math.abs(v) === 1 ? "" : "s"}</option>`).join("")}
        </select>
      </label>
      <small>Shift the Hijri date if it differs from the local announcement.</small>
    </div>

    <h2>Azan</h2>
    <div class="field glass">
      <label>Volume <span id="volval">${Math.round(settings.volume * 100)}%</span></label>
      <input type="range" min="0" max="1" step="0.05" id="volume" value="${settings.volume}">
      <div class="row">
        <button id="test" class="primary">Play test</button>
      </div>
    </div>
    <div class="field glass">
      <label>Azan sound</label>
      ${audioSlot("all", "Other prayers", settings.custom_audio ? "Your recording" : "Aaqib Azeez (default)", !!settings.custom_audio)}
      ${audioSlot("fajr", "Subuh", settings.custom_audio_fajr ? "Your recording" : settings.custom_audio ? "Same as other prayers" : "Aaqib Azeez (default)", !!settings.custom_audio_fajr, "With “As-salatu khairum minan naum”. Optional.")}
      ${TV ? "" : `<button id="open-trainer" class="wide">🎙 Learn and record the azan (Azan Trainer)</button>
      <p class="hint" style="text-align:left">Only one recording? It plays for every prayer. While the azan plays, the pop-up shows the words and highlights each line.</p>`}
      <div id="audiomsg" class="msg"></div>
    </div>
    ${MOBILE ? "" : `<div class="field glass"><label>Bring window to front at prayer time <input type="checkbox" id="popup" ${settings.popup ? "checked" : ""}></label></div>`}
    ${TV ? tvBackgroundRows() : `<div class="field glass"><label>Show notifications <input type="checkbox" id="notif" ${settings.notifications ? "checked" : ""}></label></div>`}

    <h2>General</h2>
    ${TV ? `<div class="field glass"><label>Keep the screen on while Azan is open <input type="checkbox" id="keepon" ${settings.tv_keep_on ? "checked" : ""}></label><small>Use the TV as a prayer clock. When off, the TV’s own screensaver starts as usual.</small></div>` : ""}
    <div class="field glass"><label>Show a dua when the app starts <input type="checkbox" id="dua-start" ${settings.dua_on_start !== false ? "checked" : ""}></label></div>
    ${MOBILE ? "" : `<div class="field glass"><label>Start when computer starts <input type="checkbox" id="autostart" ${autostart ? "checked" : ""}></label></div>`}
    <div class="field glass">
      <label>Prayer names
        <select id="names">
          <option value="malay" ${settings.names !== "english" ? "selected" : ""}>Subuh, Zohor, Asar…</option>
          <option value="english" ${settings.names === "english" ? "selected" : ""}>Fajr, Dhuhr, Asr…</option>
        </select>
      </label>
    </div>
    <div class="field glass"><label>24-hour clock <input type="checkbox" id="h24" ${settings.use_24h ? "checked" : ""}></label></div>
    ${MOBILE ? "" : `<div class="row-btns" style="margin-top:16px">
      <button id="hide">Hide window</button>
      <button id="quit">Quit Azan</button>
    </div>`}
    <p class="version">Version ${__APP_VERSION__}</p>`;

  invoke<[string, number][]>("short_recordings")
    .then((short) => {
      for (const [slot, len] of short) {
        const note = document.createElement("div");
        note.className = "msg err";
        note.textContent = `This recording is only ${Math.round(len)} seconds long, so the default azan plays instead. Please choose the full recording.`;
        view.querySelector(`[data-import="${slot}"]`)?.closest(".slot")?.appendChild(note);
      }
    })
    .catch(() => {});

  const on = (id: string, ev: string, fn: (el: any) => void) => {
    const el = document.getElementById(id);
    if (el) el.addEventListener(ev, () => fn(el));
  };

  on("mode", "change", async (el) => {
    if (el.value === "auto") {
      settings = await invoke<Settings>("save_settings", { settings: { ...settings, location_mode: "auto", city: "" } });
      await autoDetect();
      await refresh();
    } else {
      save({ location_mode: "manual" });
    }
  });
  on("city", "change", (el) => {
    const c = CITIES.find((x) => x[0] === el.value);
    if (c) save({ city: c[0], country: c[1], latitude: c[2], longitude: c[3], method: methodFor(c[1]), madhab: madhabFor(c[1]) });
    else save({ city: "Custom location", country: "" , method: settings.method === "MUIS" ? "MWL" : settings.method });
  });
  on("lat", "change", (el) => {
    const v = parseFloat(el.value);
    if (v >= -90 && v <= 90) save({ latitude: v });
  });
  on("lng", "change", (el) => {
    const v = parseFloat(el.value);
    if (v >= -180 && v <= 180) save({ longitude: v });
  });
  on("method", "change", (el) => save({ method: el.value }));
  on("madhab", "change", (el) => save({ madhab: el.value }));
  view.querySelectorAll<HTMLInputElement>("[data-offset]").forEach((el) =>
    el.addEventListener("change", () => {
      const v = Math.max(-30, Math.min(30, parseInt(el.value || "0", 10) || 0));
      save({ offsets: { ...settings.offsets, [el.dataset.offset as Key]: v } });
    }),
  );
  on("hijri", "change", (el) => save({ hijri_offset: parseInt(el.value, 10) }));
  on("volume", "input", (el) => ($("#volval").textContent = `${Math.round(el.value * 100)}%`));
  on("volume", "change", (el) => save({ volume: parseFloat(el.value) }));
  const playTest = async (slot: string) => {
    try {
      await invoke("test_azan", { slot: slot === "all" ? null : slot });
      // Show the same pop-up as a real prayer time.
      playing = true;
      const n = overview?.next;
      const p = slot === "fajr" ? overview?.today.prayers.find((x) => x.key === "fajr") : n;
      showAlert(p ? p.name : "Test", p ? p.ts : now, (p?.key as Key) ?? "dhuhr");
    } catch (e) {
      showAudioMsg(String(e), true);
    }
  };
  on("test", "click", () => playTest("all"));
  on("open-trainer", "click", () => go("trainer"));
  view.querySelectorAll<HTMLButtonElement>("[data-sync]").forEach((b) => (b.onclick = () => go("sync-" + b.dataset.sync)));
  view.querySelectorAll<HTMLButtonElement>("[data-play]").forEach((b) => (b.onclick = () => playTest(b.dataset.play!)));
  view.querySelectorAll<HTMLButtonElement>("[data-import]").forEach(
    (b) =>
      (b.onclick = async () => {
        const slot = b.dataset.import!;
        if (MOBILE) {
          const f = await pickAudioFile();
          if (!f) return;
          try {
            showAudioMsg("Loading your recording…", false);
            const ext = (f.name.split(".").pop() || "mp3").toLowerCase();
            settings = await invoke<Settings>("import_audio_bytes", new Uint8Array(await f.arrayBuffer()), {
              headers: { slot: slot === "all" ? "all" : slot, ext },
            });
            await refresh();
            await analyseAndReport(slot);
          } catch (e) {
            showAudioMsg(String(e), true);
          }
          return;
        }
        const file = await open({ multiple: false, filters: [{ name: "Audio", extensions: ["mp3", "m4a", "wav"] }] });
        if (!file) return;
        try {
          settings = await invoke<Settings>("import_audio", { path: file, slot: slot === "all" ? null : slot });
          await refresh();
          await analyseAndReport(slot);
        } catch (e) {
          showAudioMsg(String(e), true);
        }
      }),
  );
  view.querySelectorAll<HTMLButtonElement>("[data-reset]").forEach(
    (b) =>
      (b.onclick = async () => {
        settings = await invoke<Settings>("reset_audio", { slot: b.dataset.reset === "all" ? null : b.dataset.reset });
        await refresh();
      }),
  );
  on("popup", "change", (el) => save({ popup: el.checked }));
  on("tv-exact", "click", () => tvBridge?.askExact());
  on("tv-overlay", "click", () => tvBridge?.askOverlay());
  on("keepon", "change", (el) => {
    tvKeepOn(el.checked);
    save({ tv_keep_on: el.checked });
  });
  on("notif", "change", (el) => save({ notifications: el.checked }));
  on("dua-start", "change", (el) => save({ dua_on_start: el.checked }));
  on("autostart", "change", async (el) => {
    el.checked = await invoke<boolean>("set_autostart", { on: el.checked }).catch((e) => {
      console.error(e);
      return !el.checked;
    });
  });
  on("theme", "change", (el) => save({ theme: el.value }));
  on("names", "change", (el) => save({ names: el.value }));
  on("h24", "change", (el) => save({ use_24h: el.checked }));
  on("hide", "click", () => invoke("hide_window"));
  on("back", "click", () => go("today"));
  on("about", "click", () => go("about"));
  on("quit", "click", () => invoke("quit_app"));
}

/** Finds the lines in a new recording and says whether the words will follow it. */
async function analyseAndReport(slot: string) {
  const what = slot === "fajr" ? "Subuh azan" : "azan";
  showAudioMsg(`Your ${what} is set. Analysing it so the words follow along…`);
  try {
    const a = await invoke<{ lines: number; confident: boolean; duration: number }>("analyse_azan", { slot });
    const len = `${Math.floor(a.duration / 60)}:${String(Math.round(a.duration % 60)).padStart(2, "0")}`;
    if (a.duration < 60) {
      showAudioMsg(
        `This recording is only ${len} long. A full azan is usually 2 to 5 minutes, so this may be a ringtone or a short cut. Please choose the full recording so the words can follow it.`,
        true,
      );
      return;
    }
    showAudioMsg(
      a.confident
        ? `✓ Found all ${a.lines} lines in your ${what} (${len}). Press Play to see the words follow it.`
        : `Your ${what} (${len}) is set, but the lines couldn't be matched reliably. Press “Sync the words” and tap once as each line begins.`,
      !a.confident,
    );
  } catch (e) {
    showAudioMsg(String(e), true);
  }
}

function synced(slot: string) {
  const f = slot === "fajr" ? settings.custom_audio_fajr : settings.custom_audio;
  return !!(f && settings.line_timings?.[f]);
}

function audioSlot(slot: string, title: string, status: string, custom: boolean, note = "") {
  return `<div class="slot">
      <div class="slot-head"><b>${title}</b><span>${status}</span></div>
      ${note ? `<small>${note}</small>` : ""}
      <div class="row">
        ${TV ? "" : `<button data-import="${slot}">Choose MP3…</button>`}
        <button data-play="${slot}" aria-label="Play ${title} azan">${ICON.play} Play</button>
        ${custom ? `<button data-reset="${slot}">Use default</button>` : ""}
      </div>
      ${custom && !TV ? `<div class="row"><button data-sync="${slot}">Sync the words${synced(slot) ? " ✓" : ""}</button></div>` : ""}
    </div>`;
}

function showAudioMsg(text: string, error = false) {
  const el = document.getElementById("audiomsg");
  if (el) {
    el.textContent = text;
    el.className = error ? "msg err" : "msg";
  }
}

// ---------- About ----------

async function renderAbout() {
  const version = await getVersion().catch(() => "");
  view.innerHTML = `
    <div class="head"><button id="back" class="icon" aria-label="Back">${ICON.back}</button><h1>About</h1></div>
    <div class="about field glass">
      <h2 style="margin-top:0">Azan ${version}</h2>
      <p>Prayer times and the call to prayer on your desktop. Free and open source (MIT licence).</p>
      <h2>Credits</h2>
      <p><b>Azan recording:</b> "The Adhan - Muslim Call to Prayer - Aaqib Azeez", uploaded by Atcovi,
        <a data-url="https://commons.wikimedia.org/wiki/File:The_Adhan_-_Muslim_Call_to_Prayer_-_Aaqib_Azeez.mp3">Wikimedia Commons</a>,
        licensed <a data-url="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>. Used unchanged.</p>
      <p><b>Singapore prayer times:</b> Muslim Prayer Timetable by Majlis Ugama Islam Singapura (MUIS), from
        <a data-url="https://data.gov.sg/collections/2312/view">data.gov.sg</a>, used under the
        <a data-url="https://data.gov.sg/open-data-licence">Singapore Open Data Licence</a>.</p>
      <p>To stay current, the app downloads the latest MUIS timetable from this app's GitHub page once a day. Nothing about you is sent.</p>
      <p><b>Other locations:</b> calculated with the <a data-url="https://github.com/insha/salah">salah</a> library (MIT), a Rust port of Adhan.</p>
      <p><b>Based on</b> <a data-url="https://github.com/apitlekays/Sajda">Sajda</a> by Hafiz Hanif (MIT licence).</p>
      <p>Made for <b>IslamicEvents.SG</b>.</p>
      <p>Fonts: Manrope, Inter, Space Grotesk, Cormorant Garamond, Source Sans 3, Fraunces, Lora and Amiri (SIL Open Font Licence). Built with <a data-url="https://tauri.app">Tauri</a>.</p>
    </div>`;
  $("#back").onclick = () => go("settings");
  view.querySelectorAll<HTMLAnchorElement>("a[data-url]").forEach((a) => {
    a.onclick = () => openUrl(a.dataset.url!);
  });
}

// ---------- Alert ----------

// Words of the azan, highlighted as they are recited.
let lyric: { lines: Line[]; starts: number[]; idx: number } | null = null;

async function loadLyrics(key: Key) {
  try {
    const t = await invoke<{ starts: number[]; subuh: boolean }>("azan_timing", { key });
    const lines = azanLines(t.subuh);
    if (t.starts.length !== lines.length) return;
    lyric = { lines, starts: t.starts, idx: -1 };
    const box = document.getElementById("lyrics");
    if (!box) return;
    const malay = settings.names !== "english";
    box.innerHTML = lines
      .map((l, i) => `<div class="ly" data-i="${i}"><div class="ly-ar" lang="ar">${l.ar}</div><div class="ly-tr">${l.tr}</div><div class="ly-mean">${malay ? l.ms : l.en}</div></div>`)
      .join("");
    box.classList.remove("hidden");
    document.getElementById("static-ar")?.classList.add("hidden");
  } catch (e) {
    console.error(e);
  }
}

function tickLyrics(elapsed: number | null) {
  if (!lyric || elapsed === null) return;
  let i = 0;
  while (i + 1 < lyric.starts.length && lyric.starts[i + 1] <= elapsed + 0.15) i++;
  if (i === lyric.idx) return;
  lyric.idx = i;
  const box = document.getElementById("lyrics");
  if (!box) return;
  box.querySelectorAll<HTMLElement>(".ly").forEach((el) => {
    const n = Number(el.dataset.i);
    el.classList.toggle("on", n === i);
    el.classList.toggle("done", n < i);
  });
  const cur = box.querySelector<HTMLElement>(`.ly[data-i="${i}"]`);
  if (cur) box.scrollTo({ top: cur.offsetTop - box.clientHeight / 2 + cur.clientHeight / 2, behavior: "smooth" });
}

function showAlert(name: string, ts: number, key: Key = "dhuhr") {
  lyric = null;
  const el = $("#alert");
  const place = settings.city;
  el.innerHTML = `
    <div class="card glass">
      <div style="display:flex;justify-content:space-between;align-items:center">
        <span class="eyebrow">Azan · ${fmtTime(ts)}</span>
        <span class="eq ${playing ? "" : "still"}" id="eq" aria-hidden="true"><span style="height:8px"></span><span style="height:16px;animation-delay:.2s"></span><span style="height:12px;animation-delay:.4s"></span><span style="height:18px;animation-delay:.1s"></span></span>
      </div>
      <div>
        <div class="title">It's time for ${name}</div>
        <div id="static-ar">
          <div class="arabic" lang="ar">حَيَّ عَلَى الصَّلَاة</div>
          <div class="sub">Come to prayer${place ? ` · ${place}` : ""}</div>
        </div>
      </div>
      <div id="lyrics" class="lyrics hidden" aria-live="polite"></div>
      <div class="row">
        <button id="alert-stop" class="primary">${ICON.stop} ${playing ? "Stop azan" : "Close"}</button>
        <button id="alert-mute" aria-label="Mute azan for today">${ICON.muted} Mute today</button>
      </div>
      ${LOGO}
    </div>`;
  el.classList.remove("hidden");
  $("#dua").classList.add("hidden");
  tvFocus();
  tvKeepOn(true);
  invoke("big_window", { big: true }).catch(() => {});
  if (playing) loadLyrics(key);
  const close = async () => {
    tvKeepOn(settings.tv_keep_on);
    lyric = null;
    await invoke("stop_azan");
    el.classList.add("hidden");
    invoke("big_window", { big: false }).catch(() => {});
    await refresh();
  };
  $("#alert-stop").onclick = close;
  $("#alert-mute").onclick = async () => {
    if (!overview.muted_today) await invoke("toggle_mute_today");
    settings = await invoke<Settings>("get_settings");
    await close();
  };
}

// ---------- main ----------

function render() {
  tvRedraw(draw);
}

function draw(): unknown {
  if (tab === "today") renderToday();
  else if (tab === "settings") return renderSettings();
  else if (tab === "sync-all" || tab === "sync-fajr")
    renderSync(view, { slot: tab === "sync-fajr" ? "fajr" : "all", malay: settings.names !== "english", back: () => go("settings"), onSaved: async () => {
      settings = await invoke<Settings>("get_settings");
    } }, ICON);
  else if (tab === "trainer")
    renderTrainer(view, { back: () => go("settings"), malay: settings.names !== "english", onSaved: async () => {
      settings = await invoke<Settings>("get_settings");
    } }, ICON);
  else return renderAbout();
}

function go(next: string) {
  tab = next;
  view.scrollTop = 0;
  render();
}

if (/Mac/i.test(navigator.userAgent)) document.documentElement.classList.add("mac");
document.addEventListener("contextmenu", (e) => e.preventDefault());
$("#tb-min").onclick = () => getCurrentWindow().minimize();
$("#tb-close").onclick = () => invoke("hide_window");

/** The startup dua card (Taha 20:25-28). */
function showDua() {
  const el = $("#dua");
  el.innerHTML = duaCard(settings.names !== "english", LOGO);
  el.classList.remove("hidden");
  tvFocus();
  invoke("big_window", { big: true }).catch(() => {});
  const audio = new Audio(duaAudioUrl);
  audio.volume = Math.min(1, Math.max(0, settings.volume ?? 0.8));
  const play = $("#dua-play");
  audio.onended = () => (play.textContent = "▶ Listen");
  play.onclick = () => {
    if (audio.paused) {
      audio.currentTime = 0;
      audio.play().catch(console.error);
      play.textContent = "■ Stop";
    } else {
      audio.pause();
      play.textContent = "▶ Listen";
    }
  };
  $("#dua-close").onclick = () => {
    audio.pause();
    el.classList.add("hidden");
    tvFocus();
    invoke("big_window", { big: false }).catch(() => {});
  };
  el.querySelectorAll<HTMLButtonElement>("[data-lang]").forEach(
    (b) =>
      (b.onclick = () => {
        el.querySelectorAll("[data-lang]").forEach((x) => x.classList.toggle("on", x === b));
        $("#dua-mean").textContent = b.dataset.lang === "ms" ? DUA.ms : DUA.en;
      }),
  );
}

/** The remote's Back button: closes the open card, or goes up one page. */
function back(): boolean {
  for (const [card, btn] of [["#alert", "#alert-stop"], ["#dua", "#dua-close"]]) {
    if (!$(card).classList.contains("hidden")) {
      $(btn).click();
      return true;
    }
  }
  if (tab === "today") return false;
  go("today");
  return true;
}

async function init() {
  tvInit(back);
  settings = await invoke<Settings>("get_settings");
  await autoDetect().catch(console.error);
  await refresh();
  tvKeepOn(settings.tv_keep_on);

  await listen<[number, boolean, number | null]>("tick", async (e) => {
    const [t, isPlaying, elapsed] = e.payload;
    tickLyrics(elapsed ?? null);
    now = t;
    const wasPlaying = playing;
    playing = isPlaying;
    if (overview?.next && now >= overview.next.ts) {
      await refresh();
    } else if (tab === "today") {
      tickToday();
    }
    if (wasPlaying && !playing) {
      const btn = document.getElementById("alert-stop");
      if (btn) btn.innerHTML = `${ICON.stop} Close`;
      document.getElementById("eq")?.classList.add("still");
      // Back to the main page 20 seconds after the azan finishes.
      setTimeout(async () => {
        const el = $("#alert");
        if (!playing && !el.classList.contains("hidden")) {
          await invoke("dismiss_alert");
          el.classList.add("hidden");
          tvKeepOn(settings.tv_keep_on);
          invoke("big_window", { big: false }).catch(() => {});
          await refresh();
        }
      }, 20000);
    }
  });
  await listen<{ key: Key; name: string; ts: number }>("prayer-alert", async (e) => {
    playing = true;
    showAlert(e.payload.name, e.payload.ts, e.payload.key);
  });
  await listen<Settings>("settings-changed", (e) => {
    settings = e.payload;
    applyTheme();
  });
  await listen("day-changed", () => refresh());
  // A TV opens the app at prayer time: the azan may have started before the page was ready.
  const alert = await invoke<{ key: Key; name: string; ts: number } | null>("get_alert").catch(() => null);
  if (alert) {
    playing = true;
    showAlert(alert.name, alert.ts, alert.key);
  } else if (settings.dua_on_start !== false) showDua();
  window.addEventListener("focus", async () => {
    await autoDetect().catch(console.error);
    await refresh();
  });
}

init();
