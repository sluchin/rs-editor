/**
 * ミニバッファ (画面の下の 1 行). メッセージ, 入力 (補完付き), 1 つのキーで答える問い (`read-key`. isearch も) を出します.
 */

import { useEffect, useRef, useState, KeyboardEvent } from 'react'
import { emacsKey } from '../lib/keys'
import { complete, type Completion } from '../lib/complete'
import { historyText, searchHistory, stepHistory } from '../lib/history'
import {
  breakEdit,
  editLine,
  isLineKey,
  isPrefixKey,
  NO_EDIT,
  startEdit,
  type LineState,
} from '../lib/lineEdit'
import '../styles/Minibuffer.css'

/** メッセージを出している状態. */
interface MinibufferMessageState {
  mode: 'message'
  /** メッセージ (空なら既定のメッセージ). */
  text: string
}

/** 入力を待っている状態. */
export interface MinibufferInputState {
  mode: 'input'
  /** プロンプト. */
  prompt: string
  /** 入力. */
  input: string
  /** Tab で補完する候補 (無ければ補完しない). */
  completions?: readonly string[]
  /** 入力が変わるたびに, エディタに知らせるか. */
  preview?: boolean
  /** Tab で補完する関数 (ファイルの名前など, 候補を入力から探すとき. `completions` より先に使う). */
  complete?: (input: string) => Promise<Completion>
  /** M-p と M-n で出す, 入力の履歴 (新しい順). */
  history?: readonly string[]
  /** 出している履歴の位置 (1 から数える. 0 なら入力していた文字). */
  historyPos?: number
  /** 履歴を出す前に, 入力していた文字. */
  historySaved?: string
  /** `M-n` で履歴の先に出す, 既定の値 (位置 -1, -2, ...). */
  defaults?: readonly string[]
  /** `M-r` / `M-s` で正規表現を入力しているとき (`older` は古い方へ探すか). */
  historySearch?: { older: boolean }
  /** `M-r` / `M-s` で最後に探した正規表現. */
  historyRegexp?: string
}

/** 1 つのキーで答える問い (`read-key`. query-replace の `y`, `n`, isearch の文字など). */
export interface MinibufferQueryState {
  mode: 'query'
  /** プロンプト. */
  prompt: string
}

/** ミニバッファの状態. */
export type MinibufferState = MinibufferMessageState | MinibufferInputState | MinibufferQueryState

/** {@link Minibuffer} のプロパティ. */
interface MinibufferProps {
  /** ミニバッファの状態. */
  state: MinibufferState
  /** 入力が変わったときに呼びます (Tab で補完したときも). */
  onInputChange: (value: string, state: MinibufferInputState) => void
  /** Enter で入力を確定したときに呼びます. */
  onSubmit: (value: string) => void
  /** C-g (`abort-minibuffers`), C-] (`abort-recursive-edit`) か Escape でやめたときに呼びます. */
  onCancel: () => void
  /** 問いに答えたキー (Emacs の書き方. `y`, `SPC`, `C-g` など). 変換して確定した文字は, 1 文字ずつの列にする. */
  onQueryKey: (key: string | string[]) => void
  /** 補完の候補の一覧が変わったときに呼びます (`*Completions*` のウィンドウに出す. 空なら閉じる. `selected` は選んでいる候補の位置). */
  onCompletions: (items: string[], selected: number | null) => void
  /** `*Completions*` のウィンドウで押された候補 (同じ候補をもう一度押したと分かるよう, 番号 `n` を付ける). */
  picked: { text: string; n: number } | null
}

/**
 * ミニバッファをやめるキーなら `true` (Emacs の `C-g` (`abort-minibuffers`) と `C-]` (`abort-recursive-edit`). Escape も).
 *
 * @param e - キーのイベント.
 * @returns やめるキーなら `true`.
 */
function isQuitKey(e: KeyboardEvent<HTMLInputElement>): boolean {
  return e.key === 'Escape' || (e.ctrlKey && (e.key === 'g' || e.key === ']'))
}

/** メッセージが空のときに出す, 既定のメッセージ. */
const DEFAULT_MESSAGE = 'For information about this editor, see the README.'

/**
 * ミニバッファを出します.
 *
 * @param props - プロパティ.
 * @returns ミニバッファ.
 */
export default function Minibuffer({
  state,
  onInputChange,
  onSubmit,
  onCancel,
  onQueryKey,
  onCompletions,
  picked,
}: MinibufferProps) {
  const inputRef = useRef<HTMLInputElement>(null)
  // 問いの欄で, 日本語などの変換中か
  const composing = useRef(false)
  // Tab で補完したときの, 候補の一覧 (`[No match]` のときは null). 別の入力 (プロンプト) に移ったら, 出さない
  const inputKey = `${state.mode}:${state.mode === 'input' ? state.prompt : ''}`
  const [completion, setCompletion] = useState<{
    key: string
    list: string[] | null
    /** `M-<down>` / `M-<up>` で選んだ候補の位置 (選んでいなければ -1). */
    selected: number
    /** 候補を選ぶときに, 入力の前に残す部分 (ファイルの名前は, 最後の `/` まで). */
    base: string
  }>({ key: '', list: [], selected: -1, base: '' })
  const shown = completion.key === inputKey ? completion.list : []
  const selected = completion.key === inputKey ? completion.selected : -1
  const setShown = (list: string[] | null, base = '') =>
    setCompletion({ key: inputKey, list, selected: -1, base })
  // 候補の一覧を, `*Completions*` のウィンドウに出す (出したことがあるときだけ, 空にして閉じさせる)
  const items = shown ?? []
  const listKey = items.join('\n')
  const listed = useRef(false)
  useEffect(() => {
    if (items.length === 0 && !listed.current) return
    listed.current = items.length > 0
    onCompletions(items, selected >= 0 ? selected : null)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [listKey, selected])
  // 入力の後ろに出す知らせ (履歴の端). 入力を変えたら, 出さない
  const [note, setNote] = useState({ key: '', text: '' })
  const shownNote = note.key === inputKey ? note.text : ''

  /**
   * 候補を選んで, 入力に入れます (候補の一覧は閉じる).
   *
   * @param index - 候補の位置.
   */
  const choose = (index: number) => {
    setCompletion({ ...completion, list: [], selected: -1 })
    onInputChange(completion.base + (shown as string[])[index], state as MinibufferInputState)
  }
  // `*Completions*` のウィンドウで候補を押したら、その候補を選ぶ
  const handledPick = useRef(0)
  useEffect(() => {
    if (picked === null || picked.n === handledPick.current) return
    handledPick.current = picked.n
    const index = items.indexOf(picked.text)
    // 別のウィンドウでの操作 (外の出来事) を, 入力に写すので, 効果の中で状態を変える
    // eslint-disable-next-line react-hooks/set-state-in-effect
    if (index >= 0) choose(index)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picked])

  // 行の編集: 直前の編集と, 順に処理するための列 (続けて押したキーが, 前の結果に重なるように)
  const lastEdit = useRef<LineState>(NO_EDIT)
  // 前置引数を打っている途中か (次のキーを, 返事を待たずに行の編集に回す)
  const prefixing = useRef(false)
  const edits = useRef(Promise.resolve())
  // 終わっていない編集の数 (ある間の文字と Enter は, 列に並べて, 編集の後にする)
  const pending = useRef(0)
  useEffect(() => {
    lastEdit.current = startEdit(state.mode === 'input' ? state.input : '')
    prefixing.current = false
    // 始めの入力は, ミニバッファを開いたときだけ覚える
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [inputKey])

  // 入力を待つときは, 入力欄にフォーカスを移す
  useEffect(() => {
    if (state.mode !== 'message') {
      inputRef.current?.focus()
    }
  }, [state.mode])

  if (state.mode === 'query') {
    /**
     * 問いに答えたキーを, Emacs の書き方で返します (C-g も. やめるかは, エディタが決める).
     * 修飾キーだけなら次のキーを待ちます. 日本語の変換中のキーは, IME に任せます.
     *
     * @param e - キーのイベント.
     */
    const handleQueryKey = (e: KeyboardEvent<HTMLInputElement>) => {
      if (e.nativeEvent.isComposing || e.keyCode === 229) return
      const key = emacsKey(e.nativeEvent)
      if (key === null) return
      e.preventDefault()
      onQueryKey(key)
    }
    /**
     * キーで送らなかった文字 (日本語の入力で確定した文字など) で答えます. 欄は空に戻します.
     *
     * @param field - 問いの欄.
     * @param text - 文字.
     */
    const answerText = (field: HTMLInputElement, text: string) => {
      field.value = ''
      if (text) onQueryKey([...text].map((c) => (c === ' ' ? 'SPC' : c)))
    }
    return (
      <div className="minibuffer">
        <span className="minibuffer-prompt">{state.prompt}</span>
        <input
          ref={inputRef}
          className="minibuffer-input minibuffer-query"
          autoComplete="off"
          spellCheck={false}
          onKeyDown={handleQueryKey}
          onCompositionStart={() => {
            composing.current = true
          }}
          onCompositionEnd={(e) => {
            composing.current = false
            answerText(e.currentTarget, e.data || e.currentTarget.value)
          }}
          onInput={(e) => {
            // 変換中は, 確定したときに答える
            if ((e.nativeEvent as InputEvent).isComposing || composing.current) return
            answerText(e.currentTarget, e.currentTarget.value)
          }}
          onPaste={(e) => e.preventDefault()}
        />
      </div>
    )
  }

  if (state.mode === 'input') {
    /**
     * 入力欄のキーを受けます. Tab での補完, Enter での確定, C-g / C-] / Escape でやめる.
     *
     * @param e - キーのイベント.
     */
    /**
     * 履歴の位置を動かして, その文字を入力欄に出します.
     *
     * @param pos - 新しい位置.
     * @param items - 履歴.
     * @param defaults - 既定の値.
     * @param saved - 履歴を出す前に入力していた文字.
     * @param base - 入力の状態 (省くと, 今の状態).
     */
    const showHistory = (
      pos: number,
      items: readonly string[],
      defaults: readonly string[],
      saved: string,
      base: MinibufferInputState = state,
    ) => {
      const text = historyText(items, defaults, saved, pos)
      setShown([])
      setNote({ key: '', text: '' })
      onInputChange(text, { ...base, historyPos: pos, historySaved: saved })
    }

    const handleKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
      // 日本語などの変換中のキー (変換を確定する Enter も) は, IME に任せる
      // (WebKit は, 確定の Enter で isComposing が false でも, keyCode を 229 にする)
      if (e.nativeEvent.isComposing || e.keyCode === 229) return

      // 行の編集 (C-a, C-k, M-d, C-y など)
      const key = emacsKey(e.nativeEvent)
      if (isLineKey(key, prefixing.current)) {
        e.preventDefault()
        prefixing.current = isPrefixKey(key, prefixing.current)
        const input = e.currentTarget
        edits.current = edits.current
          .then(async () => {
            const edited = await editLine(input, key, lastEdit.current)
            if (edited === null) return
            lastEdit.current = edited.last
            if (edited.changed) {
              setShown([])
              setNote({ key: '', text: '' })
              onInputChange(edited.text, state)
            }
          })
          .catch(() => undefined)
          .finally(() => {
            pending.current -= 1
          })
        pending.current += 1
        return
      }
      // 編集の返事を待つあいだに打った文字は, 編集の後に入れる
      const typed = !e.ctrlKey && !e.altKey && !e.metaKey && Array.from(e.key).length === 1
      if (pending.current > 0 && typed) {
        e.preventDefault()
        const input = e.currentTarget
        const character = e.key
        lastEdit.current = breakEdit(lastEdit.current)
        edits.current = edits.current
          .then(() => {
            input.setRangeText(
              character,
              input.selectionStart as number,
              input.selectionEnd as number,
              'end',
            )
            onInputChange(input.value, state)
          })
          .finally(() => {
            pending.current -= 1
          })
        pending.current += 1
        return
      }
      // 修飾キーだけのほかは, 続けて切ることと, `M-y` を打ち切る
      if (key !== null) {
        lastEdit.current = breakEdit(lastEdit.current)
        prefixing.current = false
      }

      // 入力の履歴 (M-p と ↑ で古い方へ, M-n と ↓ で新しい方へ. 履歴の先では既定の値)
      const older = (e.altKey && e.key === 'p') || (!e.altKey && e.key === 'ArrowUp')
      const newer = (e.altKey && e.key === 'n') || (!e.altKey && e.key === 'ArrowDown')
      if ((older || newer) && !e.ctrlKey && !e.metaKey && !state.historySearch) {
        e.preventDefault()
        const items = state.history ?? []
        const defaults = state.defaults ?? []
        const current = state.historyPos ?? 0
        const step = stepHistory(items, defaults, current, older)
        if ('error' in step) {
          setNote({ key: inputKey, text: `[${step.error}]` })
        } else {
          showHistory(
            step.pos,
            items,
            defaults,
            current === 0 ? state.input : (state.historySaved as string),
          )
        }
        return
      }

      // 入力の履歴を正規表現で探す (M-r で古い方へ, M-s で新しい方へ). 正規表現はこの入力欄に打つ
      if (e.altKey && (e.key === 'r' || e.key === 's') && !state.historySearch) {
        e.preventDefault()
        const saved = (state.historyPos ?? 0) === 0 ? state.input : (state.historySaved as string)
        setNote({ key: '', text: '' })
        onInputChange('', {
          ...state,
          historySearch: { older: e.key === 'r' },
          historySaved: saved,
        })
        return
      }
      if (state.historySearch && e.key === 'Enter') {
        e.preventDefault()
        const regexp = state.input === '' ? (state.historyRegexp ?? '') : state.input
        const items = state.history ?? []
        const current = state.historyPos ?? 0
        const restored = { ...state, historySearch: undefined, historyRegexp: regexp }
        const step = searchHistory(items, current, regexp, state.historySearch.older)
        if ('error' in step) {
          setNote({ key: inputKey, text: `[${step.error}]` })
          onInputChange(
            historyText(items, state.defaults ?? [], state.historySaved as string, current),
            restored,
          )
        } else {
          showHistory(step.pos, items, state.defaults ?? [], state.historySaved as string, restored)
        }
        return
      }

      // 候補の一覧を出しているとき: `M-<down>` `M-<up>` (`M-v` も) で選び, `RET` で入力に入れる
      if (shown !== null && shown.length > 0) {
        const move = e.altKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'v')
        if (move) {
          e.preventDefault()
          const next =
            e.key === 'ArrowUp' || e.key === 'v'
              ? (selected <= 0 ? shown.length : selected) - 1
              : (selected + 1) % shown.length
          setCompletion({ ...completion, selected: next })
          return
        }
        // `M-RET` は選んでいる候補だけを入力に入れる (`RET` は, 選んでいれば同じ. 選んでいなければ確定する)
        if (e.key === 'Enter' && (selected >= 0 || e.altKey)) {
          e.preventDefault()
          if (selected >= 0) choose(selected)
          return
        }
      }

      if (e.key === 'Tab' && (state.complete || state.completions)) {
        e.preventDefault()
        // ファイルの名前は, 最後の `/` の後ろだけを, 候補で置き換える
        const base = state.complete ? state.input.slice(0, state.input.lastIndexOf('/') + 1) : ''
        const show = ({ value, matches }: Completion) => {
          setShown(matches.length === 0 ? null : matches.length === 1 ? [] : matches, base)
          onInputChange(value, state)
        }
        if (state.complete) {
          void state.complete(state.input).then((result) => {
            // 補完を待つあいだに, 入力を変えたか, ミニバッファを閉じたなら, 捨てる
            if (inputRef.current?.value === state.input) show(result)
          })
        } else {
          show(complete(state.input, state.completions as readonly string[]))
        }
        return
      }

      if (e.key === 'Enter') {
        e.preventDefault()
        if (pending.current === 0) {
          onSubmit(state.input)
        } else {
          // 編集の後の文字で確定する
          const input = e.currentTarget
          edits.current = edits.current.then(() => onSubmit(input.value))
        }
      } else if (isQuitKey(e)) {
        e.preventDefault()
        onCancel()
      }
    }

    return (
      <div className="minibuffer">
        <span className="minibuffer-prompt">
          {state.historySearch
            ? `${state.historySearch.older ? 'Previous' : 'Next'} element matching (regexp): `
            : state.prompt}
        </span>
        <input
          ref={inputRef}
          className="minibuffer-input"
          value={state.input}
          onChange={(e) => {
            setShown([])
            setNote({ key: '', text: '' })
            onInputChange(e.target.value, state)
          }}
          onKeyDown={handleKeyDown}
          spellCheck={false}
        />
        {shown === null && <span className="minibuffer-note">[No match]</span>}
        {shownNote !== '' && <span className="minibuffer-note">{` ${shownNote}`}</span>}
      </div>
    )
  }

  return <div className="minibuffer">{state.text || DEFAULT_MESSAGE}</div>
}
