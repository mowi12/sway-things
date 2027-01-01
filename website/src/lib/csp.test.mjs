// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';

import { contentSecurityPolicy, scriptHashes, withPolicy } from './csp.mjs';

test('every inline script is allowed by its hash, a loaded one by the site', () => {
  const html = '<script>\nalert(1)\n</script><script type="module" src="/a.js"></script><script>\nalert(1)\n</script>';
  assert.deepEqual(scriptHashes(html), ["'sha256-J8+4/wmqNoqVGih0Xof49bzVEIwR8aHhR5HvZK1wlzY='"]);
});

test('a script ends at every end tag a browser takes', () => {
  const plain = scriptHashes('<script>x()</script>');
  assert.equal(plain.length, 1);
  for (const end of ['</script >', '</SCRIPT>', '</script\n>', '</script a="b">']) {
    assert.deepEqual(scriptHashes(`<script>x()${end}<p></p><script src="/a.js"></script>`), plain, end);
  }
});

test('the policy comes before anything else in the head', () => {
  const html = withPolicy('<head><meta charset="utf-8"><title>$& $1</title><script>x()</script></head>');
  assert.match(
    html,
    /^<head><meta charset="utf-8"><meta http-equiv="content-security-policy" content="default-src 'none'; /,
  );
  assert.match(html, /script-src 'self' 'sha256-[^']+';/);
  assert.match(html, /<title>\$& \$1<\/title>/);
  assert.throws(() => withPolicy('<head></head>'), /charset/);
});

test('every page of the build gets it', async () => {
  const root = await mkdtemp(join(tmpdir(), 'csp-'));
  try {
    await mkdir(join(root, 'stats'));
    for (const file of ['index.html', 'stats/index.html', 'feed.txt']) {
      await writeFile(join(root, file), '<meta charset="utf-8">');
    }
    await contentSecurityPolicy().hooks['astro:build:done']({ dir: pathToFileURL(`${root}/`) });
    for (const file of ['index.html', 'stats/index.html']) {
      assert.match(await readFile(join(root, file), 'utf8'), /content-security-policy/);
    }
    assert.equal(await readFile(join(root, 'feed.txt'), 'utf8'), '<meta charset="utf-8">');
  } finally {
    await rm(root, { recursive: true });
  }
});
