import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";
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

type Key = "fajr" | "sunrise" | "dhuhr" | "asr" | "maghrib" | "isha";
const KEYS: Key[] = ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"];

interface Settings {
  location_mode: "singapore" | "custom";
  city: string;
  latitude: number;
  longitude: number;
  method: string;
  madhab: string;
  offsets: Record<Key, number>;
  azan_enabled: Record<Key, boolean>;
  volume: number;
  custom_audio: string | null;
  popup: boolean;
  notifications: boolean;
  hijri_offset: number;
  names: string;
  use_24h: boolean;
  theme: string;
  muted_date: string | null;
  first_run_done: boolean;
}
interface PrayerTime { key: Key; name: string; ts: number }
interface Overview {
  today: { date: string; source: string; prayers: PrayerTime[] };
  next: PrayerTime | null;
  now: number;
  playing: boolean;
  muted_today: boolean;
  muis_until: string | null;
}

const CITIES: { name: string; lat: number; lng: number; method: string }[] = [
  { name: "Kuala Lumpur", lat: 3.139, lng: 101.6869, method: "Singapore" },
  { name: "Johor Bahru", lat: 1.4927, lng: 103.7414, method: "Singapore" },
  { name: "Jakarta", lat: -6.2088, lng: 106.8456, method: "Singapore" },
  { name: "Bandar Seri Begawan", lat: 4.9031, lng: 114.9398, method: "Singapore" },
  { name: "Makkah", lat: 21.3891, lng: 39.8579, method: "Makkah" },
  { name: "Madinah", lat: 24.5247, lng: 39.5692, method: "Makkah" },
  { name: "Dubai", lat: 25.2048, lng: 55.2708, method: "Dubai" },
  { name: "Doha", lat: 25.2854, lng: 51.531, method: "Qatar" },
  { name: "Istanbul", lat: 41.0082, lng: 28.9784, method: "Turkey" },
  { name: "Cairo", lat: 30.0444, lng: 31.2357, method: "Egypt" },
  { name: "Karachi", lat: 24.8607, lng: 67.0011, method: "Karachi" },
  { name: "London", lat: 51.5074, lng: -0.1278, method: "Moonsighting" },
  { name: "New York", lat: 40.7128, lng: -74.006, method: "ISNA" },
  { name: "Sydney", lat: -33.8688, lng: 151.2093, method: "MWL" },
];

const METHODS: [string, string][] = [
  ["Singapore", "Singapore / Malaysia / Indonesia (20°, 18°)"],
  ["MWL", "Muslim World League"],
  ["ISNA", "ISNA (North America)"],
  ["Moonsighting", "Moonsighting Committee"],
  ["Egypt", "Egyptian General Authority"],
  ["Makkah", "Umm al-Qura, Makkah"],
  ["Karachi", "University of Karachi"],
  ["Dubai", "Dubai"],
  ["Kuwait", "Kuwait"],
  ["Qatar", "Qatar"],
  ["Turkey", "Diyanet (Turkey)"],
  ["Tehran", "Tehran"],
];

const ICON = {
  pin: `<svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 21s-7-6.2-7-11a7 7 0 0 1 14 0c0 4.8-7 11-7 11z"/><circle cx="12" cy="10" r="2.5"/></svg>`,
  sound: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M19 5a10 10 0 0 1 0 14"/></svg>`,
  muted: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="m23 9-6 6"/><path d="m17 9 6 6"/></svg>`,
  small: (on: boolean) => `<svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4V5z"/>${on ? '<path d="M15.5 8.5a5 5 0 0 1 0 7"/>' : '<path d="m23 9-6 6"/><path d="m17 9 6 6"/>'}</svg>`,
  gear: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/></svg>`,
  back: `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m15 18-6-6 6-6"/></svg>`,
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
  document.documentElement.dataset.layout = t === "kaca" || t === "malam" ? "tiles" : "list";
}

const MALAY_MONTHS = ["Muharam", "Safar", "Rabiulawal", "Rabiulakhir", "Jamadilawal", "Jamadilakhir", "Rejab", "Syaaban", "Ramadan", "Syawal", "Zulkaedah", "Zulhijah"];

let settings: Settings;
let overview: Overview;
let tab = "today";
let now = Math.floor(Date.now() / 1000);
let playing = false;

const $ = <T extends HTMLElement>(sel: string) => document.querySelector(sel) as T;
const view = $("#view");

function fmtTime(ts: number): string {
  return new Date(ts * 1000).toLocaleTimeString([], {
    hour: settings.use_24h ? "2-digit" : "numeric",
    minute: "2-digit",
    hour12: !settings.use_24h,
  });
}

function fmtCountdown(secs: number): string {
  secs = Math.max(0, secs);
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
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
  const place = settings.location_mode === "singapore" ? "Singapore · MUIS" : settings.city || "Custom location";
  const muted = overview.muted_today;
  view.innerHTML = `
    <div class="top">
      <div>${gregorian()}<br>${hijri()}</div>
      <div class="place">${ICON.pin} ${place}</div>
    </div>
    <section class="hero glass">
      <div class="eyebrow">Next prayer</div>
      <div class="name">${next ? `${next.name}<span class="ar" lang="ar">${ARABIC[next.key]}</span>` : "–"}</div>
      <div class="count" id="count">${next ? fmtCountdown(next.ts - now) : "--:--"}</div>
      <div class="at">${next ? `at ${fmtTime(next.ts)}` : ""}</div>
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
    <div class="hint">${overview.today.source}. Click a tile to turn its azan on or off.</div>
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
  if (c && overview?.next) c.textContent = fmtCountdown(overview.next.ts - now);
  const stop = document.getElementById("stop") as HTMLButtonElement | null;
  if (stop) stop.hidden = !playing;
}

// ---------- Settings ----------

async function renderSettings() {
  const autostart = await isEnabled().catch(() => false);
  const custom = settings.location_mode === "custom";
  const names = settings.names === "english"
    ? { fajr: "Fajr", sunrise: "Sunrise", dhuhr: "Dhuhr", asr: "Asr", maghrib: "Maghrib", isha: "Isha" }
    : { fajr: "Subuh", sunrise: "Syuruk", dhuhr: "Zohor", asr: "Asar", maghrib: "Maghrib", isha: "Isyak" };

  view.innerHTML = `
    <div class="head"><button id="back" class="icon" aria-label="Back">${ICON.back}</button><h1>Settings</h1></div>
    <h2>Location</h2>
    <div class="field glass">
      <label>Times
        <select id="mode">
          <option value="singapore" ${!custom ? "selected" : ""}>Singapore (MUIS official)</option>
          <option value="custom" ${custom ? "selected" : ""}>Another city</option>
        </select>
      </label>
      ${!custom ? `<small>Official MUIS timetable${overview.muis_until ? ` included up to ${overview.muis_until}` : ""}. After that, times are calculated until an app update brings the new timetable.</small>` : ""}
    </div>
    ${custom ? `
    <div class="field glass">
      <label>City
        <select id="city">
          <option value="">Choose…</option>
          ${CITIES.map((c) => `<option ${c.name === settings.city ? "selected" : ""}>${c.name}</option>`).join("")}
          <option value="__other" ${CITIES.some((c) => c.name === settings.city) ? "" : "selected"}>Other (enter coordinates)</option>
        </select>
      </label>
      <label style="margin-top:8px">Latitude <input type="number" step="0.0001" id="lat" value="${settings.latitude}"></label>
      <label style="margin-top:8px">Longitude <input type="number" step="0.0001" id="lng" value="${settings.longitude}"></label>
      <small>Tip: find coordinates by right-clicking a place in Google Maps.</small>
    </div>
    <div class="field glass">
      <label>Method
        <select id="method">${METHODS.map(([k, l]) => `<option value="${k}" ${k === settings.method ? "selected" : ""}>${l}</option>`).join("")}</select>
      </label>
      <label style="margin-top:8px">Asr
        <select id="madhab">
          <option value="shafi" ${settings.madhab !== "hanafi" ? "selected" : ""}>Standard (Shafi'i, Maliki, Hanbali)</option>
          <option value="hanafi" ${settings.madhab === "hanafi" ? "selected" : ""}>Hanafi</option>
        </select>
      </label>
    </div>` : ""}

    <h2>Adjust times (minutes)</h2>
    <div class="field glass">
      <div class="offsets">
        ${KEYS.map((k) => `<label>${names[k]} <input type="number" step="1" min="-30" max="30" data-offset="${k}" value="${settings.offsets[k] ?? 0}"></label>`).join("")}
      </div>
      <small>Add or subtract minutes to match your local mosque.</small>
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
        <button id="stoptest">Stop</button>
      </div>
    </div>
    <div class="field glass">
      <label>Azan sound <span>${settings.custom_audio ? "Your own MP3" : "Aaqib Azeez (default)"}</span></label>
      <div class="row">
        <button id="import">Choose MP3…</button>
        ${settings.custom_audio ? `<button id="reset">Use default</button>` : ""}
      </div>
      <div id="audiomsg" class="msg"></div>
    </div>
    <div class="field glass"><label>Bring window to front at prayer time <input type="checkbox" id="popup" ${settings.popup ? "checked" : ""}></label></div>
    <div class="field glass"><label>Show notifications <input type="checkbox" id="notif" ${settings.notifications ? "checked" : ""}></label></div>

    <h2>Look</h2>
    <div class="field glass">
      <label>Design
        <select id="theme">${THEMES.map(([k, l]) => `<option value="${k}" ${k === (settings.theme || "kaca") ? "selected" : ""}>${l}</option>`).join("")}</select>
      </label>
    </div>

    <h2>General</h2>
    <div class="field glass"><label>Start when computer starts <input type="checkbox" id="autostart" ${autostart ? "checked" : ""}></label></div>
    <div class="field glass">
      <label>Prayer names
        <select id="names">
          <option value="malay" ${settings.names !== "english" ? "selected" : ""}>Subuh, Zohor, Asar…</option>
          <option value="english" ${settings.names === "english" ? "selected" : ""}>Fajr, Dhuhr, Asr…</option>
        </select>
      </label>
    </div>
    <div class="field glass"><label>24-hour clock <input type="checkbox" id="h24" ${settings.use_24h ? "checked" : ""}></label></div>
    <div class="row-btns" style="margin-top:16px">
      <button id="hide">Hide window</button>
      <button id="quit">Quit Azan</button>
    </div>`;

  const on = (id: string, ev: string, fn: (el: any) => void) => {
    const el = document.getElementById(id);
    if (el) el.addEventListener(ev, () => fn(el));
  };

  on("mode", "change", (el) => save({ location_mode: el.value }));
  on("city", "change", (el) => {
    const c = CITIES.find((x) => x.name === el.value);
    if (c) save({ city: c.name, latitude: c.lat, longitude: c.lng, method: c.method });
    else if (el.value === "__other") save({ city: "Custom location" });
  });
  on("lat", "change", (el) => {
    const v = parseFloat(el.value);
    if (v >= -90 && v <= 90) save({ latitude: v, city: "Custom location" });
  });
  on("lng", "change", (el) => {
    const v = parseFloat(el.value);
    if (v >= -180 && v <= 180) save({ longitude: v, city: "Custom location" });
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
  on("test", "click", () => invoke("test_azan").catch((e) => showAudioMsg(String(e), true)));
  on("stoptest", "click", () => invoke("stop_azan"));
  on("import", "click", async () => {
    const file = await open({ multiple: false, filters: [{ name: "Audio", extensions: ["mp3", "m4a", "wav"] }] });
    if (!file) return;
    try {
      settings = await invoke<Settings>("import_audio", { path: file });
      await refresh();
      showAudioMsg("Your azan is set. Press Play test to hear it.");
    } catch (e) {
      showAudioMsg(String(e), true);
    }
  });
  on("reset", "click", async () => {
    settings = await invoke<Settings>("reset_audio");
    await refresh();
  });
  on("popup", "change", (el) => save({ popup: el.checked }));
  on("notif", "change", (el) => save({ notifications: el.checked }));
  on("autostart", "change", async (el) => {
    try {
      el.checked ? await enable() : await disable();
    } catch (e) {
      console.error(e);
    }
    el.checked = await isEnabled().catch(() => el.checked);
  });
  on("theme", "change", (el) => save({ theme: el.value }));
  on("names", "change", (el) => save({ names: el.value }));
  on("h24", "change", (el) => save({ use_24h: el.checked }));
  on("hide", "click", () => invoke("hide_window"));
  on("back", "click", () => go("today"));
  on("about", "click", () => go("about"));
  on("quit", "click", () => invoke("quit_app"));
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

function showAlert(name: string, ts: number) {
  const el = $("#alert");
  const place = settings.location_mode === "singapore" ? "Singapore" : settings.city;
  el.innerHTML = `
    <div class="card glass">
      <div style="display:flex;justify-content:space-between;align-items:center">
        <span class="eyebrow">Azan · ${fmtTime(ts)}</span>
        <span class="eq ${playing ? "" : "still"}" id="eq" aria-hidden="true"><span style="height:8px"></span><span style="height:16px;animation-delay:.2s"></span><span style="height:12px;animation-delay:.4s"></span><span style="height:18px;animation-delay:.1s"></span></span>
      </div>
      <div>
        <div class="title">It's time for ${name}</div>
        <div class="arabic" lang="ar">حَيَّ عَلَى الصَّلَاة</div>
        <div class="sub">Come to prayer${place ? ` · ${place}` : ""}</div>
      </div>
      <div class="row">
        <button id="alert-stop" class="primary">${ICON.stop} ${playing ? "Stop azan" : "Close"}</button>
        <button id="alert-mute" aria-label="Mute azan for today">${ICON.muted} Mute today</button>
      </div>
      ${LOGO}
    </div>`;
  el.classList.remove("hidden");
  const close = async () => {
    await invoke("stop_azan");
    el.classList.add("hidden");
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
  if (tab === "today") renderToday();
  else if (tab === "settings") renderSettings();
  else renderAbout();
}

function go(next: string) {
  tab = next;
  view.scrollTop = 0;
  render();
}

document.addEventListener("contextmenu", (e) => e.preventDefault());

async function init() {
  settings = await invoke<Settings>("get_settings");
  await refresh();

  await listen<[number, boolean]>("tick", async (e) => {
    const [t, isPlaying] = e.payload;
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
    }
  });
  await listen<{ name: string; ts: number }>("prayer-alert", async (e) => {
    playing = true;
    showAlert(e.payload.name, e.payload.ts);
  });
  await listen<Settings>("settings-changed", (e) => {
    settings = e.payload;
    applyTheme();
  });
  await listen("day-changed", () => refresh());
  window.addEventListener("focus", () => refresh());
}

init();
