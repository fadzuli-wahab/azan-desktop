// Words of the azan, one entry per line as it is usually recited (each line is one breath).
export interface Line {
  ar: string;
  tr: string;
  en: string;
  ms: string;
}

const AKBAR: Line = { ar: "ٱللَّٰهُ أَكْبَرُ، ٱللَّٰهُ أَكْبَرُ", tr: "Allāhu akbar, Allāhu akbar", en: "Allah is the Greatest, Allah is the Greatest", ms: "Allah Maha Besar, Allah Maha Besar" };
const TAWHID: Line = { ar: "أَشْهَدُ أَنْ لَا إِلَٰهَ إِلَّا ٱللَّٰهُ", tr: "Ashhadu an lā ilāha illallāh", en: "I bear witness that there is no god but Allah", ms: "Aku bersaksi bahawa tiada Tuhan melainkan Allah" };
const RASUL: Line = { ar: "أَشْهَدُ أَنَّ مُحَمَّدًا رَسُولُ ٱللَّٰهِ", tr: "Ashhadu anna Muḥammadan rasūlullāh", en: "I bear witness that Muhammad is the Messenger of Allah", ms: "Aku bersaksi bahawa Nabi Muhammad pesuruh Allah" };
const SALAH: Line = { ar: "حَيَّ عَلَى ٱلصَّلَاةِ", tr: "Ḥayya ʿalaṣ-ṣalāh", en: "Come to prayer", ms: "Marilah menunaikan solat" };
const FALAH: Line = { ar: "حَيَّ عَلَى ٱلْفَلَاحِ", tr: "Ḥayya ʿalal-falāḥ", en: "Come to success", ms: "Marilah menuju kejayaan" };
const NAUM: Line = { ar: "ٱلصَّلَاةُ خَيْرٌ مِنَ ٱلنَّوْمِ", tr: "Aṣ-ṣalātu khairum minan-naum", en: "Prayer is better than sleep", ms: "Solat itu lebih baik daripada tidur" };
const LAILAHA: Line = { ar: "لَا إِلَٰهَ إِلَّا ٱللَّٰهُ", tr: "Lā ilāha illallāh", en: "There is no god but Allah", ms: "Tiada Tuhan melainkan Allah" };

/** 12 lines, or 14 for Subuh with "As-salatu khairum minan naum". */
export function azanLines(subuh: boolean): Line[] {
  return [AKBAR, AKBAR, TAWHID, TAWHID, RASUL, RASUL, SALAH, SALAH, FALAH, FALAH, ...(subuh ? [NAUM, NAUM] : []), AKBAR, LAILAHA];
}
