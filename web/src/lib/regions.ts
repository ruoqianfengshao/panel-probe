export interface Region {
  code: string;
  name: string;
  flag: string;
}

const ISO_REGION_CODES = `
AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ
CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO
FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE
JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO
MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW
PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM
TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW XK
`.trim().split(/\s+/);

const REGION_ALIASES: Record<string, string> = {
  UK: 'GB',
  EL: 'GR',
};

let displayNames: any = null;
try {
  const Ctor = (Intl as any).DisplayNames;
  if (typeof Ctor === 'function') {
    displayNames = new Ctor(['zh-CN'], { type: 'region' });
  }
} catch {
  displayNames = null;
}

export function normalizeRegionCode(raw: string): string {
  const upper = String(raw || '').trim().toUpperCase();
  return REGION_ALIASES[upper] || upper;
}

export function regionFlag(raw: string): string {
  const code = normalizeRegionCode(raw);
  if (!/^[A-Z]{2}$/.test(code)) return '';
  return [...code]
    .map((ch) => String.fromCodePoint(0x1f1e6 + ch.charCodeAt(0) - 65))
    .join('');
}

export function regionName(raw: string): string {
  const code = normalizeRegionCode(raw);
  if (!code) return '';
  return displayNames?.of(code) || code;
}

export function regionLabel(raw: string): string {
  const code = normalizeRegionCode(raw);
  const flag = regionFlag(code);
  const name = regionName(code);
  return `${flag} ${name} (${code})`.trim();
}

export const REGIONS: Region[] = ISO_REGION_CODES.map((code) => ({
  code,
  name: regionName(code),
  flag: regionFlag(code),
})).sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'));
