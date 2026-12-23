// Dua shown when the app starts, to read before work or study (Taha 20:25-28).
export const DUA = {
  title: "Before you start",
  ar: "رَبِّ اشْرَحْ لِي صَدْرِي ۝ وَيَسِّرْ لِي أَمْرِي ۝ وَاحْلُلْ عُقْدَةً مِّن لِّسَانِي ۝ يَفْقَهُوا قَوْلِي",
  tr: "Rabbish raḥ lī ṣadrī, wa yassir lī amrī, waḥlul ʿuqdatam min lisānī, yafqahū qawlī.",
  en: "My Lord, open my heart for me, make my task easy for me, and loosen the knot from my tongue, so that they understand my words.",
  ms: "Ya Tuhanku, lapangkanlah dadaku, mudahkanlah urusanku, dan lepaskanlah kekakuan lidahku, supaya mereka faham perkataanku.",
  source: "Surah Taha 20:25-28",
};

export function duaCard(malay: boolean, logo: string) {
  return `<div class="card glass dua">
    <div class="dua-tag">${malay ? "Doa sebelum bekerja atau belajar" : "Dua before work or study"}</div>
    <div class="dua-ar" lang="ar" dir="rtl">${DUA.ar}</div>
    <div class="dua-tr">${DUA.tr}</div>
    <div class="dua-lang" role="group" aria-label="Meaning language"><button data-lang="ms" class="${malay ? "on" : ""}">Melayu</button><button data-lang="en" class="${malay ? "" : "on"}">English</button></div>
    <div class="dua-mean" id="dua-mean">${malay ? DUA.ms : DUA.en}</div>
    <button id="dua-play" class="dua-play">▶ Listen</button>
    <div class="dua-src">${DUA.source}</div>
    <div class="row"><button id="dua-close" class="primary">Bismillah</button></div>
    <small class="dua-foot">You can turn this off in Settings.</small>
    <small class="dua-credit">Recitation: Aaqib Azeez (CC0, Wikimedia Commons)</small>
    ${logo}
  </div>`;
}
