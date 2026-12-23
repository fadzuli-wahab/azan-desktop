// Downloads the bundled data files:
//  1. MUIS prayer timetable -> src-tauri/resources/muis.csv
//     data.gov.sg collection 2312 first, then the official PDFs on muis.gov.sg
//     for any later year that data.gov.sg does not have yet (needs pdftotext).
//  2. Aaqib Azeez adhan (Wikimedia Commons, CC BY-SA 4.0) -> src-tauri/resources/adhan.mp3
// Run with: node scripts/fetch-assets.mjs [--muis-only]
import { execFileSync } from "node:child_process";
import { writeFileSync, existsSync, readFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const COLLECTION = "2312";
const MUIS_PAGE = "https://www.muis.gov.sg/resources/islamic-calendar/";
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
  // Seen in the data: "5:44", "5 44", "5.44"
  const parts = String(t).trim().split(/[^0-9]+/).filter(Boolean).map(Number);
  if (parts.length < 2) throw new Error(`Bad time ${t}`);
  let [h, m] = parts;
  if (h > 23 || m > 59) throw new Error(`Bad time ${t}`);
  if (prayer === "zohor") {
    if (h < 11) h += 12;
  } else if (["asar", "maghrib", "isyak"].includes(prayer)) {
    if (h < 12) h += 12;
  }
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

// Accepts 2026-01-01, 1/1/2026, 01-01-2026, 1 Jan 2026
function normDate(v) {
  const s = String(v).trim();
  let m = s.match(/^(\d{4})-(\d{1,2})-(\d{1,2})/);
  if (m) return `${m[1]}-${m[2].padStart(2, "0")}-${m[3].padStart(2, "0")}`;
  m = s.match(/^(\d{1,2})[\/-](\d{1,2})[\/-](\d{4})$/);
  if (m) return `${m[3]}-${m[2].padStart(2, "0")}-${m[1].padStart(2, "0")}`;
  const d = new Date(s + " UTC");
  if (!Number.isNaN(d.getTime())) return d.toISOString().slice(0, 10);
  return null;
}

const isLeap = (y) => new Date(Date.UTC(y, 1, 29)).getUTCMonth() === 1;
const toMin = (t) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3));

/** Reads a MUIS yearly PDF (as pdftotext -layout output) into CSV rows by date. */
function parsePdfText(text, year) {
  const rows = new Map();
  for (const line of text.split("\n")) {
    const m = line.match(
      /(\d{1,2})\/(\d{1,2})\/(\d{4})\s+[A-Za-z]+\s+(\d{1,2}[ :.]+\d{2})\s+(\d{1,2}[ :.]+\d{2})\s+(\d{1,2}[ :.]+\d{2})\s+(\d{1,2}[ :.]+\d{2})\s+(\d{1,2}[ :.]+\d{2})\s+(\d{1,2}[ :.]+\d{2})/,
    );
    if (!m || Number(m[3]) !== year) continue;
    const date = `${m[3]}-${m[2].padStart(2, "0")}-${m[1].padStart(2, "0")}`;
    const names = ["subuh", "syuruk", "zohor", "asar", "maghrib", "isyak"];
    rows.set(date, [date, ...names.map((n, i) => to24(n, m[i + 4]))].join(","));
  }
  return rows;
}

/** A PDF is only trusted if it is a whole year that sits close to the known years. */
function checkYear(rows, year, known) {
  const want = isLeap(year) ? 366 : 365;
  if (rows.size !== want) throw new Error(`${year} PDF: ${rows.size} days, expected ${want}`);
  for (const [date, row] of rows) {
    const t = row.split(",").slice(1).map(toMin);
    if (t.some((v, i) => i && v <= t[i - 1])) throw new Error(`${year} PDF: times out of order: ${row}`);
    const ref = known.get(`${year - 1}${date.slice(4)}`);
    if (!ref) continue;
    const r = ref.split(",").slice(1).map(toMin);
    if (t.some((v, i) => Math.abs(v - r[i]) > 3)) throw new Error(`${year} PDF: ${row} too far from ${ref}`);
  }
}

async function addFromPdfs(rows) {
  const res = await fetch(MUIS_PAGE, { headers: UA });
  if (!res.ok) throw new Error(`${res.status} for ${MUIS_PAGE}`);
  const html = (await res.text()).replaceAll("\\u002F", "/").replaceAll("\\/", "/");
  const links = html.match(/https:\/\/isomer-user-content\.by\.gov\.sg\/[^"'<>\\]+?\.pdf/gi) ?? [];
  const lastYear = Math.max(...[...rows.keys()].map((d) => Number(d.slice(0, 4))));
  const pdfs = new Map();
  for (const url of links) {
    const m = decodeURIComponent(url).match(/prayer\s*timetable\s*(\d{4})/i);
    if (m && Number(m[1]) > lastYear) pdfs.set(Number(m[1]), url);
  }
  console.log(`MUIS PDFs after ${lastYear}: ${[...pdfs.keys()].join(", ") || "none"}`);
  for (const [year, url] of [...pdfs].sort((a, b) => a[0] - b[0])) {
    const pdf = await fetch(encodeURI(decodeURI(url)), { headers: UA });
    if (!pdf.ok) throw new Error(`${pdf.status} for ${url}`);
    const file = join(mkdtempSync(join(tmpdir(), "muis-")), `${year}.pdf`);
    writeFileSync(file, Buffer.from(await pdf.arrayBuffer()));
    const text = execFileSync("pdftotext", ["-layout", file, "-"], { encoding: "utf8" });
    const found = parsePdfText(text, year);
    try {
      checkYear(found, year, rows);
    } catch (e) {
      console.log(text.slice(0, 3000));
      throw e;
    }
    for (const [d, r] of found) rows.set(d, r);
    console.log(`MUIS PDF ${year}: ${found.size} days from ${url}`);
  }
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
      const date = normDate(k.date);
      if (!date) {
        console.warn(`Skipping row with date ${k.date}`);
        continue;
      }
      try {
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
      } catch (e) {
        console.warn(`Skipping ${date}: ${e.message}`);
      }
    }
    const ds = data.result.records.map((r) => normDate(r.Date ?? r.date)).filter(Boolean).sort();
    console.log(`Dataset ${id}: ${data.result.records.length} rows, ${ds[0]} to ${ds.at(-1)}, fields ${data.result.fields?.map((f) => f.id).join("|")}`);
  }
  // Keep days already published here (such as a year that came from a PDF) if
  // data.gov.sg does not have them yet. data.gov.sg wins where both exist.
  if (existsSync(MUIS_OUT)) {
    for (const line of readFileSync(MUIS_OUT, "utf8").trim().split("\n").slice(1)) {
      const d = line.slice(0, 10);
      if (!rows.has(d)) rows.set(d, line);
    }
  }
  let pdfError;
  try {
    await addFromPdfs(rows);
  } catch (e) {
    pdfError = e; // still save what data.gov.sg gave us, then fail loudly below
  }
  const sorted = [...rows.keys()].sort();
  if (sorted.length < 300) throw new Error(`Only ${sorted.length} MUIS rows, refusing to write`);
  const csv = "date,fajr,sunrise,dhuhr,asr,maghrib,isha\n" + sorted.map((d) => rows.get(d)).join("\n") + "\n";
  const old = existsSync(MUIS_OUT) ? readFileSync(MUIS_OUT, "utf8") : "";
  writeFileSync(MUIS_OUT, csv);
  console.log(`MUIS: ${sorted.length} days, ${sorted[0]} to ${sorted.at(-1)}${old === csv ? " (unchanged)" : ""}`);
  if (pdfError) throw pdfError;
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
