//! Log in with Zcash: the memo and the amount of a login payment of the toy login.
//!
//! The worker accepts one memo format only. It also needs the login amount. The format and the
//! amount are those of the reference page of the pattern. The worker also examines the network
//! of the return address. That check is a different step, and this module does not have it.

use orchard::keys::Scope;
use wasm_bindgen::prelude::*;
use zcash_address::unified::{Encoding, Ivk, Revision, Uitem, Uivk};
use zcash_protocol::consensus::NetworkType;

/// The first part of a login memo, before the session ID.
const PREFIX: &str = "DO NOT MODIFY:{zvs/";

/// The number of decimal digits of a session ID.
const SESSION_DIGITS: usize = 16;

/// The minimum login amount, in zatoshis (0.002 ZEC).
const LOGIN_ZATOSHIS: u64 = 200_000;

/// The UIVK of the demo shop key, for Testnet. The service address of the toy login is address 0
/// of this key. The login payments and their memos can be read with it. The payments to the
/// other addresses of the key can also be read with it.
#[wasm_bindgen]
pub fn login_uivk() -> String {
    let ivk = crate::demo_shop_key().to_ivk(Scope::External);
    Uivk::try_from_items(Revision::R0, vec![Uitem::Data(Ivk::Orchard(ivk.to_bytes()))])
        .expect("one Orchard key makes a UIVK")
        .encode(&NetworkType::Test)
}

/// The reading of one payment to the service address. If `accepted` is false, `session` and
/// `address` are empty.
#[wasm_bindgen(getter_with_clone)]
pub struct LoginRequest {
    pub accepted: bool,
    pub status: String,
    pub session: String,
    pub address: String,
}

/// The reading of the memo and the amount of one payment to the service address. `memo` is the
/// text of the memo, with the zero padding removed. `zatoshis` is the amount of the note. In the
/// return address, only the characters are examined. Thus, an accepted address can be an
/// address of a different network.
#[wasm_bindgen]
pub fn login_request(memo: &str, zatoshis: &str) -> LoginRequest {
    match read(memo, zatoshis) {
        Ok((session, address)) => LoginRequest {
            accepted: true,
            status: "accepted".into(),
            session: session.into(),
            address: address.into(),
        },
        Err(status) => {
            LoginRequest { accepted: false, status: status.into(), session: String::new(), address: String::new() }
        }
    }
}

/// The reasons of a refusal.
const FORMAT: &str = "refused: the memo has a different format";
const SESSION_ID: &str = "refused: the session ID must be 16 decimal digits";
const RETURN_ADDRESS: &str = "refused: the return address must be printable ASCII with no space, comma or brace";
const AMOUNT: &str = "refused: the amount must be 200,000 zatoshis or more";

/// The session ID and the return address of a login payment, or the reason of the refusal.
/// The format is examined first: the prefix, the last brace, and one comma only. Then the
/// session ID, the return address and the amount are examined, in this sequence.
fn read<'a>(memo: &'a str, zatoshis: &str) -> Result<(&'a str, &'a str), &'static str> {
    let fields = memo.strip_prefix(PREFIX).and_then(|rest| rest.strip_suffix('}')).ok_or(FORMAT)?;
    let (session, address) = fields.split_once(',').ok_or(FORMAT)?;
    if address.contains(',') {
        return Err(FORMAT);
    }
    if session.len() != SESSION_DIGITS || !session.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SESSION_ID);
    }
    // Printable ASCII with no space. A comma is a second comma, and it is refused above.
    if address.is_empty() || !address.bytes().all(|b| matches!(b, b'!'..=b'~') && !matches!(b, b'{' | b'}')) {
        return Err(RETURN_ADDRESS);
    }
    // `parse` also accepts a plus sign. Thus, the digits are examined first.
    let amount = zatoshis.bytes().all(|b| b.is_ascii_digit()).then(|| zatoshis.parse::<u64>().ok()).flatten();
    match amount {
        Some(amount) if amount >= LOGIN_ZATOSHIS => Ok((session, address)),
        _ => Err(AMOUNT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zcash_address::unified::Container;

    const SESSION: &str = "4815162342481516";
    const ADDRESS: &str = "utest1qqqexample";

    fn memo() -> String {
        format!("DO NOT MODIFY:{{zvs/{SESSION},{ADDRESS}}}")
    }

    #[test]
    fn correct_payment_gives_the_session_and_the_address() {
        assert_eq!(read(&memo(), "200000"), Ok((SESSION, ADDRESS)));
        let request = login_request(&memo(), "200000");
        assert!(request.accepted);
        assert_eq!(request.status, "accepted");
        assert_eq!((request.session.as_str(), request.address.as_str()), (SESSION, ADDRESS));
    }

    #[test]
    fn refusal_gives_its_reason_and_no_fields() {
        let bad_session = format!("DO NOT MODIFY:{{zvs/1,{ADDRESS}}}");
        let bad_address = format!("DO NOT MODIFY:{{zvs/{SESSION},}}");
        let cases = [
            ("hello", "200000", FORMAT),
            (bad_session.as_str(), "200000", SESSION_ID),
            (bad_address.as_str(), "200000", RETURN_ADDRESS),
            (&memo(), "199999", AMOUNT),
        ];
        for (memo, zatoshis, reason) in cases {
            let refused = login_request(memo, zatoshis);
            assert!(!refused.accepted);
            assert_eq!((refused.status.as_str(), refused.session.as_str(), refused.address.as_str()), (reason, "", ""));
        }
        let reasons = [FORMAT, SESSION_ID, RETURN_ADDRESS, AMOUNT];
        assert!(reasons.iter().enumerate().all(|(i, a)| reasons[i + 1..].iter().all(|b| a != b)));
    }

    #[test]
    fn checks_have_the_sequence_of_the_doc() {
        // Each memo has all the errors after the first one that it shows.
        assert_eq!(read("DO NOT MODIFY:{zvs/1,a b}", "1"), Err(SESSION_ID));
        assert_eq!(read(&format!("DO NOT MODIFY:{{zvs/{SESSION},a b}}"), "1"), Err(RETURN_ADDRESS));
    }

    #[test]
    fn larger_amount_is_accepted() {
        assert_eq!(read(&memo(), "200001"), Ok((SESSION, ADDRESS)));
        assert_eq!(read(&memo(), &u64::MAX.to_string()), Ok((SESSION, ADDRESS)));
    }

    #[test]
    fn small_or_bad_amount_is_refused() {
        let too_large = "18446744073709551616"; // 2^64
        for zatoshis in ["199999", "0", "", "-200000", "+200000", "200000.0", " 200000", "2e5", too_large] {
            assert_eq!(read(&memo(), zatoshis), Err(AMOUNT), "{zatoshis:?}");
        }
    }

    #[test]
    fn different_prefix_is_refused() {
        for memo in [
            format!("{{zvs/{SESSION},{ADDRESS}}}"),
            format!("do not modify:{{zvs/{SESSION},{ADDRESS}}}"),
            format!(" DO NOT MODIFY:{{zvs/{SESSION},{ADDRESS}}}"),
            format!("DO NOT MODIFY:{{zvs2/{SESSION},{ADDRESS}}}"),
            String::new(),
        ] {
            assert_eq!(read(&memo, "200000"), Err(FORMAT), "{memo:?}");
        }
    }

    #[test]
    fn memo_without_one_comma_only_is_refused() {
        let memo = format!("DO NOT MODIFY:{{zvs/{SESSION},{ADDRESS},{ADDRESS}}}");
        assert_eq!(read(&memo, "200000"), Err(FORMAT));
        let memo = format!("DO NOT MODIFY:{{zvs/{SESSION}{ADDRESS}}}");
        assert_eq!(read(&memo, "200000"), Err(FORMAT));
    }

    #[test]
    fn text_after_the_last_brace_is_refused() {
        for tail in [" ", "x", "}x", "\n", "\0"] {
            assert_eq!(read(&format!("{}{tail}", memo()), "200000"), Err(FORMAT), "{tail:?}");
        }
        assert_eq!(read(&memo()[..memo().len() - 1], "200000"), Err(FORMAT));
    }

    #[test]
    fn bad_session_is_refused() {
        let wide = "４８１５１６２３４２４８１５１６"; // 16 digits that are not ASCII
        let arabic = "٠١٢٣٤٥٦٧"; // 8 digits that are not ASCII, in 16 bytes
        assert_eq!(arabic.len(), 16);
        let short = "481516234248151";
        for session in [short, "48151623424815162", "48151623424815a6", "", wide, arabic, "+815162342481516"] {
            let memo = format!("DO NOT MODIFY:{{zvs/{session},{ADDRESS}}}");
            assert_eq!(read(&memo, "200000"), Err(SESSION_ID), "{session:?}");
        }
    }

    #[test]
    fn bad_address_is_refused() {
        for address in ["", "a b", "a{b", "a}b", "a}", "a\tb", "a\nb", "a\rb", "a\0b", "a\u{1}b", "a\u{7f}b", "é"] {
            let memo = format!("DO NOT MODIFY:{{zvs/{SESSION},{address}}}");
            assert_eq!(read(&memo, "200000"), Err(RETURN_ADDRESS), "{address:?}");
        }
    }

    #[test]
    fn format_is_examined_before_the_amount() {
        assert_eq!(read("hello", "1"), Err(FORMAT));
    }

    #[test]
    fn address_charset_is_printable_ascii_without_space_comma_and_braces() {
        let all: String = (0x21u8..=0x7e).map(char::from).filter(|c| !matches!(c, ',' | '{' | '}')).collect();
        let memo = format!("DO NOT MODIFY:{{zvs/{SESSION},{all}}}");
        assert_eq!(read(&memo, "200000"), Ok((SESSION, all.as_str())));
    }

    #[test]
    fn memo_of_the_page_script_is_accepted() {
        // scripts/log-in-with-zcash.js writes the memo with this template and gives 0.002 ZEC.
        let address = crate::customer_addresses(0, 2).ok().unwrap().addresses[1].clone();
        let memo = format!("DO NOT MODIFY:{{zvs/0000000000000000,{address}}}");
        assert_eq!(read(&memo, "200000"), Ok(("0000000000000000", address.as_str())));
    }

    #[test]
    fn uivk_is_the_key_of_the_service_address() {
        let (network, _, uivk) = Uivk::decode(&login_uivk()).unwrap();
        assert_eq!(network, NetworkType::Test);
        let [Ivk::Orchard(bytes)] = uivk.items()[..] else { panic!("one Orchard key") };
        let ivk = orchard::keys::IncomingViewingKey::from_bytes(&bytes).unwrap();
        let service = crate::customer_addresses(0, 1).ok().unwrap().addresses[0].clone();
        assert_eq!(crate::testnet_address(&ivk.address_at(0u32)), service);
    }
}
