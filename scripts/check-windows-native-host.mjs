import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

// Exercise the actual packaged .NET bridge and JS host without modifying user registration.
const source = path.resolve(process.argv[2] || 'dist/windows/Video Downloadest/NativeHost');
const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'Video Downloadest host test '));
let child;
try {
  const host = path.join(temp, 'NativeHost');
  await fs.cp(source, host, { recursive: true });
  const dataDirectory = path.join(temp, 'Videos');
  const logPath = path.join(temp, 'Logs', 'native-host.log');
  await fs.writeFile(path.join(host, 'runtime.json'), JSON.stringify({
    node: process.execPath, ffmpeg: 'unused-in-transfer-test', dataDirectory, logPath
  }));
  const executable = path.join(host, process.platform === 'win32'
    ? 'VideoDownloadestNativeHost.exe' : 'VideoDownloadestNativeHost');
  child = spawn(executable, ['chrome-extension://nifpakplfpdbabogkojdegnnkkpkckpd/'], {
    stdio: ['pipe', 'pipe', 'pipe'], timeout: 15000
  });
  const closed = once(child, 'close');
  let stderr = '';
  child.stderr.on('data', bytes => { stderr += bytes; });
  let buffer = Buffer.alloc(0);
  const pending = new Map();
  child.stdout.on('data', bytes => {
    buffer = Buffer.concat([buffer, bytes]);
    while (buffer.length >= 4) {
      const size = buffer.readUInt32LE();
      assert.ok(size <= 1024 * 1024, 'stdout must contain protocol frames only');
      if (buffer.length < size + 4) break;
      const response = JSON.parse(buffer.subarray(4, size + 4));
      buffer = buffer.subarray(size + 4);
      const resolve = pending.get(response.requestId);
      assert.ok(resolve, 'response must match a pending request');
      pending.delete(response.requestId);
      resolve(response);
    }
  });
  let sequence = 0;
  async function request(message) {
    const requestId = String(++sequence);
    const response = new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`Host response timed out: ${stderr}`)), 10000);
      pending.set(requestId, value => { clearTimeout(timer); resolve(value); });
    });
    const body = Buffer.from(JSON.stringify({ ...message, requestId }));
    const header = Buffer.alloc(4);
    header.writeUInt32LE(body.length);
    // Deliberately split the length prefix and body across pipe writes.
    child.stdin.write(header.subarray(0, 2));
    child.stdin.write(Buffer.concat([header.subarray(2), body.subarray(0, 3)]));
    child.stdin.write(body.subarray(3));
    const value = await response;
    assert.equal(value.error, undefined);
    return value;
  }
  assert.equal((await request({ kind: 'ping' })).ready, true);
  const bytes = Buffer.from([0, 10, 13, 26, 128, 255, 42]);
  const part = { captureId: 'capture', streamId: 'video', index: 0 };
  await request({ kind: 'chunk-begin', ...part, type: 'video/mp4', byteLength: bytes.length });
  await request({ kind: 'chunk-data', ...part, offset: 0, data: bytes.toString('base64'), final: true });
  assert.deepEqual(await fs.readFile(path.join(dataDirectory, 'parts', 'capture', 'video.0')), bytes);
  await request({ kind: 'chunk-begin', ...part, index: 1, type: 'video/mp4', byteLength: 10 });
  child.stdin.end();
  const [code] = await closed;
  assert.equal(code, 0, stderr);
  assert.equal(buffer.length, 0);
  assert.deepEqual(await fs.readdir(path.join(dataDirectory, 'parts', '.native-host')), []);
  assert.match(await fs.readFile(logPath, 'utf8'), /Received capture\/video/);
  console.log('Native Messaging launcher passed ping, binary upload, logging, and disconnect cleanup.');
} finally {
  if (child && child.exitCode === null) {
    const stopped = once(child, 'close');
    child.kill();
    await stopped;
  }
  await fs.rm(temp, { recursive: true, force: true });
}
