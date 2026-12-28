//! Wallet-native orders: a toy poll.
//!
//! An order is a ZIP 321 payment of the order amount to the operator's Inbox. Its memo is
//! one line of printable ASCII with the commands and a MAC under the participant's session
//! key. The demo Inbox is a Testnet address, so a Mainnet wallet refuses the request.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use blake2b_simd::Params;
use orchard::keys::{FullViewingKey, Scope, SpendingKey};
use wasm_bindgen::prelude::*;
use zcash_address::unified::{Encoding, Ivk, Revision, Uitem, Uivk};
use zcash_protocol::consensus::NetworkType;

/// The scheme token of the toy poll.
const SCHEME: &str = "toypoll1";

/// The MAC personalization of the scheme.
const MAC_PERSONAL: &[u8; 16] = b"ToyPoll_ordmac_1";

/// The round identifier personalization of the scheme.
const ROUND_PERSONAL: &[u8; 16] = b"ToyPoll_rules_v1";

/// The rules document of the demo round. Its hash is the round identifier.
const RULES: &[u8] = b"toypoll1 demo round: questions q1 to q9, YES or NO, 1000 zatoshi per order";

/// The order amount of the demo round, in ZEC (1,000 zatoshi).
const ORDER_AMOUNT: &str = "0.00001";

/// The most commands that one memo holds.
const MAX_COMMANDS: usize = 9;

/// The `r` tag: the first 4 bytes of the round identifier, as lowercase hex.
fn round_tag() -> String {
    let round_id = Params::new().hash_length(32).personal(ROUND_PERSONAL).hash(RULES);
    hex::encode(&round_id.as_bytes()[..4])
}

/// The full viewing key of the demo Inbox. The spending key is public, so the Inbox is for the demo only.
fn inbox_key() -> FullViewingKey {
    FullViewingKey::from(&SpendingKey::from_bytes([9; 32]).expect("a valid spending key"))
}

/// The demo Inbox: a Testnet unified address with one Orchard receiver.
fn inbox() -> String {
    crate::testnet_address(&inbox_key().address_at(0u32, Scope::External))
}

/// The UIVK of the demo Inbox, for Testnet. A page reads the Inbox notes and their memos with it.
#[wasm_bindgen]
pub fn order_inbox_uivk() -> String {
    let ivk = inbox_key().to_ivk(Scope::External);
    Uivk::try_from_items(Revision::R0, vec![Uitem::Data(Ivk::Orchard(ivk.to_bytes()))])
        .expect("one Orchard key makes a UIVK")
        .encode(&NetworkType::Test)
}

/// The order amount of the demo round, in zatoshis.
const ORDER_ZATOSHIS: u64 = 1_000;

/// The most bytes that one text memo holds (ZIP 302).
const MAX_MEMO: usize = 512;

/// The status codes of the reference. The operator gives each Inbox note one code.
const COUNTED: u8 = 0;
const OVERSIZE: u8 = 1;
const OUT_OF_BOUNDS: u8 = 2;
const MALFORMED: u8 = 3;
const WRONG_VALUE: u8 = 4;
const EXPIRED: u8 = 5;
const DUPLICATE: u8 = 6;
const BAD_MAC: u8 = 7;

/// A toy poll command: `q` and a question number from 1 to 9, a space, then YES or NO.
/// The result is the status code of the first failed check, or `COUNTED`.
fn command_code(command: &str) -> u8 {
    let (question, answer) = command.split_once(' ').unwrap_or((command, ""));
    let digits = question.strip_prefix('q').unwrap_or("");
    if !canonical_number(digits) {
        MALFORMED
    } else if digits.len() != 1 || digits == "0" {
        OUT_OF_BOUNDS
    } else if !matches!(answer, "YES" | "NO") {
        MALFORMED
    } else {
        COUNTED
    }
}

/// A decimal number as `build` writes it: digits only, and the first digit is 0 only for zero.
fn canonical_number(digits: &str) -> bool {
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && (digits == "0" || !digits.starts_with('0'))
}

/// A lowercase hex field. A field with more than `len` characters is too long.
fn hex_code(field: &str, len: usize) -> u8 {
    if field.len() > len {
        OVERSIZE
    } else if field.len() < len || !field.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        MALFORMED
    } else {
        COUNTED
    }
}

/// A `u32` field and its number. A number that is too large for a `u32` is too long.
fn number_code(field: &str) -> (u8, u32) {
    let digits = !field.is_empty() && field.bytes().all(|b| b.is_ascii_digit());
    match field.parse() {
        Err(_) if digits => (OVERSIZE, 0),
        Ok(number) if canonical_number(field) => (COUNTED, number),
        _ => (MALFORMED, 0),
    }
}

/// MAC_k(P_mac, prefix): keyed BLAKE2b with an 8-byte output, as lowercase hex.
fn mac(key: &[u8; 32], prefix: &str) -> String {
    Params::new()
        .hash_length(8)
        .key(key)
        .personal(MAC_PERSONAL)
        .hash(prefix.as_bytes())
        .to_hex()
        .to_string()
}

/// The values of one order.
#[wasm_bindgen(getter_with_clone)]
pub struct Order {
    pub inbox: String,
    pub memo: String,
    pub uri: String,
    pub qr_svg: String,
}

/// Makes the order memo for `commands` (one command per line), its ZIP 321 URI, and the
/// QR code of the URI as SVG.
#[wasm_bindgen]
pub fn order(
    session_key: &str,
    participant: u32,
    nonce: &str,
    expiry: u32,
    commands: &str,
) -> Result<Order, JsError> {
    build(session_key, participant, nonce, expiry, commands).map_err(|error| JsError::new(&error))
}

fn build(
    session_key: &str,
    participant: u32,
    nonce: &str,
    expiry: u32,
    commands: &str,
) -> Result<Order, String> {
    let key = session_key_bytes(session_key)?;
    if hex_code(nonce, 8) != COUNTED {
        return Err("The nonce must be 8 lowercase hexadecimal characters.".into());
    }
    let commands: Vec<&str> = commands.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if commands.is_empty() {
        return Err("Add one command or more.".into());
    }
    if commands.len() > MAX_COMMANDS {
        return Err("The limit is 9 commands in each memo.".into());
    }
    if let Some(bad) = commands.iter().find(|command| command_code(command) != COUNTED) {
        return Err(format!("Use q1 to q9, then YES or NO. This line has an error: {bad}"));
    }

    let prefix = format!(
        "{SCHEME} r={} t={participant} n={nonce} x={expiry} | {}",
        round_tag(),
        commands.join(" | ")
    );
    let memo = format!("{prefix} | mac={}", mac(&key, &prefix));
    let inbox = inbox();
    let uri = format!(
        "zcash:{inbox}?amount={ORDER_AMOUNT}&memo={}",
        URL_SAFE_NO_PAD.encode(memo.as_bytes())
    );
    let qr_svg = crate::qr_svg(&uri)?;

    Ok(Order { inbox, memo, uri, qr_svg })
}

/// The status of one Inbox note.
#[wasm_bindgen(getter_with_clone)]
pub struct OrderStatus {
    pub code: u8,
    pub status: String,
}

/// The status of one Inbox note with `memo` and `zatoshis`, as the operator of the demo round
/// gives it. The round has one participant: `participant`, with `session_key`. `close_height`
/// is the close height of the epoch. `counted` has the nonces of the counted memos of the
/// participant, one in each line, as they are in the memos. `memo` is the text of the memo,
/// with the zero padding removed.
#[wasm_bindgen]
pub fn order_status(
    memo: &str,
    zatoshis: &str,
    session_key: &str,
    participant: u32,
    close_height: u32,
    counted: &str,
) -> Result<OrderStatus, JsError> {
    let key = session_key_bytes(session_key).map_err(|error| JsError::new(&error))?;
    let code = status(memo, zatoshis, &key, participant, close_height, counted);
    Ok(OrderStatus { code, status: STATUS_NAMES[usize::from(code)].to_string() })
}

/// The names of the status codes in the reference, in the sequence of the codes.
const STATUS_NAMES: [&str; 8] =
    ["counted", "oversize", "out of bounds", "malformed", "wrong value", "expired", "duplicate", "bad MAC"];

/// The checks of the reference, in its sequence: 1, 2, 3, 4, 5, 7, 6. The memo is correct for
/// the grammar only when each field is as `build` writes it. Thus, a new encoding of a memo
/// that is correct for the grammar has the same bytes. A memo without the parts of the grammar
/// has no fields to examine. Thus, its status is malformed, unless it has too many parts.
fn status(memo: &str, zatoshis: &str, key: &[u8; 32], participant: u32, close_height: u32, counted: &str) -> u8 {
    if memo.len() > MAX_MEMO {
        return OVERSIZE;
    }
    let parts: Vec<&str> = memo.split(" | ").collect();
    if parts.len() > MAX_COMMANDS + 2 {
        return OVERSIZE;
    }
    let head: Vec<&str> = parts[0].split(' ').collect();
    let (true, &[scheme, round, t, nonce, expiry]) = (parts.len() >= 3, &head[..]) else {
        return MALFORMED;
    };
    let fields = (
        round.strip_prefix("r="),
        t.strip_prefix("t="),
        nonce.strip_prefix("n="),
        expiry.strip_prefix("x="),
        parts[parts.len() - 1].strip_prefix("mac="),
    );
    let (Some(round), Some(t), Some(nonce), Some(expiry), Some(tag)) = fields else {
        return MALFORMED;
    };
    let commands = &parts[1..parts.len() - 1];
    let ((t_code, t), (expiry_code, expiry)) = (number_code(t), number_code(expiry));

    let mut codes = vec![hex_code(round, 8), t_code, hex_code(nonce, 8), expiry_code, hex_code(tag, 16)];
    if t_code == COUNTED && t != participant {
        codes.push(OUT_OF_BOUNDS);
    }
    if scheme != SCHEME || round != round_tag() {
        codes.push(MALFORMED);
    }
    codes.extend(commands.iter().map(|command| command_code(command)));
    if let Some(code) = [OVERSIZE, OUT_OF_BOUNDS, MALFORMED].into_iter().find(|code| codes.contains(code)) {
        return code;
    }

    let prefix = &memo[..memo.len() - " | mac=".len() - tag.len()];
    if zatoshis != ORDER_ZATOSHIS.to_string() {
        WRONG_VALUE
    } else if expiry < close_height {
        EXPIRED
    } else if mac(key, prefix) != tag {
        BAD_MAC
    } else if counted.lines().any(|used| used.trim() == nonce) {
        DUPLICATE
    } else {
        COUNTED
    }
}

fn session_key_bytes(session_key: &str) -> Result<[u8; 32], String> {
    let mut key = [0; 32];
    hex::decode_to_slice(session_key.trim(), &mut key)
        .map_err(|_| "The session key must be 64 hexadecimal characters.".to_string())?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zcash_address::unified::Container;

    const KEY: &str = "0101010101010101010101010101010101010101010101010101010101010101";

    #[test]
    fn mac_matches_reference_vector() {
        // Python: hashlib.blake2b(b"abc", digest_size=8, key=bytes([1] * 32),
        //                         person=b"ToyPoll_ordmac_1").hexdigest()
        assert_eq!(mac(&[1; 32], "abc"), "4f3ee0b1321dbaec");
    }

    #[test]
    fn memo_has_the_grammar_of_the_zip() {
        let order = build(KEY, 7, "9c1e4a7b", 4577200, "q1 YES\nq3 NO").unwrap();
        let prefix = format!("toypoll1 r={} t=7 n=9c1e4a7b x=4577200 | q1 YES | q3 NO", round_tag());
        assert_eq!(order.memo, format!("{prefix} | mac={}", mac(&[1; 32], &prefix)));
        assert!(order.memo.len() <= 512);
        assert!(order.memo.bytes().all(|b| (0x20..=0x7e).contains(&b)));
    }

    #[test]
    fn uri_carries_the_memo_and_a_testnet_inbox() {
        let order = build(KEY, 7, "9c1e4a7b", 4577200, "q1 YES").unwrap();
        assert!(order.inbox.starts_with("utest1"));
        let memo = order.uri.split("&memo=").nth(1).unwrap();
        assert_eq!(URL_SAFE_NO_PAD.decode(memo).unwrap(), order.memo.as_bytes());
        assert!(order.qr_svg.starts_with("<?xml"));
    }

    #[test]
    fn the_inbox_uivk_is_the_key_of_the_inbox() {
        let (network, _, uivk) = Uivk::decode(&order_inbox_uivk()).unwrap();
        assert_eq!(network, NetworkType::Test);
        let [Ivk::Orchard(bytes)] = uivk.items()[..] else { panic!("one Orchard key") };
        let ivk = orchard::keys::IncomingViewingKey::from_bytes(&bytes).unwrap();
        assert_eq!(crate::testnet_address(&ivk.address_at(0u32)), inbox());
    }

    #[test]
    fn bad_input_fails() {
        assert!(build("00", 7, "9c1e4a7b", 1, "q1 YES").is_err());
        assert!(build(KEY, 7, "9C1E4A7B", 1, "q1 YES").is_err());
        assert!(build(KEY, 7, "9c1e4a7b0", 1, "q1 YES").is_err());
        assert!(build(KEY, 7, "9c1e4a7b", 1, &"q1 YES\n".repeat(10)).is_err());
        assert!(build(KEY, 7, "9c1e4a7b", 1, &"q1 YES\n".repeat(9)).is_ok());
        assert!(build(KEY, 7, "9c1e4a7b", 1, "").is_err());
        assert!(build(KEY, 7, "9c1e4a7b", 1, "q0 YES").is_err());
        assert!(build(KEY, 7, "9c1e4a7b", 1, "q1 yes").is_err());
        assert!(build(KEY, 7, "9c1e4a7b", 1, "q1 YES | mac=00").is_err());
    }

    /// The memo with `prefix` and its MAC under the key of the tests.
    fn memo(prefix: &str) -> String {
        format!("{prefix} | mac={}", mac(&[1; 32], prefix))
    }

    fn head() -> String {
        format!("toypoll1 r={} t=7 n=9c1e4a7b x=4577200", round_tag())
    }

    fn code(memo: &str) -> u8 {
        status(memo, "1000", &[1; 32], 7, 4577200, "")
    }

    #[test]
    fn an_order_of_the_demo_is_counted() {
        let order = build(KEY, 7, "9c1e4a7b", 4577200, "q1 YES\nq3 NO").unwrap();
        assert_eq!(code(&order.memo), COUNTED);
        assert_eq!(code(&memo(&format!("{} | q9 NO", head()))), COUNTED);
        // The order amount in ZEC and in zatoshis is one amount.
        assert_eq!(format!("{:.5}", ORDER_ZATOSHIS as f64 / 1e8), ORDER_AMOUNT);
    }

    #[test]
    fn each_changed_byte_of_a_counted_memo_changes_the_status() {
        let good = memo(&format!("{} | q1 YES", head()));
        for index in 0..good.len() {
            let mut bytes = good.clone().into_bytes();
            bytes[index] ^= 1;
            let changed = String::from_utf8(bytes).unwrap();
            assert_ne!(code(&changed), COUNTED, "byte {index}: {changed}");
        }
    }

    #[test]
    fn a_bad_mac_has_code_7() {
        let good = memo(&format!("{} | q1 YES", head()));
        assert_eq!(status(&good, "1000", &[2; 32], 7, 4577200, ""), 7);
        let prefix = format!("{} | q1 YES", head());
        assert_eq!(code(&format!("{prefix} | mac={}", mac(&[1; 32], &format!("{} | q1 NO", head())))), BAD_MAC);
        assert_eq!(code(&format!("{prefix} | mac=0000000000000000")), BAD_MAC);
    }

    #[test]
    fn the_status_is_the_first_failed_check() {
        let h = head();
        let ten = ["q1 YES"; 10].join(" | ");
        // 1: oversize.
        assert_eq!(code(&memo(&format!("{h} | {ten}"))), OVERSIZE);
        assert_eq!(code(&memo(&format!("{h} | q1 YES{}", " ".repeat(512)))), OVERSIZE);
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("t=7", "t=4294967296")))), OVERSIZE);
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("n=9c1e4a7b", "n=9c1e4a7b00")))), OVERSIZE);
        // 2: out of bounds.
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("t=7", "t=8")))), OUT_OF_BOUNDS);
        assert_eq!(code(&memo(&format!("{h} | q0 YES"))), OUT_OF_BOUNDS);
        assert_eq!(code(&memo(&format!("{h} | q10 NO"))), OUT_OF_BOUNDS);
        // 3: malformed.
        for bad in ["q1 yes", "q1  YES", "q01 YES", "Q1 YES", "q1", ""] {
            assert_eq!(code(&memo(&format!("{h} | {bad}"))), MALFORMED, "{bad}");
        }
        for bad in ["t=07", "t=abc", "t="] {
            assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("t=7", bad)))), MALFORMED, "{bad}");
        }
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("9c1e4a7b", "9C1E4A7B")))), MALFORMED);
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("toypoll1", "toypoll2")))), MALFORMED);
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace(&round_tag(), "00000000")))), MALFORMED);
        assert_eq!(code(&memo(&h)), MALFORMED);
        assert_eq!(code(&format!("{h} | q1 YES")), MALFORMED);
        // A space after the MAC makes the MAC field too long.
        assert_eq!(code(&format!("{} ", memo(&format!("{h} | q1 YES")))), OVERSIZE);
        assert_eq!(code(&format!(" {}", memo(&format!("{h} | q1 YES")))), MALFORMED);
        assert_eq!(code("Thank you"), MALFORMED);
        assert_eq!(code(""), MALFORMED);
        // An earlier check is first: 1 before 2, 2 before 3, 3 before 4.
        assert_eq!(code(&memo(&format!("{} | {ten}", h.replace("t=7", "t=8")))), OVERSIZE);
        assert_eq!(code(&memo(&format!("{} | q1 yes", h.replace("t=7", "t=8")))), OUT_OF_BOUNDS);
        // A long nonce (1) comes before a participant that the round does not have (2).
        assert_eq!(code(&memo(&format!("{} | q1 YES", h.replace("t=7 n=9c1e4a7b", "t=8 n=9c1e4a7b00")))), OVERSIZE);
        let good = memo(&format!("{h} | q1 YES"));
        assert_eq!(status(&memo(&format!("{h} | q1 yes")), "999", &[1; 32], 7, 4577200, ""), MALFORMED);
        // 4: wrong value.
        for value in ["999", "1001", "0", "", "1000 ", "01000"] {
            assert_eq!(status(&good, value, &[1; 32], 7, 4577200, ""), WRONG_VALUE, "{value}");
        }
        // 5: expired. The memo counts when x is the close height.
        assert_eq!(status(&good, "1000", &[1; 32], 7, 4577201, ""), EXPIRED);
        assert_eq!(status(&good, "999", &[1; 32], 7, 4577201, ""), WRONG_VALUE);
        // 7 is before 6: a memo with a bad MAC and a used nonce has a bad MAC.
        // 6: duplicate. A line of `counted` is one nonce, as it is in the memo.
        for (counted, code) in [("00000000\n 9c1e4a7b \r\n", DUPLICATE), ("9c1e4a7b00", COUNTED), ("9C1E4A7B", COUNTED)] {
            assert_eq!(status(&good, "1000", &[1; 32], 7, 4577200, counted), code, "{counted}");
        }
        assert_eq!(status(&good, "1000", &[2; 32], 7, 4577200, "9c1e4a7b"), BAD_MAC);
        assert_eq!(status(&good, "1000", &[2; 32], 7, 4577201, "9c1e4a7b"), EXPIRED);
    }

    #[test]
    fn a_command_has_q_and_a_canonical_number() {
        for bad in ["1 YES", "qa YES", "q- YES", "q01 YES", "q1", "q1 MAYBE"] {
            assert_eq!(code(&memo(&format!("{} | {bad}", head()))), MALFORMED, "{bad}");
        }
        for bad in ["q0 MAYBE", "q10", "q4294967296 YES"] {
            assert_eq!(code(&memo(&format!("{} | {bad}", head()))), OUT_OF_BOUNDS, "{bad}");
        }
    }

    #[test]
    fn a_long_field_is_oversize_and_a_short_field_is_malformed() {
        let with = |from: &str, to: &str| code(&memo(&format!("{} | q1 YES", head().replace(from, to))));
        assert_eq!(with("n=9c1e4a7b", "n=9c1e"), MALFORMED);
        assert_eq!(with("n=9c1e4a7b", "n=9C1E4A7B00"), OVERSIZE);
        assert_eq!(with(&round_tag(), &format!("{}00", round_tag())), OVERSIZE);
        assert_eq!(with("x=4577200", "x=4294967296"), OVERSIZE);
        assert_eq!(with("t=7", "t=04294967296"), OVERSIZE);
        assert_eq!(with("x=4577200", "x=4294967295"), COUNTED);
        let long_tag = format!("{} | q1 YES | mac=ZZZZZZZZZZZZZZZZZ", head());
        assert_eq!(code(&long_tag), OVERSIZE);
    }

    #[test]
    fn the_limits_are_512_bytes_and_9_commands() {
        assert_eq!(code(&"a".repeat(512)), MALFORMED);
        assert_eq!(code(&"a".repeat(513)), OVERSIZE);
        assert_eq!(code(&memo(&format!("{}{}", head(), " | q1 YES".repeat(9)))), COUNTED);
        assert_eq!(code(&memo(&format!("{}{}", head(), " | q1 YES".repeat(10)))), OVERSIZE);
        // Ten commands are too many also when the head is incorrect.
        assert_eq!(code(&memo(&format!("{} z=1{}", head(), " | q1 YES".repeat(10)))), OVERSIZE);
    }

    #[test]
    fn the_export_gives_the_code_and_its_name() {
        let good = memo(&format!("{} | q1 YES", head()));
        let key = "01".repeat(32);
        let counted = order_status(&good, "1000", &key, 7, 4577200, "").ok().unwrap();
        assert_eq!((counted.code, counted.status.as_str()), (0, "counted"));
        // Each argument has its effect, and each code has the name of the reference.
        let cases = [
            ("999", 7, 4577200, "", 4, "wrong value"),
            ("1000", 8, 4577200, "", 2, "out of bounds"),
            ("1000", 7, 4577201, "", 5, "expired"),
            ("1000", 7, 4577200, "9c1e4a7b", 6, "duplicate"),
        ];
        for (zatoshis, participant, close, used, code, name) in cases {
            let result = order_status(&good, zatoshis, &key, participant, close, used).ok().unwrap();
            assert_eq!((result.code, result.status.as_str()), (code, name));
        }
        assert_eq!((STATUS_NAMES[1], STATUS_NAMES[3], STATUS_NAMES[7]), ("oversize", "malformed", "bad MAC"));
    }

}
