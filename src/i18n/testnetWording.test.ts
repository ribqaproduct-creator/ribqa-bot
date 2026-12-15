import { afterEach, describe, expect, it } from "vitest";
import { TESTNET_KEEP_KEYS, setTestnetWording, testnetWording, toTestnetWording } from "./testnetWording";
import en from "./locales/en/en.json";
import tr from "./locales/tr/tr.json";
import es from "./locales/es/es.json";
import ptBR from "./locales/pt-BR/pt-BR.json";
import hi from "./locales/hi/hi.json";
import id from "./locales/id/id.json";
import vi from "./locales/vi/vi.json";
import ru from "./locales/ru/ru.json";
import de from "./locales/de/de.json";

afterEach(() => setTestnetWording(false));

const LOCALES: Record<string, unknown> = { en, tr, es, "pt-BR": ptBR, hi, id, vi, ru, de };

/** Every string of a locale file, by its dotted key. */
function flatten(o: unknown, prefix = "", out: [string, string][] = []): [string, string][] {
  if (typeof o === "string") out.push([prefix, o]);
  else if (o && typeof o === "object")
    for (const [k, v] of Object.entries(o)) flatten(v, prefix ? `${prefix}.${k}` : k, out);
  return out;
}

/**
 * "real money / order / position / account / exchange / fill / trade" and the
 * labels built on them, per language. Written apart from the rules so a rule
 * that misses a form fails here.
 */
const REAL_PHRASE: Record<string, RegExp> = {
  en: /\breal\b/i,
  tr: /gerçek (?:para|(?:bir |tek )?(?:emir|emri|pozisyon|giriş|borsa|dolum|miktar|fiyat|hesab|işlem(?! geçmiş| sonuc)))|\(gerçek\)|^gerçek ve /iu,
  es: /(?:órdenes|orden|posición|posiciones|entradas?|ejecución|ejecuciones|cuenta|operación|cantidad|precio|dinero)(?: de mercado)? real(?:es)?(?![\p{L}])|\(real\)|^real vs /iu,
  "pt-BR":
    /(?:ordem|ordens|posição|posições|entradas?|execução|execuções|conta|operação|qtd\.|preço|dinheiro)(?: a mercado)? rea(?:l|is)(?![\p{L}])|\(real\)|^real vs /iu,
  hi: /असली (?:पैस|reduce-only|ऑर्डर|पोज़िशन|एंट्री|फ़िल|मात्रा|कीमत|ट्रेड|एक्सचेंज|बनाम)|\(असली\)/u,
  id: /(?:uang|order|posisi|entri|akun exchange|fill|eksekusi|trade|reduce-only) (?:nyata|sungguhan|asli)|posisi nyatanya|^(?:jumlah|harga) nyata$|\(nyata\)|^nyata vs /iu,
  vi: /(?:tiền|lệnh|vị thế|tài khoản sàn|giá khớp|reduce-only|giao dịch) thật|^(?:khối lượng|giá) thật$|\(thật\)|^thật và /iu,
  ru: /реальн\S*\s+(?:рыночн\S*\s+)?(?:деньг|средств|ордер|позици|вход|исполнени|сделк|аккаунт|объём)|^реальн\S* (?:и симул|цена)|\(реальный\)/iu,
  // Any "echt…" word but "Echtzeit" (real time): German uses "echt" only for real money and real trading.
  de: /(?<![\p{L}])echt(?!zeit)/iu,
};

describe("testnet wording", () => {
  it("is off by default: production text is unchanged", () => {
    expect(toTestnetWording("This bot is on real money", "en")).toBe("This bot is on real money");
  });

  it("rewrites real money in every language on the TESTNET build", () => {
    setTestnetWording(true);
    const cases: [string, string, string][] = [
      ["en", "This bot is on real money. Real money: Futures", "This bot is on testnet money. Testnet money: Futures"],
      ["tr", "Gerçek para verisi · gerçek parayla işlem · gerçek paraya ayarlı", "Test parası verisi · test parasıyla işlem · test parasına ayarlı"],
      ["tr", "Gerçek paradaki botlar · gerçek paradayken", "Test parasındaki botlar · test parasındayken"],
      ["es", "Dinero real · con dinero real", "Dinero de testnet · con dinero de testnet"],
      ["pt-BR", "Dinheiro real na conta", "Dinheiro de testnet na conta"],
      ["hi", "असली पैसे से ट्रेड", "टेस्टनेट पैसे से ट्रेड"],
      ["id", "Uang nyata di Binance, uang sungguhan", "Uang testnet di Binance, uang testnet"],
      ["vi", "Tiền thật trên sàn, tiền thật", "Tiền testnet trên sàn, tiền testnet"],
      ["ru", "Реальные деньги · торговал реальными деньгами", "Тестовые деньги · торговал тестовыми деньгами"],
      ["de", "Echtgeld: nur Futures · mit Echtgeld handeln", "Testnet-Geld: nur Futures · mit Testnet-Geld handeln"],
      ["de", "eine echte Position · einen echten Einstieg · ECHTE Orders", "eine Testnet-Position · einen Testnet-Einstieg · TESTNET-Orders"],
    ];
    for (const [lng, src, want] of cases) expect(toTestnetWording(src, lng)).toBe(want);
  });

  it("rewrites the Exchange zone line and the Live panel labels", () => {
    setTestnetWording(true);
    const cases: [string, string, string][] = [
      ["en", "positions.realZone", "Testnet exchange account: actions place testnet orders"],
      ["en", "strategy.live.title", "Testnet money"],
      ["en", "strategy.live.realQty", "Testnet position"],
      ["en", "strategy.live.fills", "Testnet fills"],
      ["en", "positions.closeLiveBody", "Sends a TESTNET reduce-only market order"],
      ["en", "dashboard.exchangeAccount", "Exchange account (testnet)"],
      ["tr", "positions.realZone", "Test ağındaki borsa hesabı: işlemler test ağındaki emir verir"],
      ["es", "positions.realZone", "Cuenta de testnet del exchange: las acciones envían órdenes de testnet"],
      ["pt-BR", "positions.realZone", "Conta de testnet da corretora: as ações enviam ordens de testnet"],
      ["hi", "positions.realZone", "टेस्टनेट एक्सचेंज खाता: कार्रवाई टेस्टनेट ऑर्डर देती है"],
      ["id", "positions.realZone", "Akun exchange testnet: aksi mengirim order testnet"],
      ["vi", "positions.realZone", "Tài khoản sàn testnet: thao tác sẽ đặt lệnh testnet"],
      ["ru", "positions.realZone", "Тестовый аккаунт биржи: действия отправляют тестовые ордера"],
      ["ru", "strategy.live.realQty", "Тестовая позиция"],
      ["de", "positions.realZone", "Testnet-Börsenkonto: Aktionen platzieren Testnet-Orders"],
      ["de", "strategy.live.title", "Testnet-Geld"],
      ["de", "strategy.live.realQty", "Testnet-Position"],
      ["de", "strategy.live.fills", "Testnet-Ausführungen"],
      ["de", "positions.closeLiveBody", "Sendet eine reduce-only-Market-Order im Testnet"],
      ["de", "dashboard.exchangeAccount", "Börsenkonto (Testnet)"],
      ["de", "strategy.tabs.real", "Testnet vs. Simulation"],
    ];
    for (const [lng, key, want] of cases) {
      const src = Object.fromEntries(flatten(LOCALES[lng]))[key];
      expect(toTestnetWording(src, lng, key), `${lng} ${key}`).toContain(want);
    }
  });

  it("keeps Live-mode names, live prices and true range as they are", () => {
    setTestnetWording(true);
    expect(toTestnetWording("Ningún bot real en marcha. Arranca un bot en modo Real", "es")).toBe(
      "Ningún bot real en marcha. Arranca un bot en modo Real",
    );
    expect(toTestnetWording("Bot thật đang chạy · theo giá thật", "vi")).toBe("Bot thật đang chạy · theo giá thật");
    expect(toTestnetWording("Bot nyata berjalan", "id")).toBe("Bot nyata berjalan");
    expect(toTestnetWording("ortalama gerçek aralığı", "tr")).toBe("ortalama gerçek aralığı");
    expect(toTestnetWording("выберите реальный режим", "ru")).toBe("выберите реальный режим");
    expect(toTestnetWording("Starten Sie einen Bot im Live-Modus · Echtzeitkurs", "de")).toBe(
      "Starten Sie einen Bot im Live-Modus · Echtzeitkurs",
    );
  });

  for (const [lng, locale] of Object.entries(LOCALES)) {
    const strings = flatten(locale);

    it(`${lng}: wording ON leaves no real order/position/account/exchange/fill/trade/money phrase`, () => {
      setTestnetWording(true);
      const left = strings
        .filter(([key]) => !TESTNET_KEEP_KEYS.has(key))
        .map(([key, value]) => [key, toTestnetWording(value, lng, key)])
        .filter(([, out]) => REAL_PHRASE[lng].test(out));
      expect(left).toEqual([]);
    });

    it(`${lng}: wording OFF returns every string unchanged`, () => {
      setTestnetWording(false);
      const changed = strings.filter(([key, value]) => toTestnetWording(value, lng, key) !== value);
      expect(changed).toEqual([]);
    });

    it(`${lng}: the kept keys stay as written with wording ON`, () => {
      setTestnetWording(true);
      const kept = strings.filter(([key]) => TESTNET_KEEP_KEYS.has(key));
      for (const [key, value] of kept) expect(toTestnetWording(value, lng, key)).toBe(value);
    });
  }

  it("every kept key exists in the English locale", () => {
    const keys = new Set(flatten(en).map(([k]) => k));
    expect([...TESTNET_KEEP_KEYS].filter((k) => !keys.has(k))).toEqual([]);
  });

  it("the i18next post-processor skips kept keys, also with a namespace or a key list", () => {
    setTestnetWording(true);
    const run = (key: string | string[]) =>
      testnetWording.process("not to a real account", key, { lng: "en" }, {} as never);
    expect(run("app.sandboxTooltip")).toBe("not to a real account");
    expect(run("translation:app.sandboxTooltip")).toBe("not to a real account");
    expect(run(["app.sandboxTooltip"])).toBe("not to a real account");
    expect(run("positions.realZone")).toBe("not to a testnet account");
  });
});
