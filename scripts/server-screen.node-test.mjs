import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const executable = process.env.QTERM_TEST_BINARY ||
  'crates/target/debug/qterm-server' + (process.platform === 'win32' ? '.exe' : '');

async function start(t) {
  const child = spawn(executable, ['screen-worker'], { stdio: ['pipe', 'pipe', 'inherit'] });
  t.after(() => child.kill());
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  assert.equal((await lines.next()).value, '');
  assert.equal((await lines.next()).value, 'QTERM-SCREEN-1');
  return { child, lines };
}

test("pending control strings survive reconnect and oversized input is drained", async t => {
  const { child, lines } = await start(t);
  async function request(op, data = "") {
    child.stdin.write(JSON.stringify({op,id:"one",columns:80,rows:24,data:Buffer.from(data).toString("base64")})+"\n");
    const reply = JSON.parse((await lines.next()).value);
    assert.equal(reply.ok,true);
    return reply;
  }
  await request("create");
  await request("write", "done\x1b[31");
  assert.equal(Buffer.from((await request("snapshot")).pending,"base64").toString(), "\x1b[31");
  await request("write", "m\x1b]52;c;"+"x".repeat(1500000));
  assert.ok((await request("snapshot")).pending.length < 32);
  await request("write", "\x1b\\ok");
  const snapshot = await request("snapshot");
  assert.equal(snapshot.pending,"");
  assert.match(snapshot.data,/ok/);
});

test('headless worker restores alternate screen, scrollback, cursor, pending input and handles queries offline',async t=>{
  const { child, lines } = await start(t);
  async function call(op,values={}){
    child.stdin.write(JSON.stringify({id:'first',op,...values})+'\n');
    const result=JSON.parse((await lines.next()).value);assert.equal(result.ok,true);return result;
  }
  const write=(data,id='first')=>call('write',{id,data:Buffer.from(data).toString('base64')});
  await call('create',{columns:80,rows:24});
  await write('history\r\n\x1b[?1049h\x1b[2J\x1b[3;8H\x1b[31m中文 CLI state\x1b[0m\x1b]7;file:///work\x07');
  const query=await write('\x1b[6n');assert.deepEqual(query.responses,['\x1b[3;22R']);
  const screen=await call('snapshot');assert.match(screen.data,/history/);assert.match(screen.data,/1049h/);assert.match(screen.data,/中文 CLI state/);assert.equal(screen.cwd,'/work');
  assert.ok(!screen.data.includes('file:///work'));assert.ok(!screen.data.includes('\x1b[6n'));
  await call('create',{id:'second',columns:80,rows:24});await write(screen.data,'second');
  const restored=await call('snapshot',{id:'second'});assert.equal(restored.data,screen.data);
  await write('\x1b[32');const partial=await call('snapshot');assert.equal(Buffer.from(partial.pending,'base64').toString(),'\x1b[32');
  await call('create',{id:'third',columns:80,rows:24});
  await write(Buffer.concat([Buffer.from(partial.data),Buffer.from(partial.pending,'base64')]),'third');
  await write('mGREEN','third');
  await write('mGREEN');const finished=await call('snapshot');assert.equal(finished.pending,'');assert.match(finished.data,/GREEN/);
  assert.equal((await call('snapshot',{id:'third'})).data,finished.data);
  await call('resize',{columns:100,rows:30});assert.equal((await call('snapshot')).columns,100);
  await call('destroy');
});

test('worker snapshots preserve mouse encoding across attach and worker recovery', async t => {
  const { default: headless } = await import('@xterm/headless/lib-headless/xterm-headless.js');
  const { child, lines } = await start(t);
  async function call(op, values = {}) {
    child.stdin.write(JSON.stringify({id:'mouse',op,...values})+'\n');
    const result = JSON.parse((await lines.next()).value);
    assert.equal(result.ok,true);
    return result;
  }
  for (const [mode, encoding] of [['', 'DEFAULT'], ['\x1b[?1006h','SGR'], ['\x1b[?1016h','SGR_PIXELS'], ['\x1b[?1006h\x1b[?1006l','DEFAULT'], ['\x1b[?1016h\x1b[?1016l','DEFAULT']]) {
    await call('create',{columns:80,rows:24});
    const data = '\x1b[?1049h\x1b[?1002h' + mode;
    await call('write',{data:Buffer.from(data).toString('base64')});
    const snapshot = await call('snapshot');
    const terminal = new headless.Terminal({allowProposedApi:true});
    try {
      await new Promise(resolve => terminal.write(snapshot.data,resolve));
      assert.equal(terminal.modes.mouseTrackingMode,'drag');
      assert.equal(terminal._core.coreMouseService.activeEncoding,encoding);
      const reports = [];
      terminal.onData(data => reports.push(['text',data]));
      terminal.onBinary(data => reports.push(['binary',data]));
      terminal._core.coreMouseService.triggerMouseEvent({col:10,row:5,x:110,y:60,button:0,action:1,ctrl:false,alt:false,shift:false});
      assert.deepEqual(reports, encoding === 'DEFAULT' ? [['binary','\x1b[M +&']] : [['text',encoding === 'SGR' ? '\x1b[<0;11;6M' : '\x1b[<0;110;60M']]);
    } finally { terminal.dispose(); }
    await call('restore',{snapshot});
    assert.equal((await call('snapshot')).data,snapshot.data);
  }
  await call('write',{data:Buffer.from('\x1bc').toString('base64')});
  const reset = await call('snapshot');
  assert.ok(!reset.data.includes('[?1002h'));
  assert.ok(!reset.data.includes('[?1006h'));
  assert.ok(!reset.data.includes('[?1016h'));
});
