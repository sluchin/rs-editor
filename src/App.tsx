/**
 * アプリの画面. エディタ (Rust) が送る描く内容 (frame) を, ウィンドウとモードラインとミニバッファに映します.
 * キーと文字とクリックはエディタに送り, エディタの問い (`read-string` など) にミニバッファで答えます.
 */

import { useEffect, useRef, useState } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import WindowView, { type WindowHandle } from './components/WindowView'
import ModeLine from './components/ModeLine'
import Minibuffer, {
  type MinibufferInputState,
  type MinibufferState,
} from './components/Minibuffer'
import ProjectTree from './components/ProjectTree'
import { loadTreeRoot, saveTreeRoot } from './lib/treeState'
import { loadTabBarVisible, saveTabBarVisible } from './lib/tabBarState'
import {
  loadTerminalHeight,
  loadTerminalVisible,
  saveTerminalHeight,
  saveTerminalVisible,
} from './lib/terminalState'
import TerminalPanel from './components/TerminalPanel'
import TabBar from './components/TabBar'
import MarkdownViewer from './components/MarkdownViewer'
import type { Text } from '@codemirror/state'
import AppMenu from './components/AppMenu'
import AboutDialog from './components/AboutDialog'
import UpdateNotice from './components/UpdateNotice'
import { loadUpdateNotice, saveUpdateNotice } from './lib/updateCheck'
import { getAppInfo } from './lib/appInfo'
import type { AppInfo } from './lib/appInfo'
import { COMPLETIONS_BUFFER, candidateAt, completeFileName } from './lib/complete'
import { type DocEntry, DocStore } from './lib/docs'
import { highlightFlags, type Highlight, type Token } from './lib/faces'
import {
  createPath,
  deletePath,
  getHomeDir,
  gitStatus,
  listDirectory,
  projectRoot,
  renamePath,
} from './lib/fileOps'
import { HISTORY_LENGTH, addToHistory } from './lib/history'
import { emacsKey } from './lib/keys'
import { fileDirectory } from './lib/paths'
import {
  type BufferFrame,
  type Frame,
  type HighlightFrame,
  type Input,
  listenFrames,
  listenRequests,
  sendInput,
  isMainWindow,
  utf16Offset,
} from './lib/session'
import { setBackgroundColor, setFont, setForegroundColor } from './lib/theme'
import './App.css'

/** 色付けの face が既定 (`hi-yellow`) なら, 下線にする (howm のリンクなど). */
const DEFAULT_FACE = 'hi-yellow'

/** 始めの描く内容 (エディタから受けるまで). */
const EMPTY_FRAME: Frame = { windows: [], selected: 0, buffers: [], message: '', tabs: [], tab: 0 }

/** ミニバッファで答えを待っている問い. */
interface Question {
  /** 出す状態. */
  state: Exclude<MinibufferState, { mode: 'message' }>
  /** 入力の履歴の名前. */
  history: string
  /** 核が渡した履歴の中身 (Lisp の変数. 名前の履歴の代わりに使い, 加えない). */
  items?: readonly string[]
  /** 答える. */
  resolve: (value: string) => void
  /** やめる. */
  reject: (error: Error) => void
}

/** 色付けの, 前に作ったもの (同じなら, 同じ配列にして引き直さない). */
const highlightCache = new Map<string, Highlight[]>()

/** バッファごとの, 前の字句 (同じ内容なら同じ配列を返すため). */
const previousTokens = new Map<string, readonly Token[]>()

/**
 * 字句が前と同じなら, 前の配列を返します (画面の色付けを, 引き直さないため).
 *
 * @param name - バッファの名前.
 * @param tokens - 描く内容の字句.
 * @returns 字句 (同じ内容なら同じ配列).
 */
function stableTokens(name: string, tokens: readonly Token[]): readonly Token[] {
  const previous = previousTokens.get(name)
  if (
    previous &&
    previous.length === tokens.length &&
    previous.every(
      (t, i) => t.from === tokens[i].from && t.to === tokens[i].to && t.kind === tokens[i].kind,
    )
  ) {
    return previous
  }
  previousTokens.set(name, tokens)
  return tokens
}

/**
 * 描く内容の色付けを, ウィンドウの色付けにします.
 *
 * @param highlights - 描く内容の色付け.
 * @returns 色付け (同じ内容なら同じ配列).
 */
function toHighlights(highlights: readonly HighlightFrame[]): Highlight[] {
  const key = JSON.stringify(highlights)
  let cached = highlightCache.get(key)
  if (!cached) {
    cached = highlights.flatMap(({ regexp, face, group, fold }) => {
      // JavaScript で使えない正規表現と, 空の文字に合う正規表現は, 除く
      try {
        if (new RegExp(regexp, highlightFlags(regexp, fold)).test('')) return []
      } catch {
        return []
      }
      const highlight: Highlight = { regexp }
      if (face !== DEFAULT_FACE) highlight.face = face
      if (group) highlight.group = group
      if (fold) highlight.fold = true
      return [highlight]
    })
    highlightCache.set(key, cached)
  }
  return cached
}

/**
 * パスの `~/` を, ホームディレクトリにします (ディレクトリを読むため).
 *
 * @param dir - ディレクトリ.
 * @param home - ホームディレクトリ.
 * @returns 展開したディレクトリ.
 */
function expandTilde(dir: string, home: string): string {
  return dir.startsWith('~/') ? home.replace(/\/+$/, '') + dir.slice(1) : dir
}

/**
 * アプリの画面 (サイドバー, ウィンドウ, モードライン, ミニバッファ).
 *
 * @returns 画面.
 */
/**
 * 核が渡す引数から, 文字列のリストを取り出します.
 *
 * @param value - 引数 (文字列の配列のはず).
 * @returns 文字列だけの配列 (配列でなければ空).
 */
function stringList(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : []
}

function App() {
  // 描く内容と, 出しているバッファの本文
  const [{ frame, entries }, setShown] = useState<{
    frame: Frame
    entries: Record<string, DocEntry>
  }>({ frame: EMPTY_FRAME, entries: {} })
  const docs = useRef(new DocStore())
  const [question, setQuestion] = useState<Question | null>(null)
  const [inputState, setInputState] = useState<MinibufferInputState | null>(null)
  // `*Completions*` のウィンドウで押された候補 (ミニバッファが、入力に入れる)
  const [picked, setPicked] = useState<{ text: string; n: number } | null>(null)
  const [histories, setHistories] = useState<Record<string, string[]>>({})
  // 前に出していたツリーは, 起動のときに, 同じ根で出す (初めての起動では、出さない)
  // `C-x 5 2` などで開いたウィンドウには, ツリーもターミナルも出さない
  const [isMain] = useState(isMainWindow)
  const [treeRoot, setTreeRoot] = useState<string | null>(() => (isMain ? loadTreeRoot() : null))
  useEffect(() => {
    if (isMain) saveTreeRoot(treeRoot)
  }, [isMain, treeRoot])
  // タブの行を出すか (前の状態を、起動のときに戻す)
  const [tabBarVisible, setTabBarVisible] = useState(loadTabBarVisible)
  // 文書のビューアで見ているバッファの名前と本文 (無ければ null). 本文は, frame が来るたびに読み直す
  const [viewer, setViewer] = useState<{ name: string; text: string } | null>(null)
  const viewerName = useRef<string | null>(null)
  // ビューアに渡した本文 (変わらなければ, 渡し直さない)
  const viewerDoc = useRef<Text | null>(null)
  useEffect(() => {
    saveTabBarVisible(tabBarVisible)
  }, [tabBarVisible])
  // 下のターミナル. 出したことがあれば、隠してもシェルは動かしたままにする (シェルが終わったら、片付けて、次に出すとき作り直す)
  const [terminalVisible, setTerminalVisible] = useState(() => isMain && loadTerminalVisible())
  // タブの疑似端末の ID (並べる順) と、選んでいるタブ、次に振る ID
  const [terminals, setTerminals] = useState({
    ids: terminalVisible ? [1] : [],
    active: 1,
    next: terminalVisible ? 2 : 1,
  })
  const terminalIds = terminals.ids
  // タブが 1 つも無ければ、パネルは出さない (最後のタブを閉じたとき)
  const terminalShown = terminalVisible && terminalIds.length > 0
  const [terminalHeight, setTerminalHeight] = useState(loadTerminalHeight)
  const [terminalFocus, setTerminalFocus] = useState(0)
  // 設定で決めたプロジェクトの根 (決めていなければ null)
  const configuredRoot = useRef<string | null>(null)
  useEffect(() => {
    if (isMain) saveTerminalVisible(terminalShown)
  }, [isMain, terminalShown])
  useEffect(() => {
    saveTerminalHeight(terminalHeight)
  }, [terminalHeight])
  /** 新しいターミナルのタブを作って、選ぶ. */
  const newTerminal = (): void => {
    setTerminals((t) => ({ ids: [...t.ids, t.next], active: t.next, next: t.next + 1 }))
    setTerminalFocus((n) => n + 1)
  }
  /** ターミナルのタブを閉じる (選んでいたら、隣を選ぶ). 続けて呼んでも、最新の一覧から作る. */
  const closeTerminal = (id: number): void => {
    setTerminals((t) => {
      const rest = t.ids.filter((x) => x !== id)
      const index = t.ids.indexOf(id)
      const active =
        id === t.active && rest.length > 0 ? rest[Math.min(index, rest.length - 1)] : t.active
      return { ...t, ids: rest, active }
    })
  }
  // ツリーへフォーカスを移す頼みの数 (増えるたびに移す)
  const [treeFocus, setTreeFocus] = useState(0)
  // 「〜について」のダイアログに出す名前とバージョン (null なら、ダイアログを出さない)
  const [about, setAbout] = useState<AppInfo | null>(null)
  const views = useRef(new Map<number, WindowHandle>())
  const home = useRef('/')
  const heights = useRef('')
  const widths = useRef('')
  const exitConfirmed = useRef(false)

  const buffer = (name: string): BufferFrame | undefined =>
    frame.buffers.find((b) => b.name === name)
  const selectedWindow = frame.windows.find((w) => w.id === frame.selected)
  const selectedBuffer = selectedWindow && buffer(selectedWindow.buffer)

  /**
   * バッファの既定のディレクトリ (後ろに `/` を付ける).
   *
   * @param b - バッファ (無ければホームディレクトリ).
   * @returns ディレクトリ.
   */
  const defaultDirectory = (b: BufferFrame | undefined): string => {
    if (b?.directory) return b.directory.replace(/\/*$/, '/')
    if (b?.file) return fileDirectory(b.file)
    return home.current.endsWith('/') ? home.current : `${home.current}/`
  }

  /**
   * ミニバッファで聞きます.
   *
   * @param state - 出す状態.
   * @param history - 入力の履歴の名前.
   * @param items - 核が渡した履歴の中身 (省くと, 名前の履歴).
   * @returns 答え. やめたら `Quit` で失敗する.
   */
  const ask = (
    state: Question['state'],
    history: string,
    items?: readonly string[],
  ): Promise<string> =>
    new Promise((resolve, reject) => {
      // 結果を見せる問いは, 始めの入力も知らせる
      if (state.mode === 'input' && state.preview) {
        void sendInput({ kind: 'minibuffer', input: state.input })
      }
      setInputState(state.mode === 'input' ? state : null)
      setQuestion({ state, history, items, resolve, reject })
    })

  /**
   * 選んでいるウィンドウを返します.
   *
   * @returns ウィンドウ (無ければ失敗).
   */
  const selectedView = (): WindowHandle => {
    const view = views.current.get(frame.selected)
    if (!view) throw new Error('No window is selected')
    return view
  }

  /**
   * 1 から数えた文字の位置を, 選んでいるウィンドウの本文の UTF-16 の位置にします.
   *
   * @param value - 位置.
   * @returns UTF-16 の位置.
   */
  const viewOffset = (value: unknown): number =>
    utf16Offset(selectedView().doc().toString(), Math.max(Number(value) - 1, 0))

  /**
   * エディタの頼みに答えます.
   *
   * @param op - 操作.
   * @param args - 引数.
   * @returns 答え.
   */
  const perform = (op: string, args: unknown[]): unknown => {
    const root = document.documentElement
    switch (op) {
      case 'read-string': {
        const prompt = String(args[0])
        const history = prompt === 'M-x ' ? 'extended-command' : 'minibuffer'
        const input = String(args[1] ?? '')
        // 履歴の中身 (Lisp の変数) と, 始めの位置 (Emacs の HISTORY の (SYMBOL . POSITION))
        const items = Array.isArray(args[4]) ? stringList(args[4]) : undefined
        const start = Math.min(
          Math.max(Number(args[5] ?? 0), 0),
          (items ?? histories[history] ?? []).length,
        )
        return ask(
          {
            mode: 'input',
            prompt,
            input,
            defaults: stringList(args[3]),
            historyPos: start,
            historySaved: input,
            preview: args[6] === true,
          },
          history,
          items,
        )
      }
      case 'read-file-name':
        return ask(
          {
            mode: 'input',
            prompt: String(args[0]),
            input: String(args[1] ?? '') || defaultDirectory(selectedBuffer),
            defaults: stringList(args[3]),
            complete: (text) =>
              completeFileName(text, (dir) => listDirectory(expandTilde(dir, home.current))),
          },
          'file-name',
        )
      case 'completing-read': {
        const prompt = String(args[0])
        return ask(
          {
            mode: 'input',
            prompt,
            input: String(args[2] ?? ''),
            completions: (args[1] as unknown[]).map(String),
          },
          prompt === 'M-x ' ? 'extended-command' : 'minibuffer',
        )
      }
      case 'read-key':
        return ask({ mode: 'query', prompt: String(args[0] ?? '') }, '')
      case 'window-top-line':
        return views.current.get(Number(args[0]))?.topLine() ?? 0
      case 'recenter':
        selectedView().recenter(typeof args[0] === 'number' ? args[0] : null)
        return null
      case 'outline-flag-region': {
        const [a, b] = [viewOffset(args[0]), viewOffset(args[1])]
        selectedView().foldRegion(Math.min(a, b), Math.max(a, b), args[2] === true)
        return null
      }
      case 'outline-invisible-p': {
        const pos = viewOffset(args[0])
        return pos < selectedView().doc().length && selectedView().invisible(pos)
      }
      case 'set-background-color':
        setBackgroundColor(root, String(args[0]))
        return null
      case 'set-foreground-color':
        setForegroundColor(root, String(args[0]))
        return null
      case 'set-font':
        setFont(
          root,
          typeof args[0] === 'string' ? args[0] : null,
          typeof args[1] === 'number' ? args[1] : null,
        )
        return null
      // 設定 (project-default-root) で決めたプロジェクトの根 (起動のときに 1 回). ターミナルを開く場所に使う
      case 'project-root':
        configuredRoot.current = String(args[0])
        return null
      case 'toggle-project-tree': {
        // 核が, モード ('set, 'focus, 'toggle) と, ディレクトリにそろえて頼む.
        // 'set なら, 2 つ目のディレクトリ (絶対パス) を根にして出す.
        // 'focus なら, 消さずに, ツリーへフォーカスを移す. 'toggle なら, 出し入れする (2 つ目は, 出すときの, 設定の根).
        const focus = args[0] === 'focus'
        if (args[0] === 'set') {
          setTreeRoot(String(args[1]).replace(/\/+$/, '') || '/')
          return null
        }
        if (treeRoot !== null) {
          if (focus) setTreeFocus((n) => n + 1)
          else setTreeRoot(null)
          return null
        }
        // 設定 (project-tree-default-root) があれば、それを根にする. 無ければ、バッファのプロジェクトの根
        const configured = typeof args[1] === 'string' && args[1] !== '' ? args[1] : null
        return (
          configured !== null
            ? Promise.resolve(configured)
            : projectRoot(defaultDirectory(selectedBuffer))
        ).then((dir) => {
          setTreeRoot(dir.replace(/\/+$/, '') || '/')
          if (focus) setTreeFocus((n) => n + 1)
          return null
        })
      }
      // クリップボード (Emacs の gui-set-selection, gui-selection-value). 使えなければ, 何もしない (nil)
      case 'gui-set-selection':
        return Promise.resolve()
          .then(() => navigator.clipboard.writeText(String(args[0])))
          .then(
            () => null,
            () => null,
          )
      case 'gui-selection-value':
        return Promise.resolve()
          .then(() => navigator.clipboard.readText())
          .catch(() => null)
      // 全ての文字の大きさ (global-text-scale-adjust). 1 段は 5%
      case 'frame--set-text-scale':
        root.style.setProperty('--global-text-scale', String(1 + Number(args[0]) * 0.05))
        return null
      // C-z: 窓を最小化する (Emacs の suspend-frame)
      case 'frame--suspend':
        return getCurrentWindow()
          .minimize()
          .then(() => null)
      case 'kill-emacs':
        exitConfirmed.current = true
        return getCurrentWindow()
          .close()
          .then(() => null)
      default:
        throw new Error(`Unknown editor operation: ${op}`)
    }
  }
  const latestPerform = useRef(perform)
  useEffect(() => {
    latestPerform.current = perform
  })

  // 描く内容と頼みを受け始めてから, エディタに描き直してもらう (エディタは, 初めの入力で動き出す)
  useEffect(() => {
    let stopped = false
    const stops: (() => void)[] = []
    void getHomeDir()
      .then((dir) => {
        home.current = dir
      })
      .catch(() => undefined)
    void Promise.all([
      listenFrames((next) => {
        docs.current.apply(next.buffers)
        const shown = next.windows.map((w) => [w.buffer, docs.current.get(w.buffer)])
        setShown({ frame: next, entries: Object.fromEntries(shown) })
        const name = viewerName.current
        const doc = name === null ? null : docs.current.get(name).doc
        if (name !== null && doc !== viewerDoc.current) {
          viewerDoc.current = doc
          setViewer({ name, text: (doc as Text).toString() })
        }
      }),
      listenRequests((op, args) => latestPerform.current(op, args)),
    ]).then((unlistens) => {
      stops.push(...unlistens)
      // 受け始める前に, 画面を閉じた (開発版の StrictMode では, 1 度閉じて開き直す)
      if (stopped) stops.forEach((stop) => stop())
      else void sendInput({ kind: 'redraw' })
    })
    return () => {
      stopped = true
      stops.forEach((stop) => stop())
    }
  }, [])

  // ウィンドウのフォーカスが外れていても (モードラインを押したときなど), キーをエディタに送る
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.target !== document.body) return
      const key = emacsKey(event)
      if (key === null) return
      event.preventDefault()
      void sendInput({ kind: 'key', key })
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  // OS のウィンドウを選んだら, そのフレームを選ぶ
  useEffect(() => {
    const onFocus = () => void sendInput({ kind: 'focus' })
    window.addEventListener('focus', onFocus)
    return () => window.removeEventListener('focus', onFocus)
  }, [])

  // 描いた後に, ウィンドウの見えている行の数を知らせる (変わったときだけ)
  useEffect(() => {
    const list: [number, number][] = [...views.current].map(([id, view]) => [id, view.bodyHeight()])
    const key = JSON.stringify(list)
    if (list.length > 0 && key !== heights.current) {
      heights.current = key
      void sendInput({ kind: 'resize', heights: list })
    }
    const columns: [number, number][] = [...views.current].map(([id, view]) => [
      id,
      view.bodyWidth(),
    ])
    const columnsKey = JSON.stringify(columns)
    if (columns.length > 0 && columnsKey !== widths.current) {
      widths.current = columnsKey
      void sendInput({ kind: 'widths', widths: columns })
    }
  })

  /**
   * 問いを閉じます.
   */
  const closeQuestion = () => {
    setQuestion(null)
    setInputState(null)
  }

  /**
   * 入力を確定します.
   *
   * @param value - 入力.
   */
  const handleSubmit = (value: string) => {
    const { history, items, resolve } = question as Question
    if (!items) {
      setHistories((prev) => ({
        ...prev,
        [history]: addToHistory(prev[history] ?? [], value, HISTORY_LENGTH),
      }))
    }
    closeQuestion()
    resolve(value)
  }

  /**
   * 入力をやめます (C-g).
   */
  const handleCancel = () => {
    closeQuestion()
    ;(question as Question).reject(new Error('Quit'))
  }

  /**
   * 1 つのキーの問いに答えます.
   *
   * @param key - キー (Emacs の書き方).
   */
  const handleQueryKey = (key: string) => {
    closeQuestion()
    ;(question as Question).resolve(key)
  }

  /**
   * 入力をエディタに送ります.
   *
   * @param next - 入力.
   */
  const send = (next: Input) => {
    void sendInput(next)
  }

  // 新しいリリースを知らせるか (「≡」のメニューで切り替え, 覚える)
  const [updateNoticeOn, setUpdateNoticeOn] = useState(loadUpdateNotice)

  // 「≡」のメニュー (ツリーとタブの行の表示は、チェックで出し入れする)
  const menu = (
    <AppMenu
      panels={isMain}
      onNewTab={() => send({ kind: 'command', name: 'tab-new' })}
      onAbout={() => {
        getAppInfo()
          .then(setAbout)
          .catch(() => undefined)
      }}
      treeShown={treeRoot !== null}
      onToggleTree={() => {
        // 隠すのは、核に頼まず、すぐに行う. 出すときは、設定の根 (Lisp の変数) を使うため、コマンドで頼む
        if (treeRoot !== null) setTreeRoot(null)
        else send({ kind: 'command', name: 'project-tree' })
      }}
      tabBarShown={tabBarVisible}
      onToggleTabBar={() => setTabBarVisible((visible) => !visible)}
      updateNoticeOn={updateNoticeOn}
      onToggleUpdateNotice={() => {
        saveUpdateNotice(!updateNoticeOn)
        setUpdateNoticeOn(!updateNoticeOn)
      }}
      terminalShown={terminalShown}
      onToggleTerminal={() => {
        if (terminalShown) {
          setTerminalVisible(false)
          return
        }
        if (terminalIds.length === 0) newTerminal()
        else setTerminalFocus((n) => n + 1)
        setTerminalVisible(true)
      }}
    />
  )

  // ミニバッファで答えを待っている間は、タブやウィンドウを押せる (Emacs と同じ. エディタが、待つ間に処理する).
  // ミニバッファの外にフォーカスがあるときのキーは、C-g なら、問いをやめる。ほかのキーは、
  // フォーカスをミニバッファに戻す (外のウィンドウで打つことは、できない)
  const asking = question !== null
  const cancelRef = useRef(handleCancel)
  useEffect(() => {
    cancelRef.current = handleCancel
  })
  // 窓を閉じるときは, エディタに頼む (最後の窓で, 保存していないバッファがあれば, 終わってよいか聞く).
  // ミニバッファで答えを待っているときは, その問いをやめてから頼む (でないと, 答えるまで終われない)
  const askingRef = useRef(false)
  useEffect(() => {
    askingRef.current = asking
  })
  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested((event) => {
      if (exitConfirmed.current) return
      event.preventDefault()
      if (askingRef.current) cancelRef.current()
      void sendInput({ kind: 'close-window' })
    })
    return () => {
      void unlisten.then((f) => f())
    }
  }, [])

  useEffect(() => {
    if (!asking) return
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.target as Element).closest('.minibuffer, input, textarea, [role="dialog"]')) return
      event.preventDefault()
      event.stopPropagation()
      if (emacsKey(event) === 'C-g') cancelRef.current()
      else document.querySelector<HTMLInputElement>('.minibuffer-input')?.focus()
    }
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [asking])

  const minibufferState: MinibufferState = !question
    ? { mode: 'message', text: frame.message }
    : inputState
      ? { ...inputState, history: question.items ?? histories[question.history] }
      : question.state

  return (
    <div className="app">
      <UpdateNotice enabled={isMain && updateNoticeOn} />
      <div className="main">
        {treeRoot !== null && (
          <ProjectTree
            root={treeRoot}
            currentFile={selectedBuffer?.file ?? null}
            listDirectory={listDirectory}
            gitStatus={gitStatus}
            statusSignal={frame.buffers
              .filter((b) => b.modified)
              .map((b) => b.name)
              .join('\n')}
            onOpenFile={(path) => send({ kind: 'find-file', path })}
            createPath={createPath}
            renamePath={renamePath}
            deletePath={deletePath}
            focusSignal={treeFocus}
            onSetRoot={setTreeRoot}
          />
        )}
        <div className="editor-pane">
          {tabBarVisible ? (
            <TabBar
              // タブをまだ作っていなければ、選んでいるバッファの名前の、1 つだけを出す
              tabs={frame.tabs.length > 0 ? frame.tabs : [selectedBuffer?.name ?? '']}
              files={(frame.tabs.length > 0 ? frame.tabs : [selectedBuffer?.name ?? '']).map(
                (name) => frame.buffers.find((b) => b.name === name)?.file ?? null,
              )}
              current={frame.tab}
              onSelect={(number) => send({ kind: 'select-tab', number })}
              onClose={(number) => send({ kind: 'close-tab', number })}
              onMove={(from, to) => send({ kind: 'move-tab', from, to })}
              trailing={menu}
              onNew={() => send({ kind: 'command', name: 'tab-new' })}
              onOpenViewer={(name) => {
                const doc = docs.current.get(name).doc
                viewerName.current = name
                viewerDoc.current = doc
                setViewer({ name, text: doc.toString() })
              }}
              onCopyName={(path) => {
                navigator.clipboard.writeText(path).catch(() => undefined)
              }}
            />
          ) : (
            // タブの行を隠しても、メニューは使えるよう、「≡」だけの細い行を残す
            <div className="app-menu-strip">{menu}</div>
          )}
          <div className="windows">
            {frame.windows.map((w) => {
              const b = buffer(w.buffer) as BufferFrame
              const entry = entries[w.buffer]
              const active = w.id === frame.selected
              const mode = b.mode
              const line = entry.doc.lineAt(Math.min(w.point, entry.doc.length))
              return (
                <div
                  key={w.id}
                  className={`window${w.left + w.width < 100 ? ' window-left-of' : ''}`}
                  style={{
                    left: `${w.left}%`,
                    top: `${w.top}%`,
                    width: `${w.width}%`,
                    height: `${w.height}%`,
                  }}
                >
                  <WindowView
                    windowId={w.id}
                    bufferName={w.buffer}
                    entry={entry}
                    point={w.point}
                    mark={w.mark}
                    rectangle={w.rectangle}
                    active={active}
                    asking={question !== null}
                    mode={mode}
                    minorModes={b.minor_modes}
                    textScale={b.text_scale}
                    previews={b.previews}
                    truncateLines={frame.truncate_lines}
                    selectiveDisplay={frame.selective_display}
                    highlights={toHighlights(b.highlights)}
                    arrow={b.arrow}
                    lineMarks={b.line_marks}
                    lineChanges={b.line_changes}
                    tokens={stableTokens(b.name, b.tokens)}
                    onInput={(input) => {
                      // 問いの間に *Completions* の候補を押したら, 候補を入力に入れるだけにする.
                      // 核に位置を送ると, *Completions* のウィンドウが選ばれ, 答えた後のコマンドが, そのウィンドウで動くため
                      if (
                        input.kind === 'point' &&
                        b.name === COMPLETIONS_BUFFER &&
                        inputState !== null
                      ) {
                        const text = candidateAt(docs.current.get(b.name), input.pos)
                        if (text !== null) setPicked((last) => ({ text, n: (last?.n ?? 0) + 1 }))
                        return
                      }
                      send(input)
                    }}
                    handle={(handle) => {
                      if (handle) views.current.set(w.id, handle)
                      else views.current.delete(w.id)
                    }}
                  />
                  <ModeLine
                    bufferName={b.name}
                    modified={b.modified}
                    readOnly={b.read_only}
                    cursor={{ line: line.number, column: w.point - line.from + 1 }}
                    mode={mode.name}
                    info={b.mode_line_info}
                    lineNumber={b.minor_modes.includes('line-number')}
                    columnNumber={b.minor_modes.includes('column-number')}
                    bufferCount={frame.buffers.length}
                    currentBufferIndex={frame.buffers.indexOf(b) + 1}
                    active={active}
                  />
                </div>
              )
            })}
          </div>
          <Minibuffer
            state={minibufferState}
            onInputChange={(value, state) => {
              if (state.preview) void sendInput({ kind: 'minibuffer', input: value })
              setInputState({ ...state, input: value })
            }}
            onSubmit={handleSubmit}
            onCancel={handleCancel}
            onQueryKey={handleQueryKey}
            onCompletions={(items, selected) =>
              send({ kind: 'completions', items, selected, width: selectedView().bodyWidth() })
            }
            picked={picked}
          />
          {terminalIds.length > 0 && selectedBuffer !== undefined && (
            <TerminalPanel
              ids={terminalIds}
              activeId={terminals.active}
              // 新しいタブは、プロジェクトの根で開く (調べられなければ、バッファのディレクトリ)
              getCwd={() => {
                if (configuredRoot.current !== null) return Promise.resolve(configuredRoot.current)
                const directory = defaultDirectory(selectedBuffer)
                return projectRoot(directory).catch(() => directory)
              }}
              height={terminalHeight}
              visible={terminalShown}
              focusSignal={terminalFocus}
              onHeightChange={setTerminalHeight}
              onSelect={(id) => {
                setTerminals((t) => ({ ...t, active: id }))
                setTerminalFocus((n) => n + 1)
              }}
              onNew={newTerminal}
              onClose={closeTerminal}
              // C-x o: エディタへ戻る (キーは、フォーカスが無いとき、エディタに届く)
              onLeave={() => (document.activeElement as HTMLElement | null)?.blur()}
              onExit={closeTerminal}
            />
          )}
        </div>
        {viewer !== null && frame.buffers.some((b) => b.name === viewer.name) && (
          <MarkdownViewer
            title={viewer.name}
            text={viewer.text}
            file={(frame.buffers.find((b) => b.name === viewer.name) as BufferFrame).file}
            onClose={() => {
              viewerName.current = null
              viewerDoc.current = null
              setViewer(null)
            }}
          />
        )}
      </div>
      {about !== null && <AboutDialog info={about} onClose={() => setAbout(null)} />}
    </div>
  )
}

export default App
