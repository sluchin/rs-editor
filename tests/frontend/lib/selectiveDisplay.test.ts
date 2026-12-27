import { describe, it, expect } from 'vitest'
import { EditorState } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { selectiveDisplayExtension } from '@/lib/selectiveDisplay'

/**
 * 本文を出したときに見える文字を返します.
 *
 * @param view - エディタ.
 * @returns 行ごとの文字.
 */
const shown = (view: EditorView) =>
  [...view.contentDOM.querySelectorAll('.cm-line')].map((line) => line.textContent)

describe('selectiveDisplayExtension', () => {
  it('深く字下げした行を出さず, `...` を出すこと', () => {
    const view = new EditorView({
      state: EditorState.create({
        doc: '  first\na\n  b\n\tc\nd\n\ne\n  f',
        extensions: selectiveDisplayExtension(2),
      }),
      parent: document.body,
    })
    expect(shown(view)).toEqual(['...', 'a...', 'd', '', 'e...'])
    // カーソルを動かすだけなら, そのまま
    view.dispatch({ selection: { anchor: 1 } })
    expect(shown(view)).toEqual(['...', 'a...', 'd', '', 'e...'])
    // 書き換えたら, 作り直す
    view.dispatch({ changes: { from: 0, to: 2 } })
    expect(shown(view)).toEqual(['first', 'a...', 'd', '', 'e...'])
    // 本文が, 出す行で終わる場合
    view.dispatch({ changes: { from: view.state.doc.length, insert: '\ng' } })
    expect(shown(view)).toEqual(['first', 'a...', 'd', '', 'e...', 'g'])
    view.destroy()
  })
})
