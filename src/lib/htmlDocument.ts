/**
 * HTML のファイルを, ビューアの `iframe` に出すための準備.
 */

/** ページが読み込めるもの (スクリプトと, 外へのつなぎは, 許さない). 画像は, `data:` と `https:` だけ. */
const POLICY =
  "default-src 'none'; img-src data: https:; style-src 'unsafe-inline'; font-src data:; media-src data:"

/**
 * HTML のファイルか.
 *
 * @param path - ファイルのパス.
 * @returns 拡張子が `.html` `.htm` `.xhtml` なら true.
 */
export function isHtmlFile(path: string | null): boolean {
  return path !== null && /\.(html?|xhtml)$/i.test(path)
}

/**
 * `iframe` の `srcdoc` にする HTML を作ります. 先頭に, 読み込めるものを絞る `meta` を足します.
 *
 * @param text - HTML の本文.
 * @returns `srcdoc` の HTML.
 */
export function viewerDocument(text: string): string {
  return `<meta http-equiv="Content-Security-Policy" content="${POLICY}">${text}`
}
