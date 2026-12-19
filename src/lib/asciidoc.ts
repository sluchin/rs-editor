/**
 * AsciiDoc を HTML にします (ビューアの表示用). 変換には `@asciidoctor/core` を使います.
 * 大きいので, 初めて使うときに読み込みます.
 */

/**
 * 取り除く要素. スクリプトや, ほかのページを読み込むものと, 読み直すと中身の意味が変わるもの
 * (`noscript` などの, 中を文字として読む要素と, `svg` と `math`. mXSS の元になる).
 */
const BLOCKED_ELEMENTS = [
  'script, iframe, frame, frameset, object, embed, applet, style, link, meta, base, form',
  'noscript, template, xmp, noembed, noframes, plaintext, textarea, title, svg, math',
].join(', ')

/** 消毒を, 結果が変わらなくなるまで繰り返す回数の上限. */
const MAX_PASSES = 5

/** URL を持つ属性. */
const URL_ATTRIBUTES = ['href', 'src', 'xlink:href', 'action', 'formaction']

/**
 * AsciiDoc のファイルか.
 *
 * @param path - ファイルのパス.
 * @returns 拡張子が `.adoc` `.asciidoc` `.asc` なら true.
 */
export function isAsciidocFile(path: string | null): boolean {
  return path !== null && /\.(adoc|asciidoc|asc)$/i.test(path)
}

/**
 * HTML から, スクリプトを動かすものを取り除きます (`++++` の生の HTML や, `pass:[]` に, 書かれていても動かさない).
 *
 * @param html - HTML.
 * @param passes - 繰り返す回数の上限.
 * @returns 取り除いた後の HTML.
 */
export function sanitizeHtml(html: string, passes = MAX_PASSES): string {
  // 文字列に戻して読み直すと, 形が変わることがあるので, 変わらなくなるまで繰り返す (変わり続けるなら, 文字だけにする)
  let current = html
  for (let pass = 0; pass < passes; pass++) {
    const next = sanitizeOnce(current)
    if (next === current) return next
    current = next
  }
  return escapeText(current)
}

/**
 * HTML の特別な文字を, エスケープします.
 *
 * @param text - 文字.
 * @returns エスケープした文字.
 */
function escapeText(text: string): string {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

/**
 * HTML を 1 回, 消毒します.
 *
 * @param html - HTML.
 * @returns 消毒した HTML.
 */
function sanitizeOnce(html: string): string {
  const body = new DOMParser().parseFromString(html, 'text/html').body
  body.querySelectorAll(BLOCKED_ELEMENTS).forEach((element) => element.remove())
  body.querySelectorAll('*').forEach((element) => {
    for (const attribute of [...element.attributes]) {
      const value = [...attribute.value]
        .filter((c) => c.charCodeAt(0) > 32)
        .join('')
        .toLowerCase()
      if (
        attribute.name.toLowerCase().startsWith('on') ||
        (URL_ATTRIBUTES.includes(attribute.name.toLowerCase()) &&
          /^(?:javascript|vbscript|data:text\/html)/.test(value))
      ) {
        element.removeAttribute(attribute.name)
      }
    }
  })
  return body.innerHTML
}

/**
 * AsciiDoc の本文を, HTML にします.
 *
 * @param text - AsciiDoc の本文.
 * @returns HTML (スクリプトを動かすものは, 取り除いてある). 文書のタイトル (`= Title`) も, 出す.
 */
export async function renderAsciidoc(text: string): Promise<string> {
  const { convert } = await import('@asciidoctor/core')
  const html = await convert(text, { safe: 'secure', attributes: { showtitle: true } })
  return sanitizeHtml(String(html))
}
