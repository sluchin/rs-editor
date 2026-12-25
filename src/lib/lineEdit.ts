/**
 * ミニバッファの 1 行の入力を編集する, Emacs のキー (`C-a`, `C-k`, `M-d`, `C-y` など).
 * 編集は核 (`core/src/line_edit.rs`) がする. エディタと同じ kill-ring を使うため.
 */

import { invoke } from '@tauri-apps/api/core'

/** 直前の編集. 続けて切った文字はまとめ, `M-y` は `C-y` の後だけ効きます. */
export type LastEdit = { kind: 'other' } | { kind: 'kill' } | { kind: 'yank'; start: number }

/** ほかの操作の後. */
export const NO_EDIT: LastEdit = { kind: 'other' }

/** 行の編集に使うキー. */
const KEYS = new Set([
  'C-a',
  'C-e',
  'C-b',
  'C-f',
  'C-d',
  'C-k',
  'C-y',
  'M-b',
  'M-f',
  'M-d',
  'M-DEL',
  'M-y',
])

/**
 * 行の編集のキーか.
 *
 * @param key - キー (Emacs の書き方).
 * @returns 行の編集のキーなら `true`.
 */
export function isLineKey(key: string | null): key is string {
  return key !== null && KEYS.has(key)
}

/** 核の返事. */
interface LineReply {
  text: string
  cursor: number
  last: LastEdit
  killed: string | null
}

/**
 * 入力欄の文字とカーソルに, キーの編集を当てます. 切った文字は, クリップボードにも書きます.
 *
 * 返事を待つあいだに入力欄の文字が変わったら, 何もしません.
 *
 * @param input - 入力欄.
 * @param key - キー (Emacs の書き方).
 * @param last - 直前の編集.
 * @returns 編集の後の文字と, 直前の編集. 何もしなければ `null`.
 */
export async function editLine(
  input: HTMLInputElement,
  key: string,
  last: LastEdit,
): Promise<{ text: string; changed: boolean; last: LastEdit } | null> {
  const text = input.value
  // クリップボードは, 貼るときだけ読む (使えなければ, kill-ring だけ)
  const clipboard =
    key === 'C-y'
      ? await Promise.resolve()
          .then(() => navigator.clipboard.readText())
          .catch(() => null)
      : null
  // 核は文字で数え, 入力欄は UTF-16 で数える
  const cursor = Array.from(text.slice(0, input.selectionStart as number)).length
  const reply = await invoke<LineReply | null>('minibuffer_edit', {
    edit: { key, text, cursor, last, clipboard },
  })
  if (!reply || input.value !== text) return null
  const { killed } = reply
  if (killed !== null) {
    void Promise.resolve()
      .then(() => navigator.clipboard.writeText(killed))
      .catch(() => undefined)
  }
  const position = Array.from(reply.text).slice(0, reply.cursor).join('').length
  input.value = reply.text
  input.setSelectionRange(position, position)
  return { text: reply.text, changed: reply.text !== text, last: reply.last }
}
