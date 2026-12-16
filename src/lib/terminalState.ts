/**
 * 下のターミナルの状態 (出しているか, 高さ) を, 次の起動まで覚えます.
 * 保存先 (localStorage) が使えないときは, 覚えないだけで, 失敗しません.
 */

const VISIBLE_KEY = 'rseditor.terminal.visible'
const HEIGHT_KEY = 'rseditor.terminal.height'

/** 高さの既定 (px). */
export const DEFAULT_TERMINAL_HEIGHT = 240
/** 高さの下限 (px). */
export const MIN_TERMINAL_HEIGHT = 80

/**
 * 保存した, ターミナルの表示を返します.
 *
 * @returns 出していたとき true (保存が無ければ false).
 */
export function loadTerminalVisible(): boolean {
  try {
    return localStorage.getItem(VISIBLE_KEY) === 'true'
  } catch {
    return false
  }
}

/**
 * ターミナルの表示を保存します.
 *
 * @param visible - 出しているとき true.
 */
export function saveTerminalVisible(visible: boolean): void {
  try {
    localStorage.setItem(VISIBLE_KEY, String(visible))
  } catch {
    // 保存できなくても、動きは変わらない
  }
}

/**
 * 保存した高さを返します.
 *
 * @returns 高さ (px). 無いときと, 下限より小さいときは, 既定.
 */
export function loadTerminalHeight(): number {
  try {
    const value = Number(localStorage.getItem(HEIGHT_KEY))
    return Number.isFinite(value) && value >= MIN_TERMINAL_HEIGHT ? value : DEFAULT_TERMINAL_HEIGHT
  } catch {
    return DEFAULT_TERMINAL_HEIGHT
  }
}

/**
 * 高さを保存します.
 *
 * @param height - 高さ (px).
 */
export function saveTerminalHeight(height: number): void {
  try {
    localStorage.setItem(HEIGHT_KEY, String(height))
  } catch {
    // 保存できなくても、動きは変わらない
  }
}
