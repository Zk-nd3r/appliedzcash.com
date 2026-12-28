// The status of the Inbox notes of the Wallet-native orders demo, as the operator gives it.

// read() gives { key, participant }: the session key, and the participant number or null for an empty field.
// The result is a status function for the scan. The scan gives the notes in the order of the list.
// The demo uses the height of the block of a note as its close height.
export function orderStatus(demo, read) {
  let counted = []; // the nonces of the counted memos before this note
  return ({ memo, amount, height, first }) => {
    if (first) counted = [];
    if (memo.kind !== "text") return "";
    const { key, participant } = read();
    if (participant === null) return "";
    const result = demo.order_status(memo.text, amount, key, participant, height, counted.join("\n"));
    // A counted memo is correct for the grammar. Thus, its fourth word is "n=" and the nonce.
    if (result.code === 0) counted.push(memo.text.split(" ")[3].slice(2));
    return `${result.code} ${result.status}`;
  };
}
