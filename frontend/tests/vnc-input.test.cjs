const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");
const { i18n, i18nRequire } = require("./support/i18n-stub.cjs");

const source = fs.readFileSync(path.join(__dirname, "../src/pages/system/vnc/vncInput.ts"), "utf8");
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
}).outputText;
const output = { exports: {} };
vm.runInNewContext(compiled, { require: i18nRequire, exports: output.exports });
const vnc = output.exports;
// Values created inside the vm realm have foreign prototypes.
const plain = (value) => JSON.parse(JSON.stringify(value));

function loadInputHelper(name, globals = {}, modules = {}) {
  const file = path.join(__dirname, "../src/pages/system/vnc", name + ".ts");
  const { outputText } = ts.transpileModule(fs.readFileSync(file, "utf8"), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
  });
  const exports = {};
  vm.runInNewContext(outputText, { exports, setTimeout, clearTimeout, ...globals,
    require: (id) => modules[id] ?? (id === "./vncInput" ? vnc : i18nRequire(id)),
  });
  return exports;
}

test("direct touch distinguishes small pinches from remote taps and scrolling", () => {
  const { RemoteViewport } = loadInputHelper("../remote-desktop/remoteViewport");
  const { attachViewportTouch } = loadInputHelper("../remote-desktop/viewportTouch", {}, {
    "../vnc/vncInput": vnc,
  });
  const container = Object.assign(new EventTarget(), {
    clientWidth: 320, clientHeight: 240,
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 320, height: 240 }),
  });
  const canvas = { style: {} };
  let scale = 1;
  const viewport = new RemoteViewport(container, {
    getElement: () => canvas, getWidth: () => 640, getHeight: () => 480,
    getScale: () => scale, scale: (next) => { scale = next; },
  });
  viewport.layout();
  const observer = attachViewportTouch(container, viewport);
  function touch(type, positions) {
    const touches = positions.map(([clientX, clientY]) => ({ clientX, clientY }));
    container.dispatchEvent(Object.assign(new Event(type), { touches }));
  }
  touch("touchstart", [[100, 100], [180, 100]]);
  touch("touchmove", [[100, 110], [180, 110]]);
  assert.equal(observer.handled(), false);
  assert.equal(scale, 0.5);
  touch("touchend", []);

  touch("touchstart", [[100, 100], [180, 100]]);
  touch("touchmove", [[95, 100], [185, 100]]);
  assert.equal(observer.handled(), true);
  assert.equal(scale, 0.5625);
  assert.equal(canvas.style.left, "-17.5px");
  touch("touchmove", [[103, 100], [193, 100]]);
  assert.equal(canvas.style.left, "-9.5px");
  touch("touchend", []);
  viewport.fit();
  assert.equal(scale, 0.5);
  assert.equal(canvas.style.left, "0px");

  touch("touchstart", [[100, 100], [180, 100]]);
  touch("touchend", []);
  assert.equal(observer.handled(), false);
  observer.detach();
});

test("legacy VNC paste preserves Unicode without modifying the clipboard or sending Ctrl+V", () => {
  const { sendVncClipboard } = loadInputHelper("vncClipboard");
  const copied = [], typed = [];
  const peer = { clipboardPasteFrom: (s) => copied.push(s), sendKey: (k) => typed.push(k) };
  assert.equal(sendVncClipboard(peer, "café", false), "copied");
  assert.equal(sendVncClipboard(peer, "中🙂", true), "typed");
  assert.equal(sendVncClipboard(peer, "中", false), "unsupported");
  assert.equal(sendVncClipboard(peer, "中\n文", true), "unsupported");
  assert.deepEqual(typed, [0x01004e2d, 0x0101f642]);
  assert.deepEqual(copied, ["café"]);
  peer._clipboardServerCapabilitiesFormats = { 1: true };
  peer._clipboardServerCapabilitiesActions = { [1 << 27]: true };
  assert.equal(sendVncClipboard(peer, "中🙂\n文", false), "copied");
  assert.equal(copied.at(-1), "中🙂\n文");
});

test("soft keyboard delivers committed edits and both IME event orders once", async () => {
  const { bindRemoteKeyboard } = loadInputHelper("remoteKeyboard");
  const field = Object.assign(new EventTarget(), { value: "", setSelectionRange() {} });
  const received = [];
  const unbind = bindRemoteKeyboard(field, value => received.push(value), key => received.push(key.code));
  const emit = (name, props) => field.dispatchEvent(Object.assign(new Event(name, {cancelable:true}), props));
  const marker = field.value;
  field.value += "ab";
  emit("input", { inputType: "insertText", data: null });
  for (const finalInput of [true, false]) {
    emit("compositionstart");
    field.value += "zhong";
    emit("input", { isComposing: true });
    emit("keydown", { key: "Enter", isComposing: true });
    field.value = marker + "中🙂";
    emit("compositionend", { data: "中🙂" });
    if (finalInput) emit("input", { inputType: "insertCompositionText" });
    await new Promise(resolve => setTimeout(resolve, 5));
  }
  emit("compositionstart");
  field.value += "quxiao";
  emit("compositionend", { data: "" });
  field.value = "";
  emit("input", { inputType: "deleteContentBackward" });
  field.value += "\n";
  emit("input", { inputType: "insertLineBreak" });
  assert.equal(emit("keydown", { key: "Enter" }), false);
  unbind();
  field.value += "ignored";
  emit("input");
  assert.deepEqual(received, ["a","b","中","🙂","中","🙂","Backspace","\n","Enter"]);
});

test("typed characters map to X11 keysyms without scancodes", () => {
  assert.deepEqual(plain(vnc.charStroke("a")), { keysym: 0x61, code: "" });
  assert.deepEqual(plain(vnc.charStroke("A")), { keysym: 0x41, code: "" });
  assert.deepEqual(plain(vnc.charStroke("é")), { keysym: 0xe9, code: "" });
  assert.deepEqual(plain(vnc.charStroke("中")), { keysym: 0x01000000 | 0x4e2d, code: "" });
  assert.equal(vnc.charStroke("\n").keysym, vnc.KEYS.enter.keysym);
  assert.equal(vnc.charStroke("\u0007"), null);
  assert.equal(vnc.textStrokes("a\r\nb").length, 3);
});

test("combos press in order and release in reverse", () => {
  const sequence = vnc.comboSequence([vnc.KEYS.ctrl, vnc.KEYS.alt, vnc.KEYS.delete]);
  assert.deepEqual(plain(
    sequence.map(({ stroke, down }) => `${down ? "+" : "-"}${stroke.code}`)),
    ["+ControlLeft", "+AltLeft", "+Delete", "-Delete", "-AltLeft", "-ControlLeft"],
  );
});

test("latched modifiers wrap the next key once, in a stable order", () => {
  const strokes = vnc.withModifiers(["shift", "ctrl"], [vnc.letterKey("c")]);
  assert.deepEqual(plain(strokes.map((stroke) => stroke.code)), ["ControlLeft", "ShiftLeft", "KeyC"]);
  // A shortcut that already holds Ctrl does not press it twice.
  const deduped = vnc.withModifiers(["ctrl"], [vnc.KEYS.ctrl, vnc.letterKey("v")]);
  assert.deepEqual(plain(deduped.map((stroke) => stroke.code)), ["ControlLeft", "KeyV"]);
});

test("shortcut presets are unique and cover the common remote keys", () => {
  const ids = vnc.VNC_SHORTCUTS.map((shortcut) => shortcut.id);
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ["ctrl-alt-del", "task-manager", "switch-window", "copy", "paste", "f12"]) {
    assert.ok(ids.includes(id), id);
  }
  assert.equal(vnc.functionKey(12).keysym, 0xffc9);
});

function gesture() {
  const pad = new vnc.TrackpadGesture({ speed: 2 });
  pad.setBounds(800, 600, true);
  return pad;
}

test("one finger moves the cursor relatively and stays inside the screen", () => {
  const pad = gesture();
  pad.start([{ x: 100, y: 100 }], 0);
  const [move] = pad.move([{ x: 110, y: 95 }]);
  assert.deepEqual(plain(move), { type: "move", x: 420, y: 290, buttons: 0 });
  pad.move([{ x: 2000, y: -2000 }]);
  assert.deepEqual(plain(pad.cursor), { x: 799, y: 0 });
  assert.deepEqual(plain(pad.end([], 100)), []);
});

test("taps click at the cursor; two-finger taps and armed taps right-click", () => {
  const pad = gesture();
  pad.start([{ x: 10, y: 10 }], 0);
  assert.deepEqual(plain(pad.end([], 120)), [{ type: "click", x: 400, y: 300, button: 0 }]);

  pad.start([{ x: 10, y: 10 }], 1000);
  pad.start([{ x: 10, y: 10 }, { x: 60, y: 10 }], 1010);
  assert.deepEqual(plain(pad.end([{ x: 60, y: 10 }], 1100)), []);
  assert.equal(pad.end([], 1120)[0].button, 2);

  pad.start([{ x: 10, y: 10 }], 2000);
  assert.equal(pad.end([], 2100, 2)[0].button, 2);

  pad.start([{ x: 10, y: 10 }], 3000);
  assert.deepEqual(plain(pad.end([], 3600)), [], "a slow touch is not a tap");
});

test("two fingers scroll instead of moving the cursor", () => {
  const pad = gesture();
  pad.start([{ x: 0, y: 100 }, { x: 40, y: 100 }], 0);
  const actions = pad.move([{ x: 0, y: 80 }, { x: 40, y: 80 }]);
  assert.equal(actions[0].type, "scroll");
  assert.ok(actions[0].deltaY > 0, "fingers moving up scroll the page down");
  assert.deepEqual(plain(pad.cursor), { x: 400, y: 300 });
  assert.deepEqual(plain(pad.end([], 50)), [], "a scroll never clicks");
});

test("a long press drags with the left button held", () => {
  const pad = gesture();
  pad.start([{ x: 10, y: 10 }], 0);
  assert.deepEqual(plain(pad.longPress()), [{ type: "down", x: 400, y: 300, button: 0 }]);
  assert.equal(pad.move([{ x: 20, y: 10 }])[0].buttons, 1);
  assert.deepEqual(plain(pad.end([], 900)), [{ type: "up", x: 420, y: 300, button: 0 }]);

  pad.start([{ x: 10, y: 10 }], 1000);
  pad.move([{ x: 40, y: 10 }]);
  assert.deepEqual(plain(pad.longPress()), [], "moving first cancels the long press");
  pad.end([], 1100);

  pad.start([{ x: 10, y: 10 }], 2000);
  pad.longPress();
  assert.deepEqual(plain(pad.cancel()), [{ type: "up", x: 480, y: 300, button: 0 }]);
});

test("rescaling the display keeps the cursor on the same remote pixel", () => {
  const pad = gesture();
  pad.start([{ x: 0, y: 0 }], 0);
  pad.move([{ x: 50, y: 25 }]);
  assert.deepEqual(plain(pad.cursor), { x: 500, y: 350 });
  pad.setBounds(400, 300);
  assert.deepEqual(plain(pad.cursor), { x: 250, y: 175 });
  pad.setBounds(400, 300, true);
  assert.deepEqual(plain(pad.cursor), { x: 200, y: 150 });
});

test("with pinch on, spreading fingers zoom and never click", () => {
  const pad = new vnc.TrackpadGesture({ pinch: true });
  pad.setBounds(800, 600, true);
  pad.start([{ x: 100, y: 100 }, { x: 200, y: 100 }], 0);
  const [first] = pad.move([{ x: 90, y: 100 }, { x: 210, y: 100 }]);
  assert.deepEqual(plain(first), { type: "pinch", x: 150, y: 100, scale: 1.2, deltaX: 0, deltaY: 0 });
  const [zoom] = pad.move([{ x: 50, y: 110 }, { x: 250, y: 110 }]);
  assert.equal(zoom.type, "pinch");
  assert.deepEqual(plain({ x: zoom.x, y: zoom.y, deltaY: zoom.deltaY }), { x: 150, y: 110, deltaY: 10 });
  assert.ok(Math.abs(zoom.scale - 200 / 120) < 1e-9);
  // The finger left behind does not drag the cursor, and lifting does not click.
  assert.deepEqual(plain(pad.end([{ x: 250, y: 110 }], 100)), []);
  assert.deepEqual(plain(pad.move([{ x: 300, y: 150 }])), []);
  assert.deepEqual(plain(pad.end([], 150)), []);
  assert.deepEqual(plain(pad.cursor), { x: 400, y: 300 });
});

test("with pinch on, two fingers moving together still scroll", () => {
  const pad = new vnc.TrackpadGesture({ pinch: true });
  pad.setBounds(800, 600, true);
  pad.start([{ x: 100, y: 100 }, { x: 200, y: 100 }], 0);
  const [scroll] = pad.move([{ x: 100, y: 120 }, { x: 200, y: 120 }]);
  assert.equal(scroll.type, "scroll");
  const [later] = pad.move([{ x: 90, y: 140 }, { x: 215, y: 140 }]);
  assert.equal(later.type, "scroll");
});

function clipboardFixture(protocol) {
  const session = protocol + ":active";
  const surface = { dataset: { remoteClipboard: session } };
  const document = { hasFocus: () => true, visibilityState: "visible", activeElement: { closest: () => surface } };
  const local = [], writes = [], chords = [], releases = [], preferences = new Map(), timers = new Map();
  const window = new EventTarget();
  let next = 0;
  window.setTimeout = (fn) => { timers.set(++next,fn); return next; };
  window.clearTimeout = (id) => timers.delete(id);
  const target = {
    session, write(text) { writes.push(text); return true; },
    strokes(keys) { chords.push(Array.from(keys, key => key.code)); },
    release(key) { releases.push(key.code); },
  };
  const clipboard = loadInputHelper("remoteClipboard", {
    Event, window, document, navigator: { clipboard: { async writeText(text) { local.push(text); } } },
  }, { "./viewerPrefs": {
    storedFlag: (key, fallback) => preferences.get(key) ?? fallback(),
    storeFlag: (key, value) => preferences.set(key, value),
  } });
  const disconnect = clipboard.listenForRemotePaste(() => target);
  const emit = (type, props) => {
    const event = Object.assign(new Event(type, { cancelable: true }), props);
    window.dispatchEvent(event);
    return event;
  };
  const paste = text => emit("paste", { clipboardData: { types: ["text/plain"], getData: () => text } });
  const flush = () => { for (const callback of timers.values()) callback(); timers.clear(); };
  return { session, document, surface, local, writes, chords, releases, clipboard, disconnect, target, emit, paste, flush };
}

for (const protocol of ["vnc","rdp"]) {
  test(protocol + " forwards one native text paste and isolates remote clipboard offers", () => {
    const f = clipboardFixture(protocol);
    assert.equal(f.clipboard.clipboardEnabled(), true);
    f.emit("keydown",{ code:"ControlLeft",ctrlKey:true });
    assert.equal(f.emit("keydown",{ code:"KeyV",ctrlKey:true }).defaultPrevented,false);
    assert.equal(f.paste("你好\n世界").defaultPrevented,true);
    f.flush();
    assert.deepEqual(f.writes,["你好\n世界"]);
    assert.deepEqual(f.releases,["ControlLeft"]);
    assert.deepEqual(f.chords,[["ControlLeft","KeyV"]]);
    f.clipboard.receiveRemoteText(f.session,"remote copy");
    f.clipboard.receiveRemoteText(protocol + ":other","wrong session");
    f.document.visibilityState = "hidden";
    f.clipboard.receiveRemoteText(f.session,"background");
    assert.deepEqual(f.local,["remote copy"]);
    f.document.visibilityState = "visible";
    f.paste("before switching");
    f.surface.dataset.remoteClipboard = protocol + ":other";
    f.flush();
    assert.equal(f.chords.length,1);
    assert.equal(f.paste("after switching").defaultPrevented,false);
    f.surface.dataset.remoteClipboard = f.session;
    f.clipboard.setClipboardEnabled(false);
    assert.equal(f.paste("disabled").defaultPrevented,false);
    f.clipboard.receiveRemoteText(f.session,"disabled");
    assert.deepEqual(f.local,["remote copy"]);
    f.disconnect();
  });
}
test("typed legacy VNC paste and unmount never send an extra Ctrl+V", () => {
  const f = clipboardFixture("vnc");
  f.target.write = text => { f.writes.push(text); return "typed"; };
  f.paste("字符");
  f.flush();
  assert.deepEqual(f.writes,["字符"]);
  assert.deepEqual(f.chords,[]);
  f.target.write = () => true;
  f.paste("pending");
  f.disconnect();
  f.flush();
  assert.deepEqual(f.chords,[]);
});

test("software keyboard keeps the zoomed VNC cursor visible without any pointer movement", () => {
  const visualViewport = Object.assign(new EventTarget(), { height: 720, offsetTop: 0 });
  const window = Object.assign(new EventTarget(), { visualViewport, clearTimeout });
  const callbacks = [];
  const cleanups = [];
  const stage = Object.assign(new EventTarget(), {
    getBoundingClientRect: () => ({left:0,top:0,height:visualViewport.height,width:390}),
  });
  let top = 0;
  const target = { getBoundingClientRect: () => ({left:0,top,height:1000,width:1000}) };
  const cursor = {style:{},classList:{add(){},toggle(){},remove(){}}};
  const {useVncPointerModes} = loadInputHelper("useVncPointerModes", {
    window,
    requestAnimationFrame: f => {callbacks.push(f);return callbacks.length;},
    cancelAnimationFrame: ()=>{},
    ResizeObserver: class {observe(){} disconnect(){}},
  }, {react:{useRef:current=>({current}),useEffect:cb=>{const off=cb();if(off)cleanups.push(off);}}});
  useVncPointerModes({
    stageRef:{current:stage},cursorRef:{current:cursor},enabled:true,trackpad:true,
    surface:{element:()=>target},
    onCursorMove:(_,y)=>{top-=Math.max(0,y-visualViewport.height+48);},
  });
  callbacks.shift()();
  assert.equal(top,0);
  visualViewport.height=350;
  visualViewport.dispatchEvent(new Event("resize"));
  callbacks.shift()();
  assert.equal(top,-198);
  assert.match(cursor.style.transform,/302px/);
  cleanups.forEach(f=>f());
  visualViewport.dispatchEvent(new Event("resize"));
  assert.equal(callbacks.length,0);
});

test("direct-touch VNC follows the tapped field after a keyboard resize", () => {
  const visualViewport = new EventTarget();
  const callbacks = [];
  const cleanups = [];
  const stage = new EventTarget();
  let box = { left: -40, top: 0, width: 800, height: 600 };
  const points = [];
  const { useVncPointerModes } = loadInputHelper("useVncPointerModes", {
    window: { visualViewport },
    Element: class {},
    requestAnimationFrame: fn => callbacks.push(fn),
    cancelAnimationFrame: () => {},
    ResizeObserver: class { observe() {} disconnect() {} },
  }, { react: { useRef: current => ({ current }), useEffect: fn => {
    const off = fn();
    if (off) cleanups.push(off);
  } } });
  useVncPointerModes({
    stageRef: { current: stage },
    cursorRef: { current: null },
    enabled: true,
    trackpad: false,
    surface: { element: () => ({ getBoundingClientRect: () => box }) },
    onCursorMove: (x, y) => points.push([x, y]),
  });
  stage.dispatchEvent(Object.assign(new Event("pointerup"), {
    isPrimary: true, pointerType: "touch", clientX: 160, clientY: 450,
  }));
  box = { left: -10, top: -20, width: 400, height: 300 };
  visualViewport.dispatchEvent(new Event("resize"));
  callbacks.shift()();
  assert.deepEqual(points, [[90, 205]]);
  cleanups.forEach(fn => fn());
  visualViewport.dispatchEvent(new Event("resize"));
  assert.equal(callbacks.length, 0);
});

test("only the inactive noVNC viewer's body cursor is suppressed", () => {
  const { VncConnection } = loadInputHelper("VncConnection", {}, {
    "@novnc/novnc": { default: class {} },
    "../remote-desktop/remoteViewport": {},
    "../remote-desktop/viewportTouch": {},
  });
  function viewer() {
    const cursor = { style: {visibility: "visible", opacity: ""} };
    return Object.assign(Object.create(VncConnection.prototype), {
      _cursor: {_canvas: cursor},
      blur() { this.blurred = true; },
    });
  }
  const old = viewer(), current = viewer();
  old.setViewerActive(false);
  assert.ok(old.blurred);
  assert.equal(old._cursor._canvas.style.opacity, "0");
  assert.equal(current._cursor._canvas.style.opacity, "");
  old.setViewerActive(true);
  assert.equal(old._cursor._canvas.style.opacity, "");
  assert.equal(old._cursor._canvas.style.visibility, "hidden");
});

test("remote keyboard retains focus on desktop taps and releases on toggle", () => {
  const document = {activeElement:null};
  class Element { closest(selector) { return selector === ".vnc-viewer-stage"; } }
  const events = new Map();
  const workspace = {current:{
    addEventListener(name,fn) { events.set(name,fn); },
    removeEventListener(name,fn) { if(events.get(name)===fn)events.delete(name); },
  }};
  const field = {current:{
    focus() { document.activeElement = this; },
    blur() { document.activeElement = null; },
  }};
  let owner, cleanup;
  const { useRemoteKeyboard } = loadInputHelper("../remote-desktop/useRemoteKeyboard",
    {document, Element}, {react:{
      useState: () => [owner, value => { owner = value; }],
      useLayoutEffect(fn) { cleanup?.();cleanup=fn(); },
    }});
  const render = () => useRemoteKeyboard(workspace, field, "session");
  render().toggle();
  const keyboard = render();
  assert.equal(keyboard.pinned, true);
  assert.equal(document.activeElement,field.current);
  let prevented = false;
  field.current.blur();
  const target = new Element();
  events.get("pointerdown")({target, type:"pointerdown"});
  assert.equal(document.activeElement,field.current);
  events.get("mousedown")({target, type:"mousedown", preventDefault(){prevented=true;}});
  assert.equal(prevented,true);
  keyboard.toggle();
  assert.equal(render().pinned,false);
  assert.equal(document.activeElement,null);
  assert.equal(events.size,0);
});

test("the shared quick commands produce one Enter per line for VNC and RDP", () => {
  const {sshCommandInput}=loadInputHelper("../ssh/sshCommands");
  for (const auto_enter of [false,true]) {
    const text=sshCommandInput({command:"A\r\nB\n",auto_enter});
    const sequence=plain(vnc.textStrokes(text)).map(k=>k.keysym);
    assert.deepEqual(sequence,auto_enter?[65,65293,66,65293]:[65,65293,66]);
  }
});
