//! Masks likely secrets in Assistant chat text before it is sent to
//! OpenRouter or saved in the local conversation (`assistant.conversation`).
//! A user who pastes an exchange API key, secret or passphrase into the chat
//! keeps it only where they pasted it: the stored text and the model's copy
//! say MASK instead.
//!
//! What counts as a secret (no regex crate; a small scanner):
//! - a PEM private key block (`-----BEGIN ... PRIVATE KEY-----` to its END,
//!   or to the end of the text when the END line is missing);
//! - an `sk-` / `sk_` token of 20+ characters (OpenRouter, OpenAI and
//!   similar keys);
//! - a UUID (8-4-4-4-12 hex), the shape of OKX / Bitget / KuCoin API keys;
//! - a run of 32+ key characters (letters, digits, `+ / _ -`, trailing `=`)
//!   that looks random: its letters and digits switch class (lower, upper,
//!   digit) often, as hex, base64 and Binance's 64-char keys do, and words,
//!   slugs, URL paths and long plain numbers do not;
//! - the word after "passphrase", "password", "secret", "api key", "şifre",
//!   "parola", "api anahtarı" and the like: after `:` or `=` any value of 4+
//!   characters, otherwise a value of 6+ characters with a digit, a symbol or
//!   mixed case (so "the passphrase is required" stays as written). After a
//!   passphrase label also a long all-lowercase word that is no ordinary word
//!   ("my passphrase is" + eight letters or more).
//!
//! "Report a problem" refuses a text this changes (`app::report`), so an
//! ordinary sentence about keys must come out as it went in.
//!
//! Nothing here logs; the unmasked text is never written anywhere.

/// What a secret is replaced with (stored text; ASCII, not translated).
pub const MASK: &str = "[hidden key]";

const MIN_RANDOM_LEN: usize = 32;
const MIN_SK_LEN: usize = 20;

/// The text with every likely secret replaced by MASK.
pub fn mask_secrets(text: &str) -> String {
    let text = mask_pem(text);
    let text = mask_runs(&text);
    mask_after_keywords(&text)
}

// ------------------------------------------------------------------ PEM

fn mask_pem(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(begin) = rest.find("-----BEGIN ") {
        let after_begin = &rest[begin..];
        let Some(head_end) = after_begin[11..].find("-----").map(|i| i + 11 + 5) else { break };
        let label = &after_begin[11..head_end - 5];
        if !label.contains("PRIVATE KEY") {
            out.push_str(&rest[..begin + head_end]);
            rest = &rest[begin + head_end..];
            continue;
        }
        out.push_str(&rest[..begin]);
        out.push_str(MASK);
        let body = &after_begin[head_end..];
        let end = body.find("-----END ").and_then(|e| body[e + 9..].find("-----").map(|f| e + 9 + f + 5));
        match end {
            Some(e) => rest = &body[e..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------ token runs

fn is_run_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '_' | '-')
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Lower,
    Upper,
    Digit,
}

fn class(c: char) -> Option<Class> {
    if c.is_ascii_lowercase() {
        Some(Class::Lower)
    } else if c.is_ascii_uppercase() {
        Some(Class::Upper)
    } else if c.is_ascii_digit() {
        Some(Class::Digit)
    } else {
        None
    }
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts.iter().zip([8, 4, 4, 4, 12]).all(|(p, n)| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Random-looking: the letters and digits change class at least once every
/// four characters on average, and there are at least two classes.
fn looks_random(s: &str) -> bool {
    let classes: Vec<Class> = s.chars().filter_map(class).collect();
    if classes.len() < 24 {
        return false;
    }
    let switches = classes.windows(2).filter(|w| w[0] != w[1]).count();
    switches * 4 >= classes.len()
}

fn is_secret_run(run: &str) -> bool {
    let lower = run.to_ascii_lowercase();
    if (lower.starts_with("sk-") || lower.starts_with("sk_")) && run.len() >= MIN_SK_LEN {
        return true;
    }
    if is_uuid(run) {
        return true;
    }
    run.len() >= MIN_RANDOM_LEN && looks_random(run)
}

fn mask_runs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    let mut last = 0;
    while let Some((i, c)) = chars.next() {
        if !is_run_char(c) {
            continue;
        }
        let mut end = i + c.len_utf8();
        while let Some(&(j, d)) = chars.peek() {
            if !is_run_char(d) {
                break;
            }
            end = j + d.len_utf8();
            chars.next();
        }
        if is_secret_run(&text[i..end]) {
            // Base64 padding belongs to the secret.
            while let Some(&(j, '=')) = chars.peek() {
                end = j + 1;
                chars.next();
            }
            out.push_str(&text[last..i]);
            out.push_str(MASK);
            last = end;
        }
    }
    out.push_str(&text[last..]);
    out
}

// ------------------------------------------------------------------ keywords

/// Words that announce a secret value on their own (a prefix match, so
/// "şifrem", "şifresi", "passwords" count too).
const STRONG: [&str; 10] = ["passphrase", "password", "passwd", "secret", "apikey", "api_key", "api-key", "şifre", "parola", "sifre"];
/// Words that announce a key only after "api", "secret", "private", "gizli",
/// "özel", or with an explicit `:` / `=`.
const WEAK: [&str; 2] = ["key", "anahtar"];
const WEAK_LEADS: [&str; 6] = ["api", "secret", "private", "gizli", "özel", "ozel"];
/// Words that may stand between the keyword and its value.
const LINKS: [&str; 14] = ["is", "was", "are", "key", "anahtar", "anahtarı", "anahtarım", "şu", "şudur", "de", "da", "->", "=", ":"];

/// The labels whose value a person makes up, so it can be a plain word. An
/// exchange's own API key or secret never is.
const PHRASE: [&str; 7] = ["passphrase", "password", "passwd", "secret", "şifre", "sifre", "parola"];
/// Links that say "the value comes now".
const EQUALS: [&str; 6] = ["is", "was", "şu", "şudur", "->", "="];
const MIN_WORD_LINKED: usize = 8;
const MIN_WORD_ALONE: usize = 12;
const MIN_KEY_LETTERS: usize = 16;

/// Words that follow a label in ordinary sentences and are never its value.
const PLAIN: [&str; 54] = [
    "accepted", "binance", "bitget", "bybit", "case-sensitive", "changed", "correct", "different", "disabled", "empty", "enabled", "error",
    "expired", "failed", "field", "from", "have", "hidden", "incorrect", "invalid", "kucoin", "missing", "none", "null", "openrouter", "page",
    "plaintext", "read-only", "refused", "rejected", "required", "saved", "screen", "some", "stored", "telegram", "that", "then", "there",
    "this", "tradingview", "trade-only", "unknown", "valid", "when", "with", "withdrawal", "working", "works", "wrong", "gerekli", "geçersiz",
    "yanlış", "hatalı",
];
/// Endings of ordinary words, for a word that is not marked as a value.
const ENDINGS: [&str; 30] = [
    "ed", "ing", "ly", "tion", "tions", "able", "ible", "ment", "ments", "ary", "ory", "ent", "ful", "ous", "ive", "ity", "less", "ness", "iyor",
    "uyor", "medi", "madi", "ildi", "iert", "ieren", "stellen", "rado", "rada", "tado", "tada",
];

/// An ordinary word (or an error code such as `binanceKeyRejected|-2015`).
fn ordinary(v: &str, endings: bool) -> bool {
    let head = v.split('|').next().unwrap_or(v).to_lowercase();
    if PLAIN.contains(&head.as_str()) {
        return true;
    }
    let word = head.chars().all(|c| c.is_alphabetic() || c == '-');
    endings && word && ENDINGS.iter().any(|e| head.ends_with(e))
}

/// A date, a price, a version: digits around separators, no secret.
fn is_figure(v: &str) -> bool {
    let v = v.trim_start_matches(['v', '$', '~', '-']);
    v.starts_with(|c: char| c.is_ascii_digit())
        && v.contains(['.', ',', ':', '/', '-', '%'])
        && v.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ':' | '/' | '-' | '%'))
}

const EDGE_PUNCT: &[char] = &['"', '\'', '`', '(', ')', '[', ']', '{', '}', '<', '>', ',', '.', ';', '!', '?', '“', '”', '‘', '’'];

/// (start, end) byte spans of the whitespace-separated words.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (c.is_whitespace(), start) {
            (true, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, text.len()));
    }
    out
}

fn trigger(word: &str, prev: Option<&str>) -> bool {
    let w = word.trim_matches(EDGE_PUNCT).trim_end_matches([':', '=']).to_lowercase();
    if STRONG.iter().any(|k| w.starts_with(k)) {
        return true;
    }
    let weak = WEAK.iter().any(|k| w == *k || (*k == "anahtar" && w.starts_with(k)));
    let explicit = word.ends_with(':') || word.ends_with('=');
    let led = prev.is_some_and(|p| WEAK_LEADS.contains(&p.trim_matches(EDGE_PUNCT).to_lowercase().as_str()));
    weak && (explicit || led)
}

fn is_phrase_label(word: &str) -> bool {
    let w = word.trim_matches(EDGE_PUNCT).to_lowercase();
    PHRASE.iter().any(|k| w.starts_with(k))
}

/// What the text says about a possible value.
#[derive(Clone, Copy, Default)]
struct Context {
    /// `:` or `=` stands before it.
    explicit: bool,
    /// Its label is a passphrase / password / secret, not an API key.
    phrase: bool,
    /// "is" and the like, or a quotation mark, stands before it.
    linked: bool,
    /// It ends its line or clause.
    last: bool,
}

fn credential_like(v: &str, cx: Context) -> bool {
    // "password dialog: ..." is a label of its own, not a value.
    let v = v.trim_end_matches(':');
    // A link's own token is caught by its run (`mask_runs`).
    if v.is_empty() || v.starts_with("https://") || v.starts_with("http://") {
        return false;
    }
    let n = v.chars().count();
    if ordinary(v, !(cx.explicit && cx.phrase)) {
        return false;
    }
    if cx.explicit {
        return n >= 4;
    }
    if is_figure(v) {
        return false;
    }
    if v.chars().any(|c| c.is_ascii_digit()) {
        return n >= 6;
    }
    // A plain or hyphenated word, a leading capital at most.
    let mut rest = v.chars();
    rest.next();
    let word = v.chars().all(|c| c.is_ascii_alphabetic() || c == '-') && rest.all(|c| c.is_ascii_lowercase() || c == '-');
    if word {
        return cx.phrase && ((cx.linked && n >= MIN_WORD_LINKED) || (cx.last && n >= MIN_WORD_ALONE));
    }
    let symbol = v.chars().any(|c| !c.is_alphanumeric() && !matches!(c, '\'' | '’' | '-') && (c != '/' || cx.linked));
    let mixed = v.chars().any(char::is_uppercase) && v.chars().any(char::is_lowercase);
    n >= if cx.phrase { 6 } else { MIN_KEY_LETTERS } && (symbol || mixed)
}

fn mask_after_keywords(text: &str) -> String {
    let ws = words(text);
    // Byte ranges to replace, in order.
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < ws.len() {
        let (s, e) = ws[i];
        let word = &text[s..e];
        let prev = i.checked_sub(1).map(|p| &text[ws[p].0..ws[p].1]);
        // "passphrase=abc123" / "secret:abc123" in one word.
        if let Some(sep) = word.find([':', '=']) {
            let (head, value) = (&word[..sep], &word[sep + 1..]);
            if !value.is_empty() && trigger(&format!("{head}:"), prev) {
                let v = value.trim_end_matches(EDGE_PUNCT);
                if !text[s + sep + 1..].starts_with(MASK) && credential_like(v, Context { explicit: true, phrase: is_phrase_label(head), ..Context::default() }) {
                    cuts.push((s + sep + 1, s + sep + 1 + v.len()));
                }
                i += 1;
                continue;
            }
        }
        if !trigger(word, prev) {
            i += 1;
            continue;
        }
        let mut explicit = word.ends_with(':') || word.ends_with('=');
        // "secret key: ..." keeps the first word's kind; "api secret" is a secret.
        let phrase = is_phrase_label(word);
        let mut linked = false;
        let mut j = i + 1;
        let mut links = 0;
        while j < ws.len() && links < 3 {
            let w = &text[ws[j].0..ws[j].1];
            let bare = w.trim_end_matches([':', '=']).to_lowercase();
            if LINKS.contains(&bare.as_str()) || LINKS.contains(&w) {
                explicit |= w.ends_with(':') || w.ends_with('=');
                linked |= EQUALS.contains(&bare.as_str()) || EQUALS.contains(&w);
                j += 1;
                links += 1;
            } else {
                break;
            }
        }
        if j < ws.len() {
            let (vs, ve) = ws[j];
            let raw = &text[vs..ve];
            let lead = raw.len() - raw.trim_start_matches(EDGE_PUNCT).len();
            let v = raw.trim_matches(EDGE_PUNCT);
            // Already masked by an earlier pass (MASK has a space in it).
            let done = (vs..=vs + lead).any(|p| text.is_char_boundary(p) && text[p..].starts_with(MASK));
            let quoted = raw.starts_with(['"', '\'', '`', '“', '‘']);
            let gap = ws.get(j + 1).map_or("\n", |next| &text[ve..next.0]);
            let last = gap.contains('\n') || raw.ends_with(EDGE_PUNCT);
            if !done && credential_like(v, Context { explicit, phrase, linked: linked || quoted, last }) {
                cuts.push((vs + lead, vs + lead + v.len()));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (s, e) in cuts {
        out.push_str(&text[last..s]);
        out.push_str(MASK);
        last = e;
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Obviously fake values, built so no real key is in the source.
    fn fake_alnum(n: usize) -> String {
        "aB3xY9kQ7mZ2".chars().cycle().take(n).collect()
    }
    fn fake_hex(n: usize) -> String {
        "0f1e2d3c4b5a6978".chars().cycle().take(n).collect()
    }

    // -------------------------------------------------------------- positive

    #[test]
    fn a_binance_style_64_char_key_is_masked() {
        let k = fake_alnum(64);
        let out = mask_secrets(&format!("my api key {k} and secret {}", fake_alnum(64).to_uppercase().replace('A', "7")));
        assert!(!out.contains(&k), "{out}");
        assert_eq!(out.matches(MASK).count(), 2, "{out}");
    }

    #[test]
    fn a_hex_secret_is_masked() {
        let h = fake_hex(64);
        assert_eq!(mask_secrets(&format!("secret={h}")), format!("secret={MASK}"));
        assert_eq!(mask_secrets(&format!("here: {h}.")), format!("here: {MASK}."));
    }

    #[test]
    fn a_uuid_style_okx_key_is_masked() {
        let k = "0f1e2d3c-4b5a-6978-0f1e-2d3c4b5a6978";
        assert_eq!(mask_secrets(&format!("OKX api key: {k}")), format!("OKX api key: {MASK}"));
        assert_eq!(mask_secrets(&format!("bitget {k} thanks")), format!("bitget {MASK} thanks"));
    }

    #[test]
    fn a_passphrase_after_its_word_is_masked() {
        assert_eq!(mask_secrets("passphrase: Fake!Pass99"), format!("passphrase: {MASK}"));
        assert_eq!(mask_secrets("my passphrase is FakePass2024"), format!("my passphrase is {MASK}"));
        assert_eq!(mask_secrets("passphrase=abcd"), format!("passphrase={MASK}"));
        assert_eq!(mask_secrets("OKX passphrase \"Test#Only7\" ok?"), format!("OKX passphrase \"{MASK}\" ok?"));
    }

    #[test]
    fn turkish_keywords_mask_the_value() {
        assert_eq!(mask_secrets("şifre: Deneme123"), format!("şifre: {MASK}"));
        assert_eq!(mask_secrets("Şifrem DenemeSifre42 bu"), format!("Şifrem {MASK} bu"));
        assert_eq!(mask_secrets("api anahtarı: sahte-anahtar-1"), format!("api anahtarı: {MASK}"));
        assert_eq!(mask_secrets("gizli anahtar Xy12ab34"), format!("gizli anahtar {MASK}"));
    }

    #[test]
    fn sk_tokens_are_masked() {
        let or = format!("sk-or-v1-{}", fake_hex(64));
        assert_eq!(mask_secrets(&format!("key {or}")), format!("key {MASK}"));
        let other = format!("sk-test-{}", "x".repeat(24));
        assert_eq!(mask_secrets(&format!("({other})")), format!("({MASK})"));
        assert_eq!(mask_secrets(&format!("sk_live_{}", fake_alnum(24))), MASK);
    }

    #[test]
    fn a_pem_private_key_block_is_masked_whole() {
        let body = format!("{}\n{}\n", fake_alnum(64), fake_alnum(40));
        let pem = format!("-----BEGIN PRIVATE KEY-----\n{body}-----END PRIVATE KEY-----");
        assert_eq!(mask_secrets(&format!("ed25519:\n{pem}\nthanks")), format!("ed25519:\n{MASK}\nthanks"));
        let rsa = format!("-----BEGIN RSA PRIVATE KEY-----\n{body}");
        assert_eq!(mask_secrets(&format!("cut off {rsa}")), format!("cut off {MASK}"), "no END line: to the end");
    }

    #[test]
    fn base64_with_padding_and_a_token_in_a_url_are_masked() {
        let b64 = format!("{}+/{}==", fake_alnum(30), fake_alnum(10));
        assert_eq!(mask_secrets(&format!("secret {b64}")), format!("secret {MASK}"));
        let url = format!("https://api.example.test/v1?token={}&x=1", fake_alnum(40));
        assert_eq!(mask_secrets(&url), format!("https://api.example.test/v1?token={MASK}&x=1"));
    }

    #[test]
    fn several_secrets_in_one_message_are_all_masked() {
        let msg = format!(
            "Bitget\napi key: {}\nsecret: {}\npassphrase: Fake12pass",
            "0f1e2d3c-4b5a-6978-0f1e-2d3c4b5a6978",
            fake_hex(64)
        );
        let out = mask_secrets(&msg);
        assert_eq!(out, format!("Bitget\napi key: {MASK}\nsecret: {MASK}\npassphrase: {MASK}"));
    }

    // Fake words, as a user might make them up.
    #[test]
    fn an_all_lowercase_passphrase_after_its_label_is_masked() {
        for (before, value, after) in [
            ("my passphrase is ", "purplehorsewagon", ""),
            ("passphrase ", "purplehorsewagon", ""),
            ("OKX passphrase ", "purplehorsewagon", "\nit does not connect"),
            ("password \"", "purplehorse", "\" does not work"),
            ("the secret is ", "purple-horse-wagon", ", I think"),
            ("password: ", "horse", ""),
            ("şifre: ", "morat", ""),
            ("my password was ", "Purplehorse", " before"),
            ("passphrase: ", "trading", ""),
        ] {
            assert_eq!(mask_secrets(&format!("{before}{value}{after}")), format!("{before}{MASK}{after}"));
        }
    }

    // -------------------------------------------------------------- negative

    #[test]
    fn sentences_with_a_label_and_an_ordinary_word_stay() {
        for s in [
            "The API key Binance gave me is not accepted",
            "API key: rejected. Secret: missing. Password: wrong",
            "It says the password is incorrect, but the password doesn't change",
            "The passphrase is case-sensitive and the secret is encrypted",
            "I changed my API key 2026-12-24 at 10:45 and the secret 0.4.3 shows",
            "The API key binanceKeyRejected|-2015 message comes back",
            "OpenRouter API key OpenRouter page",
            "I read about the password https://ribqa.com/guides/keys",
            "API key, read-only",
            "The password dialog: it closes by itself",
            "My secret key/passphrase are fine",
            "Das Passwort: der API-Key funktioniert nicht",
            "parola kaydedilmedi",
        ] {
            unchanged(s);
        }
    }

    fn unchanged(s: &str) {
        assert_eq!(mask_secrets(s), s, "{s}");
    }

    #[test]
    fn coin_symbols_and_prices_stay() {
        unchanged("Open a DCA bot on BTCUSDT, ETHUSDT and 1000PEPEUSDT at 97,250.50 USDT.");
        unchanged("SOL is 182.4 and the grid is 0.00012345 to 0.00056789 with 40 levels");
    }

    #[test]
    fn long_plain_numbers_stay() {
        unchanged("order id 123456789012345678901234567890123456 was filled");
    }

    #[test]
    fn urls_without_tokens_stay() {
        unchanged("See https://ribqa.com/api/public/edge/before-you-trade and https://openrouter.ai/keys");
        unchanged("https://example.test/2026/12/10/how-to-set-a-grid-bot-without-a-stop-loss-order");
    }

    #[test]
    fn ordinary_sentences_about_keys_stay() {
        unchanged("Where do I paste my API key? Is the passphrase required for OKX?");
        unchanged("The secret is stored in the keychain, never in the chat.");
        unchanged("my password is secure");
        unchanged("Şifre nedir, api anahtarı nereye girilir?");
    }

    #[test]
    fn short_words_and_slugs_stay() {
        unchanged("dca_long_classic grid_short_neutral strategy-preset-for-majors-only-version");
        unchanged("key: ok");
    }

    #[test]
    fn long_words_and_identifiers_without_randomness_stay() {
        unchanged("Pneumonoultramicroscopicsilicovolcanoconiosis_and_more_words_here");
        unchanged("BINANCE_FUTURES_USDT_PERPETUAL_CONTRACTS_ONLY");
    }

    #[test]
    fn markdown_and_numbers_with_units_stay() {
        unchanged("**Take profit** 1.5%, stop 3%, max 5 safety orders, step 2.0%, x1 leverage, 24h.");
        unchanged("Turkish: Kâr al %1,5; zarar durdur %3. Bot 12 gündür çalışıyor.");
    }

    #[test]
    fn a_secret_word_without_a_value_stays() {
        unchanged("passphrase");
        unchanged("Remove my api key please");
        unchanged("Is my secret key safe here?");
    }

    #[test]
    fn masking_twice_changes_nothing() {
        let once = mask_secrets(&format!("secret: {} passphrase: Fake12pass", fake_hex(64)));
        assert_eq!(mask_secrets(&once), once);
    }
}
