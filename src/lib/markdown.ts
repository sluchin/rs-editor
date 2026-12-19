/**
 * Markdown を HTML にします (ビューアの表示用). 本文の HTML のタグは, 文字として出す (`html: false`).
 */

import MarkdownIt from 'markdown-it'

const parser = new MarkdownIt({ html: false, linkify: true, typographer: false })

/**
 * Markdown のファイルか.
 *
 * @param path - ファイルのパス.
 * @returns 拡張子が `.md` か `.markdown` なら true.
 */
export function isMarkdownFile(path: string | null): boolean {
  return path !== null && /\.(md|markdown)$/i.test(path)
}

/**
 * Markdown の本文を, HTML にします.
 *
 * @param text - Markdown の本文.
 * @returns HTML (本文の HTML は, エスケープ済み).
 */
export function renderMarkdown(text: string): string {
  return parser.render(text)
}

/**
 * Markdown の画像の参照を, ファイルのパスにします.
 *
 * @param directory - Markdown のファイルのディレクトリ (`/` で終わる).
 * @param src - 画像の参照 (`![](src)` の `src`).
 * @returns パス. `http:` や `data:` など, ファイルでない参照は null. `?` と `#` から後ろは, 除く.
 */
export function imagePath(directory: string, src: string): string | null {
  if (/^[a-z][a-z0-9+.-]*:/i.test(src) || src.startsWith('//')) return null
  let name = src.replace(/[?#].*$/, '')
  try {
    name = decodeURIComponent(name)
  } catch {
    // 壊れた % の並びは、そのまま使う
  }
  const parts: string[] = []
  for (const part of (name.startsWith('/') ? name : directory + name).split('/')) {
    if (part === '..') parts.pop()
    else if (part !== '' && part !== '.') parts.push(part)
  }
  return '/' + parts.join('/')
}

/**
 * HTML の特別な文字を, エスケープします.
 *
 * @param text - 文字.
 * @returns エスケープした文字.
 */
export function escapeHtml(text: string): string {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}
