// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The Content Security Policy of the built pages: a page loads only what the site serves itself and runs only the
// scripts it was built with. GitHub Pages sends no headers of ours, so it is a <meta> element, first in the <head>.

import { createHash } from 'node:crypto';
import { readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// The hash sources of the scripts written into `html`; one with a src is loaded, and falls under 'self'.
export function scriptHashes(html) {
  const hashes = new Set();
  for (const [, attributes, code] of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script\b[^>]*>/gi)) {
    if (!/\ssrc\s*=/i.test(attributes)) {
      hashes.add(`'sha256-${createHash('sha256').update(code).digest('base64')}'`);
    }
  }
  return [...hashes];
}

// The policy for `html`. Styles may be inline: the scripts set some for their animations, and no page shows text of
// others that could bring its own.
export function policy(html) {
  return [
    "default-src 'none'",
    ["script-src 'self'", ...scriptHashes(html)].join(' '),
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data:",
    "font-src 'self' data:",
    "media-src 'self'",
    "connect-src 'self'",
    "manifest-src 'self'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join('; ');
}

// `html` with its policy, right after the charset, before anything is loaded.
export function withPolicy(html) {
  const charset = /<meta charset="?utf-8"?\s*\/?>/i;
  if (!charset.test(html)) {
    throw new Error('a page without <meta charset="utf-8"> gets no Content Security Policy');
  }
  return html.replace(
    charset,
    (meta) => `${meta}<meta http-equiv="content-security-policy" content="${policy(html)}">`,
  );
}

// The Astro integration that adds it to every built page.
export function contentSecurityPolicy() {
  return {
    name: 'content-security-policy',
    hooks: {
      'astro:build:done': async ({ dir }) => {
        const root = fileURLToPath(dir);
        for (const file of await readdir(root, { recursive: true })) {
          if (file.endsWith('.html')) {
            const path = join(root, file);
            await writeFile(path, withPolicy(await readFile(path, 'utf8')));
          }
        }
      },
    },
  };
}
