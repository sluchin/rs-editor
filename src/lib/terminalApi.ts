/**
 * 画面の下のターミナル. 疑似端末の起動, 入力, 大きさの変更, 終了を, バックエンド (Tauri のコマンド) に頼み,
 * 出力と終了をイベントで受けます.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

/**
 * シェルを疑似端末の中で起動します. 同じ ID が起動していれば, 置き換えます.
 *
 * @param id - 疑似端末の ID.
 * @param rows - 行数.
 * @param cols - 桁数.
 * @param cwd - シェルを起動するディレクトリ (無ければ null).
 */
export async function startTerminal(
  id: number,
  rows: number,
  cols: number,
  cwd: string | null,
): Promise<void> {
  await invoke('start_terminal', { id, rows, cols, cwd })
}

/**
 * 疑似端末へ文字列を送ります (キー入力).
 *
 * @param id - 疑似端末の ID.
 * @param data - 送る文字列.
 */
export async function writeTerminal(id: number, data: string): Promise<void> {
  await invoke('write_terminal', { id, data })
}

/**
 * 疑似端末の大きさを変えます.
 *
 * @param id - 疑似端末の ID.
 * @param rows - 行数.
 * @param cols - 桁数.
 */
export async function resizeTerminal(id: number, rows: number, cols: number): Promise<void> {
  await invoke('resize_terminal', { id, rows, cols })
}

/**
 * 疑似端末を終了します.
 *
 * @param id - 疑似端末の ID.
 */
export async function stopTerminal(id: number): Promise<void> {
  await invoke('stop_terminal', { id })
}

/**
 * 疑似端末の出力を, ファイルへ記録し始めます (制御文字は取り除く).
 *
 * @param id - 疑似端末の ID.
 * @returns 記録するファイルのパス.
 */
export async function startTerminalLog(id: number): Promise<string> {
  return await invoke<string>('start_terminal_log', { id })
}

/**
 * 疑似端末の出力の記録を止めます.
 *
 * @param id - 疑似端末の ID.
 */
export async function stopTerminalLog(id: number): Promise<void> {
  await invoke('stop_terminal_log', { id })
}

/**
 * 疑似端末の出力を受けます.
 *
 * @param id - 疑似端末の ID (ほかの ID の出力は受けない).
 * @param handler - 出力を受ける関数.
 * @returns 受けるのをやめる関数.
 */
export function onTerminalOutput(id: number, handler: (data: string) => void): Promise<() => void> {
  return listen<{ id: number; data: string }>('terminal-output', ({ payload }) => {
    if (payload.id === id) handler(payload.data)
  })
}

/**
 * 疑似端末の中のプロセスの終了を受けます.
 *
 * @param id - 疑似端末の ID (ほかの ID の終了は受けない).
 * @param handler - 終了を受ける関数.
 * @returns 受けるのをやめる関数.
 */
export function onTerminalExit(id: number, handler: () => void): Promise<() => void> {
  return listen<{ id: number }>('terminal-exit', ({ payload }) => {
    if (payload.id === id) handler()
  })
}
