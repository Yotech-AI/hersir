// HT-19: a card's Claude Code run asks through stdio (`--permission-prompt-tool stdio`), so its prompt comes in on stdin as
// one stream-json user message (`claude::user_message`) and stdin stays open until the result line. A test's own fake
// reads that first line (`IFS= read -r msg`), never stdin to its end, and gets the prompt as plain text from this script:
//   prompt="$(printf '%s' "$msg" | node fake-stream-text.cjs)"
// It prints the message's text parts, joined by line breaks; a line that isn't such a message fails with exit 1.
let s = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (d) => { s += d; }).on("end", () => {
  try {
    const m = JSON.parse(s);
    const content = m.message.content;
    const text = typeof content === "string" ? content : content.filter((c) => c.type === "text").map((c) => c.text).join("\n");
    process.stdout.write(text);
  } catch (e) {
    process.stderr.write(`fake-stream-text: not a stream-json user message: ${s.slice(0, 200)}\n`);
    process.exit(1);
  }
});
