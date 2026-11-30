import { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";
import { createNotificationParser, decodeNotification, type TerminalNotification } from "./notificationProtocol";
const bytes = (value: string) => new TextEncoder().encode(value);
function parse(chunks: Uint8Array[]) {
  const events: TerminalNotification[] = [];
  const parser = createNotificationParser(event => events.push(event));
  chunks.forEach(chunk => parser.feed(chunk));
  return events;
}
describe("terminal notification protocol", () => {
  it("handles every UTF8 split and does not ring for an OSC terminator", () => {
    const input = bytes("\x1b]777;notify;任务;完成;更多\x07\x07\x1b]9;Done\x1b\\");
    const expected = [{ protocol: "osc777", title: "任务", body: "完成;更多" }, { protocol: "bell", title: "", body: "" }, { protocol: "osc9", title: "", body: "Done" }];
    for (let i = 0; i <= input.length; i++) expect(parse([input.slice(0, i), input.slice(i)])).toEqual(expected);
    expect(parse(Array.from(input, byte => Uint8Array.of(byte)))).toEqual(expected);
  });
  it("ignores directories, progress, other OSC and controls in DCS/APC/PM/SOS", () => {
    expect(parse([bytes("\x1b]7;file://host/path\x07\x1b]9;4;1;50\x07\x1b]99;;title\x07" + ["P", "_", "^", "X"].map(code => `\x1b${code}\x07\x1b]9;fake\x07\x1b\\`).join(""))])).toEqual([]);
  });
  it("recovers from overflow, cancellation and reset without leaking old strings", () => {
    expect(parse([bytes("\x1b]9;" + "x".repeat(10000) + "\x07\x1b]9;cancel\x18\x07")])).toEqual([{ protocol: "bell", title: "", body: "" }]);
    const events: TerminalNotification[] = [];
    const parser = createNotificationParser(event => events.push(event));
    parser.feed(bytes("\x1b]9;old")); parser.reset(); parser.feed(bytes("tail\x07"));
    expect(events).toEqual([{ protocol: "bell", title: "", body: "" }]);
  });
});

async function parseWithXterm(chunks: Uint8Array[]) {
  const terminal = new Terminal({ allowProposedApi: true });
  const events: TerminalNotification[] = [];
  terminal.onBell(() => events.push({ protocol: "bell", title: "", body: "" }));
  for (const id of [9, 777]) terminal.parser.registerOscHandler(id, value => {
    const event = decodeNotification(`${id};${value}`); if (event) events.push(event); return true;
  });
  for (const chunk of chunks) terminal.write(chunk);
  await new Promise<void>(resolve => terminal.write("", resolve));
  terminal.dispose();
  return events;
}

it("matches the real xterm parser on supported controls", async () => {
  const input = bytes("text\x1b[31mred\x1b[0m\x1b]777;notify;标题;完成\x07\x07\x1b]9;4;1;50\x1b\\\x1bPpayload\x07\x1b\\\x1b]9;done\x1b\\");
  const chunks = Array.from(input, byte => Uint8Array.of(byte));
  expect(parse(chunks)).toEqual(await parseWithXterm(chunks));
});

it("consumes BEL inside UTF-8 C1 titles, progress and other control strings across byte splits", async () => {
  const input = bytes([
    "\u009d0;window title\x07", "\u009d7;file://host/path\x07",
    "\u009d9;4;1;50\x07", "\x1b]9;\x084;1;75\x07",
    ...["\u0090", "\u0098", "\u009e", "\u009f"].map(start => start + "qdata\x07\u009c"),
    "\x1b]9;完成\u009c", "\u009d777;notify;Tool;done\x1b\\",
    "\u009d9;cancelled\x18", "\x07",
  ].join(""));
  const chunks = Array.from(input, byte => Uint8Array.of(byte));
  const expected = [
    { protocol: "osc9", title: "", body: "完成" },
    { protocol: "osc777", title: "Tool", body: "done" },
    { protocol: "bell", title: "", body: "" },
  ];
  expect(await parseWithXterm(chunks)).toEqual(expected);
  expect(parse(chunks)).toEqual(expected);
});

it("treats an isolated 0x9d byte as invalid UTF-8, leaving subsequent BEL standalone", async () => {
  const chunks = [Uint8Array.of(0x9d), bytes("0;title\x07")];
  const expected = [{ protocol: "bell", title: "", body: "" }];
  expect(await parseWithXterm(chunks)).toEqual(expected);
  expect(parse(chunks)).toEqual(expected);
});

it("retains text notifications after retired title and progress controls at every byte split", () => {
  const input = bytes("\x1b]0;old title\x07\x1b]2;another title\x1b\\\x1b]9;4;1;50\x07\x1b]9;4;3\x1b\\\x1b]9;完成任务\x07\x1b]9;4;0\x07\x1b]9;Done\x1b\\");
  const expected = [
    { protocol: "osc9", title: "", body: "完成任务" },
    { protocol: "osc9", title: "", body: "Done" },
  ];
  for (let split = 0; split <= input.length; split++) expect(parse([input.slice(0, split), input.slice(split)])).toEqual(expected);
  expect(parse(Array.from(input, byte => Uint8Array.of(byte)))).toEqual(expected);
});
