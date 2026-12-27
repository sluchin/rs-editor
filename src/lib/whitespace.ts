/** `whitespace-mode` の表示: 空白, タブ, 改行に印を付け, 行末の空白を目立たせます. */
import { type Extension, RangeSetBuilder } from '@codemirror/state'
import {
  Decoration,
  type DecorationSet,
  EditorView,
  highlightTrailingWhitespace,
  highlightWhitespace,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from '@codemirror/view'

class Newline extends WidgetType {
  toDOM() {
    const mark = document.createElement('span')
    mark.className = 'cm-newline-mark'
    mark.textContent = '$'
    return mark
  }
}

const newline = Decoration.widget({ widget: new Newline(), side: 1 })

/** 見えている範囲の, 改行のある行の末尾に `$` を置きます. */
function newlines(view: EditorView): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>()
  const { doc } = view.state
  for (const { from, to } of view.visibleRanges) {
    for (let pos = from; pos <= to;) {
      const line = doc.lineAt(pos)
      if (line.number < doc.lines) builder.add(line.to, line.to, newline)
      pos = line.to + 1
    }
  }
  return builder.finish()
}

const newlineMarks = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet

    constructor(view: EditorView) {
      this.decorations = newlines(view)
    }

    update(update: ViewUpdate) {
      if (update.docChanged || update.viewportChanged) {
        this.decorations = newlines(update.view)
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
)

export const whitespaceExtension: Extension = [
  highlightWhitespace(),
  highlightTrailingWhitespace(),
  newlineMarks,
  EditorView.baseTheme({ '.cm-newline-mark': { opacity: '0.5' } }),
]
