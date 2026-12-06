// Downloads the bundled data files:
//  1. MUIS prayer timetable (data.gov.sg collection 2312) -> src-tauri/resources/muis.csv
//  2. Aaqib Azeez adhan (Wikimedia Commons, CC BY-SA 4.0) -> src-tauri/resources/adhan.mp3
// Run with: node scripts/fetch-assets.mjs [--muis-only]
import { writeFileSync, existsSync, readFileSync } from "node:fs";

const COLLECTION = "2312";
const MUIS_OUT = "src-tauri/resources/muis.csv";
const AUDIO_OUT = "src-tauri/resources/adhan.mp3";
const AUDIO_URL =
  "https://upload.wikimedia.org/wikipedia/commons/7/7d/The_Adhan_-_Muslim_Call_to_Prayer_-_Aaqib_Azeez.mp3";
const UA = { "User-Agent": "azan-desktop-build/1.0 (GitHub Actions)" };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function getJson(url) {
  for (let attempt = 1; attempt <= 5; attempt++) {
    const res = await fetch(url, { headers: UA });
    if (res.ok) return res.json();
    console.warn(`${res.status} for ${url}, retry ${attempt}`);
    await sleep(attempt * 5000);
  }
  throw new Error(`Failed: ${url}`);
}

// MUIS publishes 12-hour times without AM/PM.
function to24(prayer, t) {
  let [h, m] = t.trim().split(":").map(Number);
  if (Number.isNaN(h) || Number.isNaN(m)) throw new Error(`Bad time ${t}`);
  if (prayer === "zohor") {
    if (h < 11) h += 12;
  } else if (["asar", "maghrib", "isyak"].includes(prayer)) {
    if (h < 12) h += 12;
  }
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

async function fetchMuis() {
  const meta = await getJson(
    `https://api-production.data.gov.sg/v2/public/api/collections/${COLLECTION}/metadata`,
  );
  const ids = meta.data.collectionMetadata.childDatasets;
  const rows = new Map();
  for (const id of ids) {
    await sleep(2000);
    const data = await getJson(
      `https://data.gov.sg/api/action/datastore_search?resource_id=${id}&limit=5000`,
    );
    for (const r of data.result.records) {
      const k = Object.fromEntries(Object.entries(r).map(([a, b]) => [a.toLowerCase(), b]));
      if (!k.date || !k.subuh) continue;
      const date = String(k.date).slice(0, 10);
      rows.set(
        date,
        [
          date,
          to24("subuh", k.subuh),
          to24("syuruk", k.syuruk),
          to24("zohor", k.zohor),
          to24("asar", k.asar),
          to24("maghrib", k.maghrib),
          to24("isyak", k.isyak),
        ].join(","),
      );
    }
    console.log(`Dataset ${id}: ${data.result.records.length} rows`);
  }
  const sorted = [...rows.keys()].sort();
  if (sorted.length < 300) throw new Error(`Only ${sorted.length} MUIS rows, refusing to write`);
  const csv = "date,fajr,sunrise,dhuhr,asr,maghrib,isha\n" + sorted.map((d) => rows.get(d)).join("\n") + "\n";
  const old = existsSync(MUIS_OUT) ? readFileSync(MUIS_OUT, "utf8") : "";
  writeFileSync(MUIS_OUT, csv);
  console.log(`MUIS: ${sorted.length} days, ${sorted[0]} to ${sorted.at(-1)}${old === csv ? " (unchanged)" : ""}`);
}

async function fetchAudio() {
  const res = await fetch(AUDIO_URL, { headers: UA });
  if (!res.ok) throw new Error(`Audio download failed: ${res.status}`);
  const buf = Buffer.from(await res.arrayBuffer());
  if (buf.length < 500_000) throw new Error(`Audio too small: ${buf.length} bytes`);
  writeFileSync(AUDIO_OUT, buf);
  console.log(`Audio: ${buf.length} bytes`);
}

await fetchMuis();
if (!process.argv.includes("--muis-only")) await fetchAudio();
