// The status of the notes of the Log in with Zcash demo, as the login payment check of the demo crate gives it.

// service: the service address of the toy login. read() gives the session ID of the demo.
// The key of the scan reads the payments to all the addresses of the demo key. A payment to a different address is
// not a login payment. Thus, its status is empty.
export function loginStatus(demo, service, read) {
  return ({ memo, amount, address }) => {
    if (address !== service || memo.kind !== "text") return "";
    const request = demo.login_request(memo.text, amount);
    if (!request.accepted) return request.status;
    return request.session === read() ? "accepted: the session ID of the demo" : "accepted: a different session ID";
  };
}
