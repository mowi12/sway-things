// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The favicon of data/branding: the app icon, inverted in a dark color scheme.
import raw from '../../../data/branding/favicon.svg?raw';

import { stripComments } from '../lib/icon.mjs';

export function GET() {
  return new Response(stripComments(raw).trim(), { headers: { 'Content-Type': 'image/svg+xml' } });
}
