/**
 * 正規表現に合う所の色付け (Lisp の `highlight-regexp`). face を渡すと, その face の色にします
 * (org-mode の見出しの色など). face が無ければ下線を引きます.
 */

import { type Range } from '@codemirror/state'
import {
  Decoration,
  type DecorationSet,
  EditorView,
  MatchDecorator,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from '@codemirror/view'

/** 色付けする所 (Lisp の `(highlight-regexp REGEXP FACE SUBEXP)`). */
export interface Highlight {
  /** 正規表現 (JavaScript の書き方. 行ごとに合わせる). */
  regexp: string
  /** face の名前 (`org-level-1` など. CSS の `cm-face-<名前>`). 無ければ下線. */
  face?: string
  /** 色付けする括弧の番号 (0 は, 合った所の全体). */
  group?: number
  /** 大文字と小文字を区別しないか. */
  fold?: boolean
}

/** 下線 (face が無いとき. howm のリンクなど). */
const underlineMark = Decoration.mark({ class: 'cm-lisp-highlight' })

/** face の印 (同じ face は, 同じ印を使う). */
const faceMarks = new Map<string, Decoration>()

/**
 * face の印を返します.
 *
 * @param face - face の名前 (無ければ下線).
 * @returns 印.
 */
function faceMark(face: string | undefined): Decoration {
  if (!face) return underlineMark
  let mark = faceMarks.get(face)
  if (!mark) {
    mark = Decoration.mark({ class: `cm-face-${face}` })
    faceMarks.set(face, mark)
  }
  return mark
}

/**
 * 色付けの正規表現の印を返します. `\p{...}` は, `u` の印が無いと文字のクラスになりません.
 *
 * @param regexp - 正規表現.
 * @param fold - 大文字と小文字を区別しないか.
 * @returns 印 (`g` と `d` は除く).
 */
export function highlightFlags(regexp: string, fold?: boolean): string {
  return `${fold ? 'i' : ''}${/\\[pu]\{/.test(regexp) ? 'u' : ''}`
}

/**
 * 1 つの色付けの, 印を付ける部品を作ります.
 *
 * @param highlight - 色付けする所.
 * @returns 部品.
 */
function decorator({ regexp, face, group = 0, fold }: Highlight): MatchDecorator {
  const mark = faceMark(face)
  return new MatchDecorator({
    regexp: new RegExp(regexp, `gd${highlightFlags(regexp, fold)}`),
    decorate: (add, from, _to, match) => {
      // 括弧が合っていなければ (省ける括弧), 付けない
      // 'd' のフラグで, 括弧ごとの位置 (行の中) が入る
      const range = (match as RegExpExecArray & { indices: ([number, number] | undefined)[] })
        .indices[group]
      if (range && range[1] > range[0]) {
        add(from - match.index + range[0], from - match.index + range[1], mark)
      }
    },
  })
}

/**
 * 正規表現に合う所を色付けする拡張を作ります.
 *
 * @param highlights - 色付けする所 (後のものを上に重ねる).
 * @returns 拡張. 無ければ空.
 */
export function regexpHighlighting(highlights: readonly Highlight[]) {
  return highlights.map((highlight) => {
    const deco = decorator(highlight)
    return ViewPlugin.fromClass(
      class {
        decorations: DecorationSet
        constructor(view: EditorView) {
          this.decorations = deco.createDeco(view)
        }
        update(update: ViewUpdate) {
          this.decorations = deco.updateDeco(update, this.decorations)
        }
      },
      { decorations: (plugin) => plugin.decorations },
    )
  })
}

/** 行の印を付けた行の装飾. */
const arrowLine = Decoration.line({ class: 'cm-overlay-arrow' })

/**
 * 行の印 (`*grep*` の今の行など) を付ける拡張を作ります.
 *
 * @param arrow - 印を付ける位置 (無ければ付けない).
 * @returns 拡張. 無ければ空.
 */
export function arrowHighlighting(arrow: number | null | undefined) {
  if (arrow == null) return []
  return EditorView.decorations.of((view) =>
    arrow <= view.state.doc.length
      ? Decoration.set([arrowLine.range(view.state.doc.lineAt(arrow).from)])
      : Decoration.none,
  )
}

/** 目印を付けた行の装飾. */
const markedLine = Decoration.line({ class: 'cm-line-mark' })

/**
 * 目印 (`bm-toggle`) を付けた行の拡張を作ります.
 *
 * @param marks - 行の位置 (前からの順).
 * @returns 拡張. 無ければ空.
 */
export function lineMarkHighlighting(marks: readonly number[]) {
  if (marks.length === 0) return []
  return EditorView.decorations.of((view) =>
    Decoration.set(
      marks
        .filter((pos) => pos <= view.state.doc.length)
        .map((pos) => markedLine.range(view.state.doc.lineAt(pos).from)),
    ),
  )
}

/** 最後のコミットから変わった所 (行の始めの位置. 核が返す. 位置は UTF-16). */
export interface LineChange {
  /** 始めの行. */
  from: number
  /** 終わりの行 (この行も含む). */
  to: number
  /** 変わり方. */
  kind: 'insert' | 'change' | 'delete'
}

/** 変わった行の装飾 (変わり方ごと). */
const changedLines = {
  insert: Decoration.line({ class: 'cm-diff-insert' }),
  change: Decoration.line({ class: 'cm-diff-change' }),
  delete: Decoration.line({ class: 'cm-diff-delete' }),
}

/**
 * 最後のコミットから変わった行 (`diff-hl-mode`) に, 左の余白の印を付ける拡張を作ります. 見えている行だけに付けます.
 *
 * @param changes - 変わった所 (前からの順).
 * @returns 拡張. 無ければ空.
 */
export function lineChangeHighlighting(changes: readonly LineChange[]) {
  if (changes.length === 0) return []
  return EditorView.decorations.of((view) => {
    const { doc } = view.state
    const marks: Range<Decoration>[] = []
    for (const visible of view.visibleRanges) {
      const end = doc.lineAt(visible.to).number
      for (const { from, to, kind } of changes) {
        if (to > doc.length) continue
        const last = Math.min(doc.lineAt(to).number, end)
        for (let n = doc.lineAt(Math.max(from, visible.from)).number; n <= last; n++) {
          marks.push(changedLines[kind].range(doc.line(n).from))
        }
      }
    }
    return Decoration.set(marks, true)
  })
}

/** シンタックスハイライトの字句 (核が返す. 位置は UTF-16). */
export interface Token {
  /** 始まり. */
  from: number
  /** 終わり (この位置の文字は含まない). */
  to: number
  /** 種類の名前 (CSS のクラスは `cm-tok-<名前>`). */
  kind: string
}

/** 種類の印 (同じ種類は, 同じ印を使う). */
const tokenMarks = new Map<string, Decoration>()

/**
 * 種類の印を返します.
 *
 * @param kind - 種類の名前.
 * @returns 印.
 */
function tokenMark(kind: string): Decoration {
  let mark = tokenMarks.get(kind)
  if (!mark) {
    mark = Decoration.mark({ class: `cm-tok-${kind}` })
    tokenMarks.set(kind, mark)
  }
  return mark
}

/**
 * 核が返したシンタックスハイライトの字句を, 色にする拡張を作ります (C, C++, Scheme, Emacs Lisp).
 *
 * 本文より先へ出る範囲は, 飛ばします (本文と字句は同じ描く内容で届くが, 反映の順で一瞬ずれるため).
 *
 * @param tokens - 字句.
 * @returns 拡張. 字句が無ければ空.
 */
export function tokenHighlighting(tokens: readonly Token[]) {
  if (tokens.length === 0) return []
  let built: { length: number; set: DecorationSet } | null = null
  return EditorView.decorations.of((view) => {
    const length = view.state.doc.length
    if (built?.length !== length) {
      const ranges: Range<Decoration>[] = tokens
        .filter((t) => t.from < t.to && t.to <= length)
        .map((t) => tokenMark(t.kind).range(t.from, t.to))
      built = { length, set: Decoration.set(ranges, true) }
    }
    return built.set
  })
}

/** 矩形の領域 (`rectangle-mark-mode`) の印. */
const rectangleMark = Decoration.mark({ class: 'cm-rectangle-region' })

/**
 * 矩形の領域を強調します (行ごとの範囲に背景を付ける). 本文より先へ出る範囲は, 飛ばします.
 *
 * @param spans - 行ごとの範囲 (始まり, 終わり. UTF-16 の位置).
 * @returns 拡張. 範囲が無ければ空.
 */
export function rectangleHighlighting(spans: readonly (readonly [number, number])[]) {
  if (spans.length === 0) return []
  return EditorView.decorations.of((view) => {
    const length = view.state.doc.length
    const ranges = spans
      .filter(([from, to]) => from < to && to <= length)
      .map(([from, to]) => rectangleMark.range(from, to))
    return Decoration.set(ranges, true)
  })
}

/** 表示だけを置き換える範囲 (`string-rectangle` の入力中の結果). */
export interface Preview {
  /** 始め. */
  from: number
  /** 終わり (含まない). */
  to: number
  /** 出す文字. */
  text: string
}

/** 置き換えて出す文字. */
class PreviewWidget extends WidgetType {
  constructor(readonly text: string) {
    super()
  }

  toDOM(): HTMLElement {
    const span = document.createElement('span')
    span.className = 'cm-rectangle-preview'
    span.textContent = this.text
    return span
  }
}

/**
 * 本文を書き換えずに, 表示だけを置き換える拡張を作ります.
 *
 * @param previews - 置き換える範囲.
 * @returns 拡張.
 */
export function previewReplacing(previews: readonly Preview[]) {
  if (previews.length === 0) return []
  return EditorView.decorations.of((view) => {
    const length = view.state.doc.length
    const ranges = previews
      .filter(({ from, to }) => from <= to && to <= length)
      .map(({ from, to, text }) => {
        const widget = new PreviewWidget(text)
        return from === to
          ? Decoration.widget({ widget, side: 1 }).range(from)
          : Decoration.replace({ widget }).range(from, to)
      })
    return Decoration.set(ranges, true)
  })
}
