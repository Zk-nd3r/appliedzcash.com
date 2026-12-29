// The status of the notes of the Log in with Zcash demo, as the login payment check of the demo crate gives it.
// An accepted payment also shows if it has the session ID of the demo.

// service: the service address of the toy login. read() gives the session ID of the demo.
// With the key of the scan, the demo can read the payments to all the addresses of the demo key.
// A payment to a different address is not a login payment. Thus, its status is empty.
export function loginStatus(demo, service, read) {
  return ({ memo, amount, address }) => {
    if (address !== service || memo.kind !== "text") return "";
    const request = demo.login_request(memo.text, amount);
    if (!request.accepted) return request.status;
    return request.session === read() ? "accepted: the session ID of the demo" : "accepted: a different session ID";
  };
}
