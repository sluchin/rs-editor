/**
 * ウィンドウ 1 つ. 核が送る見えている行 (`WindowFrame.rows`) だけを, DOM の行として描きます.
 * どこから表示するか, 折り返し, 字句の色, リージョン, 括弧の強調, カーソルの位置は, 全て核が決めます.
 * キーと日本語の入力は, カーソルの所に置いた入力欄で受けます (変換中の文字は, WebView が入力欄の中に描く).
 */

import {
  type CSSProperties,
  type ReactElement,
  type Ref,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { emacsKey } from '../lib/keys'
import LineImage from './LineImage'
import type { Input, RowFrame, WindowFrame } from '../lib/session'
import '../styles/CodeEditor.css'
import '../styles/TermColors.css'

/** 画面 (App) から, ウィンドウを測る窓口. */
export interface WindowHandle {
  /** 見えている行の数. */
  bodyHeight: () => number
  /** 見えている桁の数 (文字の数. 行番号の分は除く). */
  bodyWidth: () => number
}

/** {@link ScreenView} のプロパティ. */
interface ScreenViewProps {
  /** ウィンドウの描く内容 (見えている行とカーソル). */
  frame: WindowFrame
  /** 選んでいるウィンドウか. */
  active: boolean
  /** ミニバッファで聞いているか. */
  asking: boolean
  /** 効いている副モード (行番号 (`display-line-numbers`) と, 現在行の強調 (`hl-line`) を決める). */
  minorModes?: readonly string[]
  /** 文字の大きさの段 (0 は元の大きさ. 1 段は 1.2 倍). */
  textScale?: number
  /** 入力をエディタに送ります. */
  onInput: (input: Input) => void
  /** 画面から, ウィンドウを測る窓口. */
  handle?: Ref<WindowHandle>
}

/** 行の中の, 同じ見た目の部分. */
interface Segment {
  /** 行の中の始まり (文字の位置). */
  from: number
  /** 文字. */
  text: string
  /** CSS のクラス. */
  className: string
}

/** 下線にする face (名前が無いものと, 既定の `hi-yellow`. howm のリンクなど). */
const UNDERLINE_FACES = ['', 'hi-yellow']

/** 副モードが無いときの値. */
const NO_MODES: readonly string[] = []

/**
 * face の CSS のクラスを返します.
 *
 * @param face - face の名前.
 * @returns クラス.
 */
function faceClass(face: string): string {
  return UNDERLINE_FACES.includes(face) ? 'cm-lisp-highlight' : `cm-face-${face}`
}

/**
 * 1 行を, 同じ見た目の部分に分けます.
 *
 * @param row - 画面の行.
 * @returns 部分.
 */
function segments(row: RowFrame): Segment[] {
  const chars = [...row.text]
  const classes: string[][] = chars.map(() => [])
  const mark = (from: number, to: number, names: readonly string[]) => {
    for (let x = from; x < to; x++) classes[x]?.push(...names)
  }
  for (const [from, to, kind] of row.tokens) mark(from, to, [`cm-tok-${kind}`])
  for (const [from, to, faces] of row.faces) mark(from, to, faces.map(faceClass))
  for (const [from, to] of row.underline) mark(from, to, ['sv-underline'])
  for (const [from, to] of row.trailing) mark(from, to, ['sv-trailing'])
  for (const [from, to] of row.region) mark(from, to, ['sv-region'])
  for (const [from, to, kind] of row.marks) mark(from, to, [`sv-${kind}`])
  const out: Segment[] = []
  chars.forEach((c, i) => {
    const className = classes[i].join(' ')
    const last = out[out.length - 1]
    if (last && last.className === className) last.text += c
    else out.push({ from: i, text: c, className })
  })
  return out
}

/** 自分でキーを受ける所 (ここにフォーカスがあれば, ウィンドウは取り返さない). */
const OWN_FOCUS = '.project-tree, .terminal-panel, [role="dialog"]'

/**
 * 画面の行の, 行全体の CSS のクラスを返します.
 *
 * @param row - 画面の行.
 * @param current - カーソルの行を強調するなら `true` (`hl-line-mode`).
 * @returns クラス.
 */
function lineClass(row: RowFrame, current: boolean): string {
  return [
    'sv-line',
    current ? 'sv-hl-line' : '',
    row.arrow ? 'sv-overlay-arrow' : '',
    row.line_mark ? 'sv-line-mark' : '',
    row.line_change ? `sv-diff-${row.line_change}` : '',
    row.image ? 'sv-image-line' : '',
  ]
    .filter((name) => name !== '')
    .join(' ')
}

/**
 * ウィンドウ.
 *
 * @param props - プロパティ.
 * @returns ウィンドウ.
 */
export default function ScreenView({
  frame,
  active,
  asking,
  minorModes = NO_MODES,
  textScale = 0,
  onInput,
  handle,
}: ScreenViewProps): ReactElement {
  const host = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const cursor = useRef<HTMLSpanElement>(null)
  const probe = useRef<HTMLSpanElement>(null)
  const composing = useRef(false)
  // 変換中か (変換中の文字は, 入力欄の中に WebView が描く. 変換中は, 入力欄の背景で, 後ろの文字を隠す)
  const [composingNow, setComposingNow] = useState(false)
  // カーソルから窓の右端までの幅 (入力欄の幅の上限)
  const room = useRef(16)
  // ドラッグを始めた所 (行の番号と, 文字の位置)
  const anchor = useRef<[number, number] | null>(null)
  // ドラッグで, 最後に送った所 (同じ所は送り直さない) と, 動かしたか (押した所で離したときだけ, リンクをたどる)
  const last = useRef<[number, number] | null>(null)
  const dragged = useRef(false)
  // 窓の, 本文の行の数と桁の数 (描いたあとに測る)
  const size = useRef({ rows: 20, columns: 80 })
  const rows = frame.rows
  const at = frame.cursor
  // 行番号の桁の数 (`display-line-numbers-mode`. 出さなければ 0)
  const numberWidth = minorModes.includes('display-line-numbers') ? String(frame.lines).length : 0
  // カーソルのある, バッファの行 (`hl-line-mode`. 見えていなければ `null`)
  const cursorRow = at ? (rows[at[0]] as RowFrame) : null
  const cursorLine = minorModes.includes('hl-line') && cursorRow ? cursorRow.line : null

  // 行と桁の数を測り, 入力欄をカーソルの所に置き, 選んでいれば入力欄にフォーカスを移す (描くたびに置き直す)
  useLayoutEffect(() => {
    const box = host.current as HTMLDivElement
    const char = (probe.current as HTMLSpanElement).getBoundingClientRect()
    if (box.clientHeight > 0 && char.height > 0) {
      const columns = Math.floor((box.clientWidth - 16) / char.width)
      size.current = {
        rows: Math.max(1, Math.floor((box.clientHeight - 8) / char.height)),
        // 行番号は, 後ろに空白を 1 つ付ける
        columns: Math.max(1, columns - (numberWidth > 0 ? numberWidth + 1 : 0)),
      }
    }
    const field = input.current as HTMLTextAreaElement
    const mark = cursor.current
    if (mark) {
      const place = mark.getBoundingClientRect()
      const base = box.getBoundingClientRect()
      field.style.left = `${place.left - base.left}px`
      field.style.top = `${place.top - base.top}px`
      // カーソルから右端まで (変換中の文字が, 入力欄の中に収まるように)
      room.current = Math.max(16, base.right - place.left - 8)
      // 変換中の幅は, 文字に合わせてある
      if (!composing.current) field.style.width = `${room.current}px`
    }
    // ツリー, ターミナル, ダイアログにフォーカスがあるときは, 取り返さない
    const elsewhere = document.activeElement?.closest(OWN_FOCUS)
    if (active && !asking && !elsewhere && document.activeElement !== field) field.focus()
  })

  useImperativeHandle(handle, () => ({
    bodyHeight: () => size.current.rows,
    bodyWidth: () => size.current.columns,
  }))

  /**
   * 画面の位置の, 見えている行の番号と, その行の文字の位置を求めます.
   *
   * @param x - 横の位置.
   * @param y - 縦の位置.
   * @returns 行の番号と文字の位置. 行が無ければ `null`.
   */
  const cellAt = (x: number, y: number): [number, number] | null => {
    // 縦の位置で, 行を決める (行の間と, 上と下の余白は, 一番近い行)
    const all = [...(host.current as HTMLDivElement).querySelectorAll<HTMLElement>('.sv-line')]
    if (all.length === 0) return null
    const index = all.findIndex((l) => y < l.getBoundingClientRect().bottom)
    const row = index < 0 ? all.length - 1 : index
    const line = all[row] as HTMLElement
    // その行の文字の上なら, その文字. 文字より左 (行番号の上も) なら行の始め, 右なら行の終わり
    const caret = document.caretRangeFromPoint?.(x, y)
    const node = caret?.startContainer
    const segment =
      node instanceof Text ? node.parentElement?.closest<HTMLElement>('[data-col]') : null
    if (caret && segment && line.contains(segment)) {
      return [row, Number(segment.dataset.col) + caret.startOffset]
    }
    const first = line.querySelector('[data-col]')
    const left = first ? first.getBoundingClientRect().left : Infinity
    return [row, x < left ? 0 : [...(rows[row] as RowFrame).text].length]
  }

  const lines = rows.map((row, n) => {
    const content: ReactElement[] = []
    if (numberWidth > 0) {
      // 行番号は, 折り返した行の始めにだけ出す
      const number = row.wrap === 0 ? String(row.line + 1) : ''
      const current = cursorRow?.line === row.line
      content.push(
        <span key="number" className={current ? 'sv-number sv-number-current' : 'sv-number'}>
          {`${number.padStart(numberWidth)} `}
        </span>,
      )
    }
    const cursorAt = at && at[0] === n ? at[1] : null
    // カーソルは, その所の文字に重ねる四角 (Emacs と同じ). 動くたびに作り直して, 点滅を始めからやり直す.
    // 選んでいない窓では, 中抜きの四角で, 点滅しない
    const caret = (text: string, className: string, col: number) => (
      <span
        key={`cursor-${frame.point}-${cursorAt}`}
        ref={cursor}
        data-col={col}
        className={`${className} sv-cursor${active ? '' : ' sv-cursor-inactive'}`.trim()}
      >
        {text}
      </span>
    )
    for (const part of segments(row)) {
      const chars = [...part.text]
      const end = part.from + chars.length
      if (cursorAt !== null && cursorAt >= part.from && cursorAt < end) {
        const cut = cursorAt - part.from
        if (cut > 0) {
          content.push(
            <span key={`${part.from}a`} data-col={part.from} className={part.className}>
              {chars.slice(0, cut).join('')}
            </span>,
          )
        }
        content.push(caret(chars[cut] as string, part.className, cursorAt))
        if (cut + 1 < chars.length) {
          content.push(
            <span key={`${part.from}b`} data-col={cursorAt + 1} className={part.className}>
              {chars.slice(cut + 1).join('')}
            </span>,
          )
        }
      } else {
        content.push(
          <span key={part.from} data-col={part.from} className={part.className}>
            {part.text}
          </span>,
        )
      }
    }
    // 行の終わりのカーソルは, 空白 1 つ分の四角
    const length = [...row.text].length
    if (cursorAt !== null && cursorAt >= length) content.push(caret(' ', '', length))
    // リージョンが行の終わりの改行を含めば, 行の終わりにも色を付ける (空行も, 選んでいると分かるように)
    if (row.region_eol) {
      content.push(
        <span key="eol" className="sv-region">
          {' '}
        </span>,
      )
    }
    return (
      <div key={n} className={lineClass(row, row.line === cursorLine)}>
        {content}
        {'​'}
        {/* 画像は, 見えている始めの行から出す (前の行が, 上に隠れているときもある) */}
        {row.image && (row.image[1] === 0 || n === 0) && (
          <LineImage file={row.image[0]} index={row.image[1]} rows={row.image[2]} />
        )}
      </div>
    )
  })

  return (
    <div
      className="code-editor-container screen-view"
      ref={host}
      style={{ '--text-scale': String(1.2 ** textScale) } as CSSProperties}
      onWheel={(event) => {
        if (event.deltaY === 0) return
        onInput({ kind: 'scroll', window: frame.id, lines: Math.sign(event.deltaY) * 3 })
      }}
      onMouseDown={(event) => {
        event.preventDefault()
        // 問いの間は, フォーカスを問いの欄に残す (移すと, 答えるキーが届かなくなる)
        if (!asking) input.current?.focus()
        const cell = cellAt(event.clientX, event.clientY)
        anchor.current = cell
        last.current = cell
        dragged.current = false
        // 続けて押した回数 (2 なら語を, 3 なら行を, 核が選ぶ)
        const count = Math.min(3, Math.max(1, event.detail))
        if (cell) {
          onInput({
            kind: 'click',
            window: frame.id,
            row: cell[0],
            column: cell[1],
            anchor: null,
            count,
          })
        }
      }}
      onMouseMove={(event) => {
        const start = anchor.current
        if (!start || event.buttons !== 1) return
        const cell = cellAt(event.clientX, event.clientY)
        const previous = last.current as [number, number]
        if (cell && (cell[0] !== previous[0] || cell[1] !== previous[1])) {
          last.current = cell
          dragged.current = true
          onInput({
            kind: 'click',
            window: frame.id,
            row: cell[0],
            column: cell[1],
            anchor: start,
            count: 1,
          })
        }
      }}
      onMouseUp={(event) => {
        anchor.current = null
        // *Help* のリンクを押したら (ドラッグで選んだときは除く), そのリンクのヘルプを出す
        if (
          !dragged.current &&
          event.target instanceof Element &&
          event.target.closest('.cm-face-help-link')
        ) {
          onInput({ kind: 'command', name: 'help-follow' })
        }
      }}
    >
      <div className="sv-lines">{lines}</div>
      {/* 1 文字の大きさを測る (行と桁の数を決めるため) */}
      <span ref={probe} className="sv-probe" aria-hidden="true">
        x
      </span>
      <textarea
        ref={input}
        className={composingNow ? 'sv-input sv-composing' : 'sv-input'}
        rows={1}
        wrap="off"
        aria-label="input"
        autoComplete="off"
        spellCheck={false}
        onKeyDown={(event) => {
          // 日本語などの変換中のキー (変換を確定する Enter も) は, IME に任せる
          if (event.nativeEvent.isComposing || event.keyCode === 229) return
          const key = emacsKey(event.nativeEvent)
          if (key === null) return
          event.preventDefault()
          onInput({ kind: 'key', key })
        }}
        onCompositionStart={() => {
          composing.current = true
          setComposingNow(true)
        }}
        onCompositionEnd={(event) => {
          composing.current = false
          setComposingNow(false)
          const field = event.target as HTMLTextAreaElement
          const text = event.data || field.value
          field.value = ''
          if (text) onInput({ kind: 'text', text })
        }}
        onInput={(event) => {
          const field = event.target as HTMLTextAreaElement
          // 変換中は, 確定したときに送る. 後ろの文字は, 変換中の文字の幅だけ隠す
          if ((event.nativeEvent as InputEvent).isComposing || composing.current) {
            field.style.width = '0'
            field.style.width = `${Math.min(field.scrollWidth, room.current)}px`
            return
          }
          // 変換を経ずに入った文字 (キーで送らなかったもの)
          if (field.value) onInput({ kind: 'text', text: field.value })
          field.value = ''
        }}
        onPaste={(event) => {
          event.preventDefault()
          const text = event.clipboardData.getData('text/plain')
          if (text) onInput({ kind: 'text', text })
        }}
      />
    </div>
  )
}
