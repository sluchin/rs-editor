/**
 * ターミナルにフォーカスがあるときの、キーの扱い. キーはシェルに渡すが、`C-x o` だけは、エディタへ戻る
 * (`C-x` を押したら、次のキーまで、シェルへ送らずに待つ. `o` ならエディタへ戻り、ほかのキーなら、`C-x` を送ってから、そのキーを渡す).
 */

/** 修飾キーだけの `key` の値 (`C-x` のあとに、修飾キーだけを押しても、待つのをやめない). */
const MODIFIERS = new Set(['Control', 'Shift', 'Alt', 'Meta', 'AltGraph'])

/** `C-x` の文字. */
const CTRL_X = '\x18'

/**
 * キーの扱いを作ります (`attachCustomKeyEventHandler` に渡す).
 *
 * @param send - シェルへ文字列を送る関数.
 * @param leave - エディタへ戻る関数 (`C-x o`).
 * @returns キーの押下を受けて, xterm にそのキーを処理させるなら true, 処理させないなら false を返す関数.
 */
export function createKeyHandler(
  send: (data: string) => void,
  leave: () => void,
): (event: KeyboardEvent) => boolean {
  let pending = false
  return (event) => {
    if (event.type !== 'keydown') return true
    if (pending) {
      if (MODIFIERS.has(event.key)) return true
      pending = false
      if (event.key === 'o' && !event.ctrlKey && !event.altKey && !event.metaKey) {
        leave()
        return false
      }
      send(CTRL_X)
      return true
    }
    if (event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey && event.key === 'x') {
      pending = true
      return false
    }
    return true
  }
}
