/**
 * エディタ (Rust の `src-tauri/src/session.rs`) とのやり取り.
 *
 * - 入力 (キー, 文字, クリック) は, `session_input` で送ります.
 * - エディタは, コマンドの後に, 描く内容 (`frame` のイベント) を送ります.
 * - 問い (`read-string` など) と, 画面だけの操作 (色, スクロール) は, `editor-request` のイベントで頼まれます.
 *   画面は, 答えを `editor_reply` で返します.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { LineChange } from './faces'

/** 本文の変更 (UTF-16 の位置). */
export interface TextChange {
  /** 始め. */
  from: number
  /** 終わり (消す所の終わり). */
  to: number
  /** 入れる文字. */
  insert: string
}

/** ウィンドウの描く内容. */
export interface WindowFrame {
  /** ウィンドウの番号. */
  id: number
  /** 左の位置 (%). */
  left: number
  /** 上の位置 (%). */
  top: number
  /** 幅 (%). */
  width: number
  /** 高さ (%). */
  height: number
  /** 出しているバッファの名前. */
  buffer: string
  /** カーソル (UTF-16 の位置). */
  point: number
  /** リージョンの端 (マークを使っているときだけ). */
  mark: number | null
  /** 矩形の領域 (`rectangle-mark-mode`) の, 行ごとの範囲 (始まり, 終わり. UTF-16 の位置). 矩形でなければ空. */
  rectangle: [number, number][]
}

/** 強調する正規表現 (Lisp の `highlight-regexp`). */
export interface HighlightFrame {
  /** 正規表現 (JavaScript の書き方. 行ごとに合わせる). */
  regexp: string
  /** face の名前. */
  face: string
  /** 色付けする括弧の番号. */
  group: number
  /** 大文字と小文字を区別しないか. */
  fold?: boolean
}

/** シンタックスハイライトの字句 (種類と範囲). */
export interface TokenFrame {
  /** 始まり (UTF-16 の位置). */
  from: number
  /** 終わり (UTF-16 の位置. この位置の文字は含まない). */
  to: number
  /** 種類の名前 (`comment`, `keyword` など). CSS のクラスは `cm-tok-<名前>`. */
  kind: string
}

/** バッファの描く内容. */
export interface BufferFrame {
  /** 名前. */
  name: string
  /** 本文の版. */
  version: number
  /** 本文の全体 (初めて送るときと, 読み直したとき. ほかは `null`). */
  text: string | null
  /** 前に送ってからの変更 (順に当てる). */
  changes: TextChange[]
  /** 書き換えたか. */
  modified: boolean
  /** 読み取り専用か. */
  read_only: boolean
  /** ファイルのパス. */
  file: string | null
  /** dired のディレクトリ. */
  directory: string | null
  /** 強調する正規表現. */
  highlights: HighlightFrame[]
  /** 表示だけを置き換える範囲 (`string-rectangle` の入力中の結果). */
  previews?: { from: number; to: number; text: string }[]
  /** 行の印 `=>` を出す位置 (UTF-16). */
  arrow?: number | null
  /** 目印を付けた行の位置 (`bm-toggle`. UTF-16). */
  line_marks?: number[]
  /** 最後のコミットから変わった所 (`diff-hl-mode`. 行の始めの位置. UTF-16). */
  line_changes?: LineChange[]
  /** モードラインに足す文字. */
  mode_line_info?: string
  /** 文字の大きさの段 (0 は元の大きさ. 1 段は 1.2 倍). */
  text_scale?: number
  /** シンタックスハイライトの字句 (ウィンドウに出しているバッファだけ). null なら, 前に送ったものと同じ. */
  tokens: TokenFrame[] | null
  /** メジャーモードの情報 (核が決める). */
  mode: MajorMode
  /** 効いている副モード (`visual-line`, `display-line-numbers`, `hl-line`, `show-paren`, `line-number`, `column-number` など). */
  minor_modes: string[]
}

/** メジャーモード (バッファの種類). モードラインに出す名前と, 括弧の読み方と字下げを決めます. */
export interface MajorMode {
  /** モードラインに出す名前. */
  name: string
  /** 括弧の読み方 (Lisp の方言. 無ければ `null`). */
  language: 'scheme' | 'elisp' | null
  /** 字下げにタブを使うなら `true` (Emacs の `indent-tabs-mode`). */
  indent_tabs: boolean
  /** タブの幅 (Emacs の `tab-width`). */
  tab_width: number
}

/** 描く内容. */
export interface Frame {
  /** ウィンドウ. */
  windows: WindowFrame[]
  /** 選んでいるウィンドウの番号. */
  selected: number
  /** バッファ (開いた順). */
  buffers: BufferFrame[]
  /** エコー領域. */
  message: string
  /** タブの名前 (タブが 2 つ未満なら空. 空ならタブの行を出さない). */
  tabs: string[]
  /** 選んでいるタブの番号 (0 から). */
  tab: number
  /** 長い行を折り返さずに切るか (Lisp の `truncate-lines`). */
  truncate_lines?: boolean
  /** この桁以上に字下げした行は出さない (Lisp の `selective-display`). */
  selective_display?: number | null
}

/** 画面からの入力. */
export type Input =
  | { kind: 'key'; key: string }
  | { kind: 'text'; text: string }
  | { kind: 'point'; window: number; pos: number; anchor: number | null }
  | { kind: 'command'; name: string }
  | { kind: 'find-file'; path: string }
  | { kind: 'select-tab'; number: number }
  | { kind: 'move-tab'; from: number; to: number }
  | { kind: 'close-tab'; number: number }
  | { kind: 'resize'; heights: [number, number][] }
  | { kind: 'widths'; widths: [number, number][] }
  | { kind: 'redraw' }
  | { kind: 'focus' }
  | { kind: 'close-window' }
  | { kind: 'minibuffer'; input: string }
  | { kind: 'completions'; items: string[]; selected: number | null; width: number }

/** エディタからの頼み. */
export interface EditorRequest {
  /** 返事と組にする番号. */
  id: number
  /** 操作の名前. */
  op: string
  /** 引数. */
  args: unknown[]
}

/**
 * 始めのフレームのウィンドウかを返します. ツリー, ターミナル, 更新の知らせは, ここにだけ出します.
 *
 * @returns 始めのフレームのウィンドウなら `true`. `C-x 5 2` などで開いたウィンドウなら `false`.
 */
export function isMainWindow(): boolean {
  return getCurrentWindow().label === 'main'
}

/**
 * 入力をエディタに送ります.
 *
 * @param input - 入力.
 * @returns 送ったら終わる Promise.
 */
export function sendInput(input: Input): Promise<void> {
  return invoke('session_input', { input })
}

/**
 * このウィンドウ (フレーム) の描く内容を受けます.
 *
 * @param handler - 受け取る関数.
 * @returns 受けるのをやめる関数.
 */
export function listenFrames(handler: (frame: Frame) => void): Promise<UnlistenFn> {
  return listen<Frame>('frame', ({ payload }) => handler(payload), {
    target: getCurrentWindow().label,
  })
}

/**
 * エディタからの頼みを受けて, 答えます. 答えが Promise なら, 終わるのを待って答えます. 番号が 0 の頼みには, 返事をしません.
 *
 * @param handler - 頼みに答える関数 (失敗したら投げる).
 * @returns 受けるのをやめる関数.
 */
export function listenRequests(
  handler: (op: string, args: unknown[]) => unknown,
): Promise<UnlistenFn> {
  const answer = ({ payload: { id, op, args } }: { payload: EditorRequest }) => {
    const reply = (value: unknown, error: string | null) =>
      id === 0 ? undefined : invoke('editor_reply', { id, value, error })
    void new Promise((resolve) => resolve(handler(op, args))).then(
      (value) => reply(value ?? null, null),
      (err) => reply(null, err instanceof Error ? err.message : String(err)),
    )
  }
  return listen<EditorRequest>('editor-request', answer, { target: getCurrentWindow().label })
}

/**
 * 文字 (Unicode のコードポイント) の数で数えた位置を, UTF-16 の単位の位置にします.
 *
 * @param text - 本文.
 * @param chars - 文字の数で数えた位置.
 * @returns UTF-16 の単位の位置 (本文の長さを超えない).
 */
export function utf16Offset(text: string, chars: number): number {
  let i = 0
  for (let n = 0; n < chars && i < text.length; n++) {
    i += isHighSurrogate(text.charCodeAt(i)) && isLowSurrogate(text.charCodeAt(i + 1)) ? 2 : 1
  }
  return i
}

/**
 * サロゲートペアの前の半分かを返します.
 *
 * @param code - UTF-16 の単位.
 * @returns 前の半分なら `true`.
 */
function isHighSurrogate(code: number): boolean {
  return code >= 0xd800 && code <= 0xdbff
}

/**
 * サロゲートペアの後ろの半分かを返します.
 *
 * @param code - UTF-16 の単位.
 * @returns 後ろの半分なら `true`.
 */
function isLowSurrogate(code: number): boolean {
  return code >= 0xdc00 && code <= 0xdfff
}
