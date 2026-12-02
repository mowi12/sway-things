// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Reads the parts of README.md the site shows, so the site and the README can't disagree. Every function throws when
// the README no longer has the shape it expects: a changed README fails the build instead of a silently wrong page.

import { createMarkdownProcessor } from '@astrojs/markdown-remark';

import readme from '../../../README.md?raw';

const processor = await createMarkdownProcessor({ syntaxHighlight: false, smartypants: false });

/** The Markdown below the heading `## title`, up to the next `## ` heading. */
function section(title) {
  const lines = readme.split('\n');
  const start = lines.indexOf(`## ${title}`);
  if (start === -1) {
    throw new Error(`README.md has no section "## ${title}"`);
  }
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => line.startsWith('## '));
  return (end === -1 ? rest : rest.slice(0, end)).join('\n').trim();
}

/** Splits Markdown at its `### ` headings: the text before the first one and every subsection. */
function subsections(markdown) {
  const [intro, ...parts] = markdown.split(/^### /m);
  return {
    intro: intro.trim(),
    parts: parts.map((part) => {
      const newline = part.indexOf('\n');
      return { title: part.slice(0, newline).trim(), body: part.slice(newline + 1).trim() };
    }),
  };
}

async function html(markdown) {
  return (await processor.render(markdown)).code;
}

function slug(text) {
  return text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
}

/** The principles: `- **Title.** Text` items, each with the first sentence of its text. */
export async function principles() {
  const items = section('Principles').split(/^- /m).slice(1);
  if (items.length === 0) {
    throw new Error('README.md: "## Principles" has no list items');
  }
  return Promise.all(
    items.map(async (item) => {
      const match = /^\*\*(.+?)\*\*\s+([\s\S]+)$/.exec(item.trim());
      if (!match) {
        throw new Error(`README.md: a principle doesn't start with a bold title: ${item.slice(0, 40)}`);
      }
      // The site shows the first sentence; the README has the rest.
      const text = match[2].replace(/\s+/g, ' ').trim();
      const first = /^.+?[.!?](?=\s|$)/.exec(text)?.[0] ?? text;
      return { title: match[1].replace(/\.$/, ''), html: await html(first) };
    }),
  );
}

/** The sidebar groups of "## Features" and the page names in each, from the bold names of their list items. */
export function featureGroups() {
  const { parts } = subsections(section('Features'));
  if (parts.length === 0) {
    throw new Error('README.md: "## Features" has no groups');
  }
  return parts.map(({ title, body }) => {
    const pages = [...body.matchAll(/\*\*(.+?)\*\*/g)].map((match) => match[1].replace(/:$/, ''));
    if (pages.length === 0) {
      throw new Error(`README.md: the feature group "${title}" names no pages`);
    }
    return { title, pages };
  });
}

/** The example commands of "## Also a command line tool". */
export function cliExample() {
  const match = /```sh\n([\s\S]+?)```/.exec(section('Also a command line tool'));
  if (!match) {
    throw new Error('README.md: "## Also a command line tool" has no sh code block');
  }
  return match[1].trimEnd();
}

/** The requirements: what every page needs, as HTML, and the groups of what single pages need, each as HTML. */
export async function requirements() {
  const { intro, parts } = subsections(section('Requirements'));
  if (parts.length === 0) {
    throw new Error('README.md: "## Requirements" has no subsections');
  }
  return {
    intro: await html(intro),
    groups: await Promise.all(parts.map(async ({ title, body }) => ({ title, html: await html(body) }))),
  };
}

/**
 * The installation section: its introduction and one entry per distribution, as HTML. An entry keeps its commands and
 * the short lines before them, up to the end of the last code block; longer text and the notes after them stay in the
 * README.
 */
export async function installation() {
  const { intro, parts } = subsections(section('Installation'));
  if (parts.length === 0) {
    throw new Error('README.md: "## Installation" has no subsections');
  }
  return {
    intro: await html(intro),
    methods: await Promise.all(
      parts.map(async ({ title, body }) => {
        const end = body.lastIndexOf('\n```');
        if (end === -1 || !/^```/m.test(body)) {
          throw new Error(`README.md: the installation method "${title}" has no code block`);
        }
        // Only the commands and the short lines that lead into them; longer explanations stay in the README.
        const kept = body
          .slice(0, end + 4)
          .split(/(```[\s\S]*?\n```)/)
          .flatMap((part) => (part.startsWith('```') ? [part] : part.split(/\n{2,}/)))
          .map((block) => block.trim())
          .filter((block) => block.startsWith('```') || (block !== '' && block.replace(/\s+/g, ' ').length <= 160))
          .join('\n\n');
        return { id: slug(title), title, html: await html(kept) };
      }),
    ),
  };
}

/** The command of "### One command" in "## Installation": the first line of its first code block. */
export function oneCommand() {
  const { parts } = subsections(section('Installation'));
  const part = parts.find(({ title }) => title === 'One command');
  const match = part && /```sh\n(.+)\n/.exec(part.body);
  if (!match) {
    throw new Error('README.md: "### One command" in "## Installation" has no sh code block');
  }
  return match[1].trim();
}
