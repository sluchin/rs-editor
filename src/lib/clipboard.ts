/**
 * クリップボードの読み取り.
 */

import { invoke } from '@tauri-apps/api/core'

/**
 * クリップボードの文字を読みます. アプリ側で読み (Linux), 読めなければ WebView で読みます.
 *
 * @returns 文字. 読めなければ `null`.
 */
export async function readClipboard(): Promise<string | null> {
  try {
    const text = await invoke<string | null>('read_clipboard')
    return typeof text === 'string' ? text : await navigator.clipboard.readText()
  } catch {
    return null
  }
}
