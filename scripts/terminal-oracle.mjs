// Reproduce the pre-migration xterm 6 behavior from synthetic data only.
import { createHash } from "node:crypto";
import { performance } from "node:perf_hooks";
import { readFile, writeFile } from "node:fs/promises";
import headless from "@xterm/headless/lib-headless/xterm-headless.js";

const target = new URL("../crates/qterm-terminal/tests/fixtures/xterm-6.json", import.meta.url);
const examples = [
  ["split-utf8", "中文 e\u0301\r\n└─用户 $ \x1b[6n"],
  ["editing", "12345678\r\x1b[4C\x1b[2P!\x1b[6n"],
  ["alternate", "normal\r\n\x1b[?1049h\x1b[2J\x1b[3;8H\x1b[31m中文 CLI state\x1b[0m\x1b[6n"],
  ["restore", "history\r\n\x1b[?1049h\x1b[2Jtemp\x1b[?1049lreturn\x1b[6n"],
  ["modes", "\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?1h\x1b[?25lmouse"],
  ["colors", "\x1b[1;31;44mRed\x1b[0m \x1b[38;2;115;230;207mMint\x1b[m"],
  ["wrapping", "A".repeat(45) + "中文\r\nend"],
  ["scroll", "1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7"],
  ["region", "top\x1b[2;4r\x1b[4;1Hone\r\ntwo\r\nthree\r\nfour"],
  ["directory", "\x1b]7;file:///work%20tree\x07\x1b]8;;https://example.org\x1b\\link\x1b]8;;\x1b\\"],
  ["resize", "a very long command that wraps\r\nnext", [32, 6]],
];

function open(cols, rows) {
  return new headless.Terminal({ cols, rows, scrollback: 8000, allowProposedApi: true });
}
const send = (term, buf) => new Promise(resolve => term.write(buf, resolve));

async function sample([name, input, resize], split) {
  const term = open(20, 5);
  const replies = [];
  term.onData(data => replies.push(data));
  const bytes = Buffer.from(input);
  if (split) {
    for (const b of bytes) await send(term, Uint8Array.of(b));
  } else await send(term, bytes);
  if (resize) term.resize(...resize);
  const buffer = term.buffer.active;
  const lines = Array.from({length: term.rows}, (_, i) => buffer.getLine(i + buffer.baseY).translateToString(true));
  const result = {
    name, input, resize, lines, cursor: [buffer.cursorX, buffer.cursorY], replies,
    alternate: buffer.type === 'alternate', paste: term.modes.bracketedPasteMode,
    appCursor: term.modes.applicationCursorKeysMode, mouse: term.modes.mouseTrackingMode,
  };
  term.dispose();
  return result;
}

if (process.argv.includes("--bench")) {
  const block = Buffer.from(("x".repeat(78) + "\r\n").repeat(1024));
  const times = [];
  for (let rep = 0; rep < 6; rep++) {
    const term = open(120, 36);
    const t = performance.now();
    for (let i = 0; i < 1280; i++) await send(term, block);
    const ms = performance.now() - t;
    if (rep) times.push(Math.round(ms));
    term.dispose();
  }
  console.log(JSON.stringify({engine: "xterm-headless-6", mib: 100, ms: times}));
} else {
  const collect = split => Promise.all(examples.map(row => sample(row, split)));
  const golden = JSON.stringify(await collect(false), null, 2) + "\n";
  if (golden !== JSON.stringify(await collect(true), null, 2) + "\n") throw Error("split output mismatch");
  if (process.argv.includes("--record")) await writeFile(target, golden);
  else if (golden !== (await readFile(target, "utf8")).replaceAll("\r\n", "\n")) throw Error("baseline changed");
  console.log(examples.length, "xterm cases", createHash("sha256").update(golden).digest("hex"));
}
