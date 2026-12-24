const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { test } = require('node:test');
const root = path.resolve(__dirname, '..');
const isFirefox = process.env.MUUSY_TEST_BROWSER_KIND === 'firefox';
const revision = isFirefox ? 'firefox-v8' : 'background-v10';
const bridgeDirectory = isFirefox ? 'Firefox Bridge' : 'Opera GX Bridge';
const source = fs.readFileSync(path.join(root, bridgeDirectory, 'background.js'), 'utf8');

function harness({ WebSocket, wakes = [], failInjection = false, failMain = false, failBridge = false, bridgeLoaded = false,
  injectionMessage = 'Cannot inject', originalDiscardable = true, session = {}, local = {}, commands = [], failCommandStorage = false } = {}) {
  const handlers = {};
  const updates = [];
  const injections = [];
  const posts = [];
  const alarms = {};
  let wanted = true;
  const tab = { id: 7, url: 'https://music.youtube.com/watch?v=test', active: false,
    autoDiscardable: originalDiscardable, discarded: false, frozen: false };
  const event = (name) => ({ addListener(callback) { handlers[name] = callback; } });
  let cursorReads=0;
  const storage = (data) => ({ async get(key) { if (key==="muusyCommandCursor") cursorReads++; return { [key]: data[key] }; }, async set(value) {
    if (failCommandStorage && 'muusyCommandCursor' in value) throw new Error('Storage unavailable');
    Object.assign(data, value);
  } });
  const bridge = () => ({ revision: revision, checkPlayback: () => ({ revision: revision, wanted }) });
  const context = vm.createContext({ WebSocket, console, URL, AbortController, setTimeout, clearTimeout,
    window: { __MUUSY_PAGE_PLAYER__: { apply: (action, generation) => ({ applied: true, action, generation }) },
      __MUUSY_ISLAND_BRIDGE_LOADED__: bridgeLoaded ? bridge() : undefined },
    fetch: async (url, options) => {
      if (failBridge) throw new Error('Native bridge offline');
      if (options?.body) posts.push(JSON.parse(options.body));
      return { ok: true, json: async () => url.includes('/commands?')
        ? commands.filter(command => command.id > Number(new URL(url).searchParams.get('after'))) : [] };
    },
    [isFirefox ? 'browser' : 'chrome']: { storage: { local: storage(local), session: storage(session) },
      alarms: { get: async (name) => alarms[name], create: async (name, value) => { alarms[name] = value; }, onAlarm: event('alarm') },
      runtime: { onInstalled: event('installed'), onStartup: event('startup'), onMessage: event('message') },
      tabs: { sendMessage: async (id,msg)=>wakes.push([id,msg.signal]), query: async () => [tab], update: async (id, value) => { updates.push({ id, ...value }); Object.assign(tab, value); },
        onUpdated: event('updated'), onRemoved: event('removed') },
      scripting: { executeScript: async (options) => {
        injections.push(options);
        if (failInjection) throw new Error(injectionMessage);
        if (failMain && options.files?.includes('page-player.js')) throw new Error('Cannot access contents of https://private.invalid/');
        if (options.func) return [{ frameId: 0, result: options.func(...options.args) }];
        if (options.files?.includes('content.js')) context.window.__MUUSY_ISLAND_BRIDGE_LOADED__ = bridge();
        return [{ frameId: 0, result: { revision: revision, wanted } }];
      } }
    } });
  vm.runInContext(source, context);
  return { get cursorReads(){return cursorReads}, handlers, updates, injections, posts, local, session, tab, alarms,
    setCommands(value) { commands = value; },
    setWanted(value) { wanted = value; }, async flush() { for (let i = 0; i < 80; i++) await Promise.resolve(); },
    send(message, sender = { tab, url: tab.url }) { return new Promise((resolve) => {
      if (!handlers.message(message, sender, resolve)) resolve(null);
    }); } };
}

test('all bridge variants have identical recovery/worker scripts and register both worlds', () => {
  for (const bridge of ['Chrome Bridge', 'Opera Bridge', 'Opera GX Bridge']) {
    for (const file of ['background.js', 'playback.js', 'page-player.js']) {
      assert.equal(fs.readFileSync(path.join(root, bridge, file), 'utf8'), fs.readFileSync(path.join(root, 'Opera GX Bridge', file), 'utf8'));
    }
    const manifest = JSON.parse(fs.readFileSync(path.join(root, bridge, 'manifest.json'), 'utf8'));
    assert.equal(manifest.content_scripts[0].world, 'MAIN');
    assert.equal(manifest.content_scripts[0].run_at, 'document_start');
    assert.deepEqual(manifest.content_scripts[1].js, ['playback.js', 'content.js']);
  }
});
test('worker startup recreates a missing alarm without activating tabs', async () => {
  const h = harness(); await h.flush();
  assert.equal(h.alarms['muusy-reconnect'].periodInMinutes, 0.5);
  assert.deepEqual(h.updates, [{ id: 7, autoDiscardable: false }]);
  assert.ok(h.injections.some(item => item.world === 'MAIN'));
  assert.equal(h.tab.active, false);
  assert.equal(h.local.muusyPlaybackLog.at(-1).event, 'background-wake');
});
test('manual pause restores the original discard setting', async () => {
  const h = harness(); await h.flush(); h.setWanted(false);
  h.handlers.alarm({ name: 'muusy-reconnect' }); await h.flush();
  assert.deepEqual(h.updates.at(-1), { id: 7, autoDiscardable: true });
});
test('an existing non-discardable tab remains non-discardable after pause', async () => {
  const h = harness({ originalDiscardable: false }); await h.flush(); h.setWanted(false);
  h.handlers.alarm({ name: 'muusy-reconnect' }); await h.flush();
  assert.equal(h.updates.at(-1).autoDiscardable, false);
});
test('manual pause restores the tab setting even when the desktop app is offline', async () => {
  const h = harness({ failBridge: true }); await h.flush();
  const reply = await h.send({ type: 'YMDI_STATE', revision: revision,
    payload: { playbackDiagnostics: { wanted: false } } });
  await h.flush();
  assert.equal(reply.ok, false);
  assert.equal(h.updates.at(-1).autoDiscardable, true);
});
test('worker restart retains ownership and can restore its previous setting', async () => {
  const h = harness({ session: { muusyProtectedTabs: { 7: true } } });
  h.setWanted(false); await h.flush();
  assert.equal(h.updates.at(-1).autoDiscardable, true);
});
test('failed script injection is persisted as a diagnostic, without URL or song data', async () => {
  const h = harness({ failInjection: true }); await h.flush();
  assert.equal(h.local.muusyPlaybackLog.at(-1).event, 'injection-failed');
  const diagnostic = JSON.stringify(h.posts);
  assert.ok(!diagnostic.includes('youtube.com') && !diagnostic.includes('watch?v='));
});
test('legacy or unrelated senders cannot retrieve commands or control players', async () => {
  const h = harness(); await h.flush();
  assert.equal(await h.send({ type: 'YMDI_COMMANDS' }), null);
  assert.equal(await h.send({ type: 'YMDI_PLAYER', revision: revision, action: 'play', generation: 1 },
    { tab: { id: 99, url: 'https://example.invalid/' }, url: 'https://example.invalid/' }), null);
  assert.equal(await h.send({ type: 'YMDI_PLAYER', revision: revision, action: 'delete', generation: 1 }), null);
  assert.equal(await h.send({ type: 'YMDI_PLAYER', revision: revision, action: 'next', generation: 1 }), null);
});
test('a valid player request runs in the sender tab without foreground activation', async () => {
  const h = harness(); await h.flush();
  const reply = await h.send({ type: 'YMDI_PLAYER', revision: revision, action: 'play', generation: 4 });
  assert.equal(reply.applied, true);
  assert.equal(h.injections.at(-1).target.tabId, 7);
  assert.equal(h.injections.at(-1).world, 'MAIN');
  assert.ok(h.updates.every(item => !('active' in item)));
});
test('page player respects media-session pause and rejects stale recovery generations', () => {
  const listeners = {};
  const mediaHandlers = {};
  let plays = 0;
  const video = { paused: true, ended: false, seeking: false, readyState: 4 };
  const document = { addEventListener(name, callback) { listeners[name] = callback; }, removeEventListener() {},
    dispatchEvent(event) { listeners[event.type]?.(event); },
    querySelector(selector) { return selector === 'video' ? video : { playVideo() { plays++; } }; } };
  const context = vm.createContext({ document, navigator: { mediaSession: { setActionHandler(action, handler) { mediaHandlers[action] = handler; } } },
    CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options.detail; } }, window: {} });
  vm.runInContext(fs.readFileSync(path.join(root, bridgeDirectory, 'page-player.js'), 'utf8'), context);
  listeners['muusy-playback-state']({ detail: JSON.stringify({ wanted: true, generation: 4 }) });
  assert.equal(context.window.__MUUSY_PAGE_PLAYER__.apply('play', 4).applied, true);
  listeners['muusy-media-intent'] = (event) => {
    if (event.detail === 'pause') listeners['muusy-playback-state']({ detail: JSON.stringify({ wanted: false, generation: 5 }) });
  };
  context.navigator.mediaSession.setActionHandler('pause', () => {});
  mediaHandlers.pause({ action: 'pause' });
  assert.equal(context.window.__MUUSY_PAGE_PLAYER__.apply('play', 4).applied, false);
  assert.equal(plays, 1);
});

test('failure in MAIN hook does not block isolated playback recovery', async () => {
  const h = harness({ failMain: true }); await h.flush();
  assert.ok(h.injections.some(item => item.files?.includes('content.js')));
  assert.equal(h.local.muusyPlaybackLog.at(-1).event, 'background-wake');
  assert.equal(h.local.muusyPlaybackLog.find(item => item.event === 'player-hook-failed').error, 'Main-AccessDenied');
  assert.equal(h.tab.autoDiscardable, false);
  assert.ok(!JSON.stringify(h.posts).includes('private.invalid'));
});

test('background alarms check the existing controller without repeatedly reinstalling hooks', async () => {
  const h = harness({ bridgeLoaded: true, failMain: true }); await h.flush();
  h.handlers.alarm({ name: 'muusy-reconnect' }); await h.flush();
  assert.equal(h.injections.length, 2);
  assert.ok(h.injections.every(item => item.func && item.injectImmediately === true));
  assert.equal(h.local.muusyPlaybackLog.at(-1).event, 'background-wake');
});

test('a missing frame has a useful diagnostic without its private URL', async () => {
  const h = harness({ failInjection: true, injectionMessage: 'No frame with id 0 in tab at https://private.invalid' });
  await h.flush();
  assert.equal(h.local.muusyPlaybackLog.at(-1).error, 'Probe-NoFrame');
  assert.ok(!JSON.stringify(h.posts).includes('private.invalid'));
});

const commandPoll = { type: 'YMDI_COMMANDS', revision: revision, after: 0 };
test('first connection drops historical commands and delivers a newly issued command once', async () => {
  const h = harness({ commands: [{ id: 101, action: 'next' }] }); await h.flush();
  assert.equal((await h.send(commandPoll)).commands.length, 0);
  h.setCommands([{ id: 101, action: 'next' }, { id: 102, action: 'play' }]);
  assert.equal((await h.send(commandPoll)).commands[0].id, 102);
  assert.equal((await h.send(commandPoll)).commands.length, 0);
});

test('page reload and worker restart do not replay a previously delivered Next', async () => {
  const local = { muusyCommandCursor: 100 };
  const commands = [{ id: 101, action: 'next' }];
  const h = harness({ local, commands }); await h.flush();
  assert.equal((await h.send(commandPoll)).commands.length, 1);
  assert.equal((await h.send(commandPoll)).commands.length, 0);
  const restarted = harness({ local, commands }); await restarted.flush();
  assert.equal((await restarted.send(commandPoll)).commands.length, 0);
});

test('concurrent pollers cannot each execute the same toggle or skip', async () => {
  const h = harness({ local: { muusyCommandCursor: 100 }, commands: [{ id: 101, action: 'next' }] });
  await h.flush();
  const replies = await Promise.all([h.send(commandPoll), h.send(commandPoll)]);
  assert.equal(replies.reduce((count, reply) => count + reply.commands.length, 0), 1);
});

test('a failed checkpoint write does not deliver a command that could replay later', async () => {
  const h = harness({ local: { muusyCommandCursor: 100 }, commands: [{ id: 101, action: 'next' }], failCommandStorage: true });
  await h.flush();
  const reply = await h.send(commandPoll);
  assert.equal(reply.ok, false);
  assert.equal(reply.commands.length, 0);
});

if (isFirefox) {
  test('Firefox manifest uses event pages, stable identity, and declared local player data', () => {
    const manifest = JSON.parse(fs.readFileSync(path.join(root, 'Firefox Bridge/manifest.json'), 'utf8'));
    assert.deepEqual(manifest.background.scripts, ['background.js']);
    assert.equal(manifest.background.service_worker, undefined);
    assert.equal(manifest.browser_specific_settings.gecko.id, 'muusy-island@local.marvin');
    assert.deepEqual(manifest.browser_specific_settings.gecko.data_collection_permissions.required, ['browsingActivity', 'websiteContent']);
    assert.deepEqual(manifest.host_permissions, ['https://music.youtube.com/*', 'http://127.0.0.1:8765/*']);
    assert.equal(manifest.content_scripts[0].world, 'MAIN');
  });
  test('Firefox leaves technical diagnostics inside its local extension storage', async () => {
    const h = harness(); await h.flush();
    await h.send({ type: 'YMDI_STATE', revision, payload: { title: 'Track fixture', playing: true,
      playbackDiagnostics: { wanted: true, event: 'playing', current: 10 } } });
    assert.ok(h.local.muusyPlaybackLog.length > 0);
    assert.ok(h.posts.some(item => item.title === 'Track fixture'));
    assert.ok(h.posts.every(item => !item.workerDiagnostics && !item.playbackDiagnostics));
  });
  test('Firefox skips unsupported tab-discard controls without failing playback startup', async () => {
    const h = harness(); h.tab.autoDiscardable = undefined; await h.flush();
    assert.equal(h.updates.length, 0);
    assert.equal(h.local.muusyPlaybackLog.at(-1).event, 'background-wake');
  });
  test('Firefox forwards explicit Pause to MAIN without activating the tab', async () => {
    const h = harness(); await h.flush();
    const reply = await h.send({ type: 'YMDI_PLAYER', revision, action: 'pause', generation: 5 });
    assert.equal(reply.applied, true);
    assert.equal(h.injections.at(-1).args[0], 'pause');
    assert.equal(h.injections.at(-1).world, 'MAIN');
    assert.ok(h.updates.every(item => !('active' in item)));
  });
}

test('wrong tab does not swallow a queue click or replay it', async()=>{
 const h=harness({local:{muusyCommandCursor:100},commands:[{id:101,action:'queue',queueToken:'aaaaaaaaaaaaaaaa:1',expiresAt:Date.now()+10000}]});
 await h.flush();
 const poll=queuePage=>h.send({...commandPoll,queuePage});
 assert.equal((await poll('bbbbbbbbbbbbbbbb')).commands.length,0);
 assert.equal((await poll('aaaaaaaaaaaaaaaa')).commands.length,1);
 assert.equal((await poll('aaaaaaaaaaaaaaaa')).commands.length,0);
});

test('25 consecutive empty polls share one durable cursor read',async()=>{
 const h=harness({local:{muusyCommandCursor:100},commands:[]});await h.flush();
 for(let i=0;i<25;i++)assert.equal((await h.send(commandPoll)).commands.length,0);
 assert.equal(h.cursorReads,1);
 h.setCommands([{id:101,action:'next'}]);
 assert.equal((await h.send(commandPoll)).commands.length,1);
 assert.equal(h.local.muusyCommandCursor,101);
 assert.equal((await h.send(commandPoll)).commands.length,0);
});

test('notification, close and HTTP fallback never replay a command',async()=>{
 const sockets=[],wakes=[];
 class Socket {constructor(url,proto){this.url=url;this.proto=proto;sockets.push(this)}}
 const h=harness({WebSocket:Socket,wakes,local:{muusyCommandCursor:100}});
 await h.flush();
 const poll=()=>h.send({...commandPoll,queuePage:'aaaaaaaaaaaaaaaa'});
 assert.equal((await poll()).push,false);
 const ws=sockets[0];
 assert.equal(ws.proto,'muusy.v2');assert.equal(ws.url,'ws://127.0.0.1:8765/events');
 ws.onmessage({data:'ready'});ws.onmessage({data:'next'});
 h.setCommands([{id:101,action:'next'}]);ws.onmessage({data:'changed'});
 const command=await poll();assert.equal(command.push,true);assert.equal(command.commands.length,1);
 ws.onclose();const stale=await poll();assert.equal(stale.push,false);assert.equal(stale.commands.length,0);
 assert.deepEqual(wakes,[[7,'ready'],[7,'changed'],[7,'offline']]);
 assert.equal(sockets.length,1);
});


test('volume reaches only the owning tab, once', async()=>{
 const h=harness({local:{muusyCommandCursor:100},commands:[{id:101,action:'volume',delta:2,queueToken:'aaaaaaaaaaaaaaaa:volume',expiresAt:Date.now()+2000}]});
 await h.flush();
 const poll=queuePage=>h.send({...commandPoll,queuePage});
 assert.equal((await poll('bbbbbbbbbbbbbbbb')).commands.length,0);
 assert.equal((await poll('aaaaaaaaaaaaaaaa')).commands.length,1);
 assert.equal((await poll('aaaaaaaaaaaaaaaa')).commands.length,0);
});
test('player volume is relative, clamped and respects mute, tab origin and expiry',()=>{
 let volume=35, muted=false;
 const player={getVolume:()=>volume,setVolume:v=>{volume=v},isMuted:()=>muted};
 const ctx={document:{querySelector:s=>s==='#movie_player'?player:null},location:{origin:'https://music.youtube.com'}};
 vm.runInNewContext(source.slice(source.indexOf('function changeMusicVolume(')),ctx);
 const change=d=>ctx.changeMusicVolume(d,Date.now()+1500);
 assert.equal(change(-2),33);assert.equal(change(2),35);volume=99;assert.equal(change(2),100);
 muted=true;assert.equal(change(-2),null);muted=false;assert.equal(ctx.changeMusicVolume(-2,1),null);
 ctx.location.origin='https://www.youtube.com';assert.equal(change(-2),null);assert.equal(volume,100);
});

test('fresh install keeps a new command while rejecting old history',async()=>{
 const h=harness(); await h.flush();
 const id=Date.now()+1;
 h.setCommands([{id:100,action:'next'},{id,action:'prev'}]);
 assert.deepEqual(Array.from((await h.send(commandPoll)).commands,c=>c.id),[id]);
 assert.equal((await h.send(commandPoll)).commands.length,0);
});
test('direct push targets a single page and HTTP recovery does not repeat it',async()=>{
 const sockets=[];
 class Socket {constructor(){sockets.push(this)}}
 const h=harness({WebSocket:Socket,local:{muusyCommandCursor:100}}); await h.flush();
 const poll=queuePage=>h.send({...commandPoll,queuePage});
 const a='aaaaaaaaaaaaaaaa',b='bbbbbbbbbbbbbbbb';
 await poll(a);
 const ws=sockets[0];
 const command={id:101,action:'next',queueToken:a+':control',expiresAt:Date.now()+2000};
 ws.onmessage({data:JSON.stringify({commands:[command]})});
 assert.equal((await poll(b)).commands.length,0);
 assert.equal((await poll(a)).commands[0].id,101);
 h.setCommands([command]);
 ws.onclose();
 assert.equal((await poll(a)).commands.length,0);
});
