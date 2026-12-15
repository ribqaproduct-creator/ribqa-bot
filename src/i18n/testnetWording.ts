import type { PostProcessorModule } from "i18next";

/**
 * The TESTNET build trades on the exchange's test network: no text there may
 * say "real money", "real order", "real position", "real account" and so on.
 * This i18next post-processor rewrites those phrases, per language, into
 * testnet wording once `setTestnetWording(true)` runs (after app_info names
 * the TESTNET bundle). The production build never turns it on, so its text is
 * unchanged.
 *
 * Live-mode names ("bot real", "chế độ Thật", "реальный режим") are left as
 * they are: they name the Live mode, which the TESTNET build also has.
 */
type Rule = [RegExp, (m: string, ...g: string[]) => string];

const up = (first: string, word: string) => (first === first.toUpperCase() ? word[0].toUpperCase() + word.slice(1) : word);

/** "real" / "Real" / "REAL" -> the same case of `word`. */
const sameCase = (src: string, word: string) =>
  src.length > 1 && src === src.toUpperCase() ? word.toUpperCase() : up(src[0], word);

/** Turkish case suffixes after "gerçek para" and the same case on "test parası". */
const TR_SUFFIX: Record<string, string> = {
  "": "sı",
  ya: "sına",
  yla: "sıyla",
  nın: "sının",
  da: "sında",
  daki: "sındaki",
  dayken: "sındayken",
  dan: "sından",
  yı: "sını",
};

/** Turkish nouns that "gerçek" (real) qualifies in trading text; not "gerçek aralık" (true range) or "gerçek işlem geçmişi". */
const TR_NOUN = "(?:emir|emri|emirler|pozisyon|giriş|borsa|dolum|miktar|fiyat|işlem(?! geçmiş| sonuc))";

/** Not a letter after the match (JS `\b` does not know accented letters). */
const END = "(?![\\p{L}\\p{M}])";
/** Not a letter before the match. */
const START = "(?<![\\p{L}\\p{M}])";

export const TESTNET_RULES: Record<string, Rule[]> = {
  en: [
    [
      /\b(real|Real|REAL)(?=[ -](?:money|orders?|positions?|accounts?|exchange|fills?|trades?|trading|entr(?:y|ies)|qty|price|reduce-only|vs)\b)/g,
      (_m, r) => sameCase(r, "testnet"),
    ],
    [/\(real\)/g, () => "(testnet)"],
  ],
  tr: [
    [/([Gg])erçek para(yla|ya|nın|daki|dayken|dan|da|yı|)(?![a-zçğıöşü])/g, (_m, g, s) => up(g, "test para") + TR_SUFFIX[s]],
    [/\(gerçek\)/g, () => "(test ağı)"],
    [/([Gg])erçek ve (?=simülasyon)/g, (_m, g) => up(g, "test ağı ve ")],
    [new RegExp(`(bir|tek) gerçek (?=${TR_NOUN})`, "gu"), (_m, w) => `test ağındaki ${w} `],
    [/gerçek, (?=yalnızca)/g, () => "test ağında, "],
    [/GERÇEK (?=bir )/g, () => "TEST AĞINDAKİ "],
    [new RegExp(`([Gg])erçek (bir )?(?=${TR_NOUN})`, "gu"), (_m, g, b) => up(g, "test ağındaki ") + (b ?? "")],
  ],
  es: [
    [/([Dd])inero real\b/g, (_m, d) => `${d}inero de testnet`],
    [
      new RegExp(
        `${START}((?:[ÓóOo]rden(?:es)?(?: de mercado)?|[Pp]osici(?:ón|ones)|[Ee]ntradas?|[Ee]jecuci(?:ón|ones)|[Cc]uenta|[Oo]peraci(?:ón|ones)|[Cc]antidad|[Pp]recio)) (real(?:es)?|REAL)${END}`,
        "gu",
      ),
      (_m, n, r) => `${n} de ${r === "REAL" ? "TESTNET" : "testnet"}`,
    ],
    [/^Real vs /g, () => "Testnet vs "],
    [/\(real\)/g, () => "(testnet)"],
  ],
  "pt-BR": [
    [/([Dd])inheiro real\b/g, (_m, d) => `${d}inheiro de testnet`],
    [
      new RegExp(
        `${START}((?:[Oo]rd(?:em|ens)(?: a mercado)?|[Pp]osiç(?:ão|ões)|[Ee]ntradas?|[Ee]xecuç(?:ão|ões)|[Cc]onta|[Oo]peraç(?:ão|ões)|Qtd\\.|[Pp]reço)) (rea(?:l|is)|REAL)${END}`,
        "gu",
      ),
      (_m, n, r) => `${n} de ${r === "REAL" ? "TESTNET" : "testnet"}`,
    ],
    [/^Real vs /g, () => "Testnet vs "],
    [/\(real\)/g, () => "(testnet)"],
  ],
  // "असली" also names the Live mode ("असली ऑर्डर" = Live orders) and a track record; only trading nouns change.
  hi: [
    [/असली(?= (?:पैस|reduce-only|ऑर्डर|पोज़िशन|एंट्री|फ़िल|मात्रा|कीमत|ट्रेड|एक्सचेंज|बनाम))/g, () => "टेस्टनेट"],
    [/\(असली\)/g, () => "(टेस्टनेट)"],
  ],
  // "Bot nyata" names the Live mode; only trading nouns change.
  id: [
    [/([Uu])ang (?:nyata|sungguhan|asli)\b/g, (_m, u) => `${u}ang testnet`],
    [/\b([Pp])osisi nyatanya\b/g, (_m, p) => `${p}osisi testnet-nya`],
    [
      /\b((?:[Oo]rder|[Pp]osisi|[Ee]ntri|[Aa]kun exchange|fill|[Ee]ksekusi|trade|reduce-only)) (nyata|sungguhan|NYATA)\b/g,
      (_m, n, w) => `${n} ${w === "NYATA" ? "TESTNET" : "testnet"}`,
    ],
    [/^(Jumlah|Harga) nyata$/g, (_m, n) => `${n} testnet`],
    [/^Nyata vs /g, () => "Testnet vs "],
    [/\(nyata\)/g, () => "(testnet)"],
  ],
  // "Bot thật" and "chế độ Thật" name the Live mode and "giá thật" is the live price; only trading nouns change.
  vi: [
    [/([Tt])iền thật/g, (_m, t) => `${t}iền testnet`],
    [
      new RegExp(`${START}((?:[Ll]ệnh(?: vào)?|[Vv]ị thế|[Tt]ài khoản sàn|giá khớp|reduce-only|[Gg]iao dịch)) (thật|THẬT)${END}`, "gu"),
      (_m, n, w) => `${n} ${w === "THẬT" ? "TESTNET" : "testnet"}`,
    ],
    [/^(Khối lượng|Giá) thật$/g, (_m, n) => `${n} testnet`],
    [/^Thật và /g, () => "Testnet và "],
    [/\(thật\)/g, () => "(testnet)"],
  ],
  ru: [
    // Adjective before the noun; both stems are hard, so the ending carries over.
    [
      /([Рр])еальн(?=(?:ый|ая|ое|ые|ого|ой|ому|ую|ым|ом|ых|ыми)\s+(?:рыночн\S*\s+)?(?:деньг|средств|ордер|позици|вход|исполнени|сделк|аккаунт|объём|и\s+симул))/g,
      (_m, r) => (r === "Р" ? "Тестов" : "тестов"),
    ],
    [/РЕАЛЬН(ЫЙ|АЯ|ЫЕ)/g, (_m, e) => `ТЕСТОВ${e}`],
    [/^Реальная цена$/g, () => "Тестовая цена"],
    [/\(реальный\)/g, () => "(тестовый)"],
  ],
  // The Live mode is "Live" in German; "Echtgeld" and "echt" + a trading noun name real money only.
  de: [
    [/([Ee])chtgeld(?:es|s)?/g, () => "Testnet-Geld"],
    [new RegExp(`${START}([Ee])chte reduce-only-(\\S*?Order)${END}`, "gu"), (_m, _e, o) => `reduce-only-${o} im Testnet`],
    [
      new RegExp(
        `${START}(?:[Ee]cht|ECHT)(e|en|er|es|em|E|EN|ER|ES|EM) (?=(?:Orders?|Positionen|Position|Einstiegen|Einstiege|Einstieg|Ausführungen|Ausführung|Trades?|Handel|Börsenkonto|Konto|Börse|Menge|Preis)${END})`,
        "gu",
      ),
      (_m, e) => (e === e.toUpperCase() && e !== e.toLowerCase() ? "TESTNET-" : "Testnet-"),
    ],
    [new RegExp(`${START}Echte? vs\\.`, "gu"), () => "Testnet vs."],
    [/\(echt\)/g, () => "(Testnet)"],
  ],
};

/**
 * Texts that stay as written in the TESTNET build: they describe production,
 * another build or another venue, or use "real" in the sense of "actual".
 * Rewriting them would make them false.
 */
export const TESTNET_KEEP_KEYS: ReadonlySet<string> = new Set([
  // Where orders go: the target line is chosen from the venue's own setting.
  "app.sandboxTooltip",
  "bots.live.targetProduction",
  "bots.live.targetVenue",
  "bots.live.targetVenueSandbox",
  // Says testnet orders are not real money.
  "preflight.codes.testnet",
  // About bots and money from the LIVE (production) build.
  "bots.skipReasons.liveBotMapped",
  "strategy.notes.liveBuildRequired",
  "venues.tip.orders",
  // "real" = actual (risk, cost, loss), or paper versus real trading.
  "bots.sizing.cappedNote",
  "bots.position.riskCappedTooltip",
  "bots.position.stopAtBreakevenTooltip",
  "pnl.fundingMissingTip",
  "byt.text.farm_paper_simulated_v1",
  "terms.risk",
  "byt.about.simulations",
  // When each venue may trade real money: a production rule.
  "venues.note",
]);

let on = false;

export function testnetWordingOn(): boolean {
  return on;
}

const bareKey = (k: string) => {
  const i = k.indexOf(":");
  return i >= 0 ? k.slice(i + 1) : k;
};

function keptKey(key: string | string[] | undefined): boolean {
  if (key == null) return false;
  return (Array.isArray(key) ? key : [key]).some((k) => TESTNET_KEEP_KEYS.has(bareKey(k)));
}

/**
 * Rewrites one translated string for `lng` (an unknown language gets the
 * English rules). Unchanged while off and for the keys in TESTNET_KEEP_KEYS.
 */
export function toTestnetWording(value: string, lng: string | undefined, key?: string | string[]): string {
  if (!on || keptKey(key)) return value;
  const rules = TESTNET_RULES[lng ?? "en"] ?? TESTNET_RULES[(lng ?? "en").split("-")[0]] ?? TESTNET_RULES.en;
  return rules.reduce((v, [re, fn]) => v.replace(re, fn as (m: string, ...g: string[]) => string), value);
}

export const testnetWording: PostProcessorModule = {
  type: "postProcessor",
  name: "testnetWording",
  process: (value: string, key: string | string[], options: { lng?: string }, translator: { language?: string }) =>
    toTestnetWording(value, options?.lng ?? translator?.language, key),
};

/** Turns the wording on or off; the caller re-renders (i18n.changeLanguage). */
export function setTestnetWording(value: boolean): void {
  on = value;
}
