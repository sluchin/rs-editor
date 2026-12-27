/**
 * `selective-display`: 指定した桁より深く字下げした行を出さない (Emacs と同じ). 出さない行の代わりに, 前の行の終わりに `...` を出します.
 */

import { type EditorState, RangeSetBuilder, StateField, type Extension } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, WidgetType } from '@codemirror/view'

/** 出さない行があることを示す `...`. */
class Ellipsis extends WidgetType {
  toDOM(): HTMLElement {
    const span = document.createElement('span')
    span.className = 'cm-selective-ellipsis'
    span.textContent = '...'
    return span
  }
}

const hidden = Decoration.replace({ widget: new Ellipsis() })

/**
 * 行の字下げの桁を数えます.
 *
 * @param line - 行.
 * @param tabSize - タブの幅.
 * @returns 桁 (空白だけの行は -1).
 */
function indentation(line: string, tabSize: number): number {
  let column = 0
  for (const c of line) {
    if (c === ' ') column += 1
    else if (c === '\t') column += tabSize - (column % tabSize)
    else return column
  }
  return -1
}

/**
 * 出さない行の範囲を作ります.
 *
 * @param state - エディタの状態.
 * @param depth - この桁以上に字下げした行は出さない.
 * @returns 範囲.
 */
function hiddenLines(state: EditorState, depth: number): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>()
  // 出さない行のまとまりの, 始め (前の行の終わり) と終わり
  let from = -1
  let to = -1
  for (let n = 1; n <= state.doc.lines; n++) {
    const line = state.doc.line(n)
    if (indentation(line.text, state.tabSize) >= depth) {
      if (from < 0) from = Math.max(0, line.from - 1)
      to = line.to
    } else if (from >= 0) {
      builder.add(from, to, hidden)
      from = -1
    }
  }
  if (from >= 0) builder.add(from, to, hidden)
  return builder.finish()
}

/**
 * `selective-display` の拡張を作ります.
 *
 * @param depth - この桁以上に字下げした行は出さない.
 * @returns 拡張.
 */
export function selectiveDisplayExtension(depth: number): Extension {
  return StateField.define<DecorationSet>({
    create: (state) => hiddenLines(state, depth),
    update: (value, tr) => (tr.docChanged ? hiddenLines(tr.state, depth) : value),
    provide: (field) => EditorView.decorations.from(field),
  })
}
