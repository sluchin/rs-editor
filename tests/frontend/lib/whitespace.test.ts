import { EditorState } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { describe, expect, it } from 'vitest'
import { whitespaceExtension } from '@/lib/whitespace'

describe('whitespaceExtension', () => {
  it('marks the spaces and the newlines', () => {
    const view = new EditorView({
      state: EditorState.create({ doc: 'a b \nc\n\nd', extensions: whitespaceExtension }),
      parent: document.body,
    })
    const marks = () => view.dom.querySelectorAll('.cm-newline-mark').length
    expect(marks()).toBe(3)
    expect(view.dom.querySelector('.cm-highlightSpace')).not.toBeNull()
    expect(view.dom.querySelector('.cm-trailingSpace')).not.toBeNull()
    view.dispatch({ changes: { from: 0, insert: 'x\n' } })
    expect(marks()).toBe(4)
    view.dispatch({ selection: { anchor: 1 } })
    expect(marks()).toBe(4)
    view.destroy()
  })
})
