const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

const exportsObject = {};
const source = fs.readFileSync(
  path.join(__dirname, "../src/pages/public-audio/wavRecording.ts"),
  "utf8",
);
vm.runInNewContext(ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
}).outputText, { exports: exportsObject, Blob });
const { createWavRecording, MAX_RECORDING_SECONDS } = exportsObject;

function pcm(...samples) {
  const view = new DataView(new ArrayBuffer(samples.length * 2));
  samples.forEach((sample, index) => view.setInt16(index * 2, sample, true));
  return view.buffer;
}

test("WAV keeps stereo PCM samples and preserves gaps on the listening timeline", async () => {
  const recording = createWavRecording(16000, 2, 10);
  recording.append(pcm(1234, -1234), 10);
  recording.append(pcm(4321, -4321), 10 + 4 / 16000);
  const wave = recording.finish(10 + 6 / 16000);
  assert.equal(wave.type, "audio/wav");
  const bytes = Buffer.from(await wave.arrayBuffer());
  assert.equal(bytes.toString("ascii", 0, 4), "RIFF");
  assert.equal(bytes.toString("ascii", 8, 16), "WAVEfmt ");
  assert.equal(bytes.readUInt32LE(4), bytes.length - 8);
  assert.equal(bytes.readUInt16LE(20), 1);
  assert.equal(bytes.readUInt16LE(22), 2);
  assert.equal(bytes.readUInt32LE(24), 16000);
  assert.equal(bytes.readUInt16LE(34), 16);
  assert.equal(bytes.toString("ascii", 36, 40), "data");
  assert.equal(bytes.readUInt32LE(40), 24);
  assert.deepEqual(Array.from({ length: 12 }, (_, i) => bytes.readInt16LE(44 + i * 2)),
    [1234, -1234, 0, 0, 0, 0, 0, 0, 4321, -4321, 0, 0]);
});

test("recording is capped on whole frames and no silent-only file is exported", async () => {
  const recording = createWavRecording(2, 1, 0);
  assert.equal(recording.finish(10), undefined);
  recording.append(pcm(10, 20), MAX_RECORDING_SECONDS - 0.5);
  const bytes = Buffer.from(await recording.finish(MAX_RECORDING_SECONDS + 10).arrayBuffer());
  assert.equal(bytes.readUInt32LE(40), MAX_RECORDING_SECONDS * 4);
  assert.equal(bytes.readInt16LE(bytes.length - 2), 10);
});
