/**
 * ミニバッファの 1 行の入力を編集する, Emacs のキー (`C-a`, `C-k`, `M-d`, `C-y`, `C-w`, `C-/`, `C-u` など).
 * 編集は核 (`core/src/line_edit.rs`) がする. エディタと同じ kill-ring を使うため.
 */

import { invoke } from '@tauri-apps/api/core'

/** 直前の編集. 続けて切った文字はまとめ, `M-y` は `C-y` の後だけ効きます. */
export type LastEdit = { kind: 'other' } | { kind: 'kill' } | { kind: 'yank'; start: number }

/** 核の行の編集が, キーからキーへ持ち越す状態 (`core/src/line_edit.rs` の `LineState`). */
export interface LineState {
  last: LastEdit
  mark?: number | null
  undo?: [string, number][]
  seen?: [string, number] | null
  prefix?: string
}

/** ほかの操作の後. */
export const NO_EDIT: LineState = { last: { kind: 'other' } }

/**
 * 入力を始めるときの状態. 始めの入力より前には, `C-/` で戻りません.
 *
 * @param text - 始めの入力.
 * @returns 状態.
 */
export function startEdit(text: string): LineState {
  return { ...NO_EDIT, seen: [text, Array.from(text).length] }
}

/**
 * 行の編集でないキーの後の状態. 続けて切ること, `M-y`, 前置引数を打ち切ります.
 *
 * @param state - 今の状態.
 * @returns 打ち切った後の状態.
 */
export function breakEdit(state: LineState): LineState {
  return { ...state, last: NO_EDIT.last, prefix: '' }
}

/** 行の編集に使うキー. */
const KEYS = new Set([
  'C-a',
  'C-e',
  'C-b',
  'C-f',
  'C-d',
  'C-k',
  'C-y',
  'C-w',
  'C-t',
  'C-/',
  'C-_',
  'C-SPC',
  'C-@',
  'M-w',
  'M-b',
  'M-f',
  'M-d',
  'M-DEL',
  'M-y',
])

/**
 * 前置引数のキーか.
 *
 * @param key - キー (Emacs の書き方).
 * @param prefixing - 前置引数を打っている途中か.
 * @returns `C-u`, `M-5` などと, 打っている途中の数字と `-` なら `true`.
 */
export function isPrefixKey(key: string | null, prefixing: boolean): boolean {
  if (key === null) return false
  return key === 'C-u' || /^[MC]-[0-9-]$/.test(key) || (prefixing && /^[0-9-]$/.test(key))
}

/**
 * 行の編集のキーか.
 *
 * @param key - キー (Emacs の書き方).
 * @param prefixing - 前置引数を打っている途中か (途中なら, 文字と `DEL` も行の編集).
 * @returns 行の編集のキーなら `true`.
 */
export function isLineKey(key: string | null, prefixing = false): key is string {
  if (key === null) return false
  if (KEYS.has(key) || isPrefixKey(key, prefixing)) return true
  return prefixing && (key === 'DEL' || key === 'SPC' || Array.from(key).length === 1)
}

/** 核の返事. */
interface LineReply {
  text: string
  cursor: number
  last: LineState
  killed: string | null
}

/**
 * 入力欄の文字とカーソルに, キーの編集を当てます. 切った文字は, クリップボードにも書きます.
 *
 * 返事を待つあいだに入力欄の文字が変わったら, 何もしません.
 *
 * @param input - 入力欄.
 * @param key - キー (Emacs の書き方).
 * @param last - 持ち越した状態.
 * @returns 編集の後の文字と, 持ち越す状態. 何もしなければ `null`.
 */
export async function editLine(
  input: HTMLInputElement,
  key: string,
  last: LineState,
): Promise<{ text: string; changed: boolean; last: LineState } | null> {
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
