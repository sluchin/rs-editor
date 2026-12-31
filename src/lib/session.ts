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
  /** カーソル (文字の位置). */
  point: number
  /** 見えている行. */
  rows: RowFrame[]
  /** カーソルの, 行の番号 (`rows` の中) と, その行の文字の位置. 見えていなければ `null`. */
  cursor: [number, number] | null
  /** 一番上の行 (バッファの行の番号. 0 から). */
  top_line: number
  /** モードラインに出す, 見えている所 (`All`, `Top`, `Bot`, 割合). */
  position?: string
  /** バッファの行の数 (行番号の幅を決める). */
  lines: number
  /** カーソルの行 (1 から数える). */
  line: number
  /** カーソルの桁 (行の始めからの文字の数. 0 から数える). */
  column: number
}

/** 窓の, 画面の 1 行 (位置は, 全て `text` の文字の位置). */
export interface RowFrame {
  /** バッファの行 (0 から). */
  line: number
  /** その行の中の, 折り返した何行目か (0 から). */
  wrap: number
  /** 出す文字 (タブは空白に, 制御文字は `^X` にしたもの). */
  text: string
  /** 字句 (始め, 終わり, 種類の名前). CSS のクラスは `cm-tok-<名前>`. */
  tokens: [number, number, string][]
  /** 強調する正規表現 (`highlight-regexp`) の範囲と, face の名前 (CSS のクラスは `cm-face-<名前>`. 空の名前は下線). */
  faces: [number, number, string[]][]
  /** 下線の範囲 (綴りの誤りの語). */
  underline: [number, number][]
  /** 行末の空白の印の範囲 (`whitespace-mode`). */
  trailing: [number, number][]
  /** リージョンの範囲 (矩形の領域のときは空). */
  region: [number, number][]
  /** リージョンが, 行の終わりの改行を含むか. */
  region_eol: boolean
  /** 核が決める印の範囲と, 種類 (`rectangle`, `paren-match`, `paren-mismatch`). CSS のクラスは `sv-<種類>`. */
  marks: [number, number, string][]
  /** 行の印 `=>` (Emacs の `overlay-arrow`) を, この行の始めに出すか. */
  arrow: boolean
  /** 目印 (`bm-toggle`) を付けた行か. */
  line_mark: boolean
  /** 最後のコミットから変わった行なら, 変わり方 (`insert`, `change`, `delete`. `diff-hl-mode`). */
  line_change: 'insert' | 'change' | 'delete' | null
  /** この行に重ねる画像 (ファイル, 画像の中の何行目か, 画像の行の数. `eww`). */
  image: [string, number, number] | null
}

/** バッファの描く内容. */
export interface BufferFrame {
  /** 名前. */
  name: string
  /** 本文の版. */
  version: number
  /** 本文の全体 (`viewer` の入力で頼んだバッファを, 初めてと, 書き換えた後に送る. ほかは `null`). */
  text: string | null
  /** 書き換えたか. */
  modified: boolean
  /** 読み取り専用か. */
  read_only: boolean
  /** ファイルのパス. */
  file: string | null
  /** dired のディレクトリ. */
  directory: string | null
  /** モードラインに足す文字. */
  mode_line_info?: string
  /** 文字の大きさの段 (0 は元の大きさ. 1 段は 1.2 倍). */
  text_scale?: number
  /** モードラインに出す版管理の状態. */
  vc_mode?: string
  /** メジャーモードの情報 (核が決める). */
  mode: MajorMode
  /** 効いている副モード (`display-line-numbers`, `hl-line`, `line-number`, `column-number` など). */
  minor_modes: string[]
}

/** メジャーモード (バッファの種類). */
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
  | { kind: 'viewer'; names: string[] }
  | {
      kind: 'click'
      window: number
      row: number
      column: number
      anchor: [number, number] | null
      count: number
    }
  | { kind: 'scroll'; window: number; lines: number }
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
