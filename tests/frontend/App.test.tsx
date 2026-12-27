import { describe, it, expect, vi, beforeEach } from 'vitest'
import { act, fireEvent, render, waitFor, within } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import App from '@/App'
import * as fileOps from '@/lib/fileOps'
import type { BufferFrame, Frame, WindowFrame } from '@/lib/session'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
/** アプリの名前とバージョンを読む関数の偽物. */
const getAppInfo = vi.hoisted(() => vi.fn())
vi.mock('@/lib/appInfo', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/appInfo')>()),
  getAppInfo,
}))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))
/** アプリの窓を閉じる関数の偽物. */
const close = vi.fn()
const minimize = vi.fn()
/** 窓を閉じるときの頼みを受ける関数の偽物. */
const onCloseRequested = vi.fn()
const windowLabel = vi.hoisted(() => ({ current: 'main' }))
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ label: windowLabel.current, close, minimize, onCloseRequested }),
}))
/** 下のターミナルに渡した引数 (最後のもの). */
const terminalProps = vi.hoisted(() => ({ current: null as null | Record<string, unknown> }))
vi.mock('@/components/TerminalPanel', () => ({
  default: (props: Record<string, unknown>) => {
    terminalProps.current = props
    return (
      <div
        data-testid="terminal"
        data-ids={(props.ids as number[]).join(',')}
        data-active={String(props.activeId)}
        data-visible={String(props.visible)}
      />
    )
  },
}))
vi.mock('@/lib/fileOps', () => ({
  getHomeDir: vi.fn(),
  gitStatus: vi.fn(async () => ({})),
  listDirectory: vi.fn(),
  projectRoot: vi.fn(),
  createPath: vi.fn(),
  renamePath: vi.fn(),
  deletePath: vi.fn(),
}))

const mocked = vi.mocked(fileOps)
const mockedInvoke = vi.mocked(invoke)
const mockedListen = vi.mocked(listen)
/** イベントを受けるのをやめる関数の偽物. */
const unlisten = vi.fn()

/**
 * 受けたイベントの関数を返します.
 *
 * @param name - イベントの名前.
 * @returns 関数.
 */
const handlerOf = (name: string) =>
  [...mockedListen.mock.calls].reverse().find(([event]) => event === name)?.[1] as (event: {
    payload: unknown
  }) => void

/**
 * ウィンドウの描く内容を作ります.
 *
 * @param fields - 変える項目.
 * @returns 描く内容.
 */
const win = (fields: Partial<WindowFrame> = {}): WindowFrame => ({
  id: 1,
  left: 0,
  top: 0,
  width: 100,
  height: 100,
  buffer: '*scratch*',
  point: 0,
  mark: null,
  rectangle: [],
  ...fields,
})

/**
 * バッファの描く内容を作ります.
 *
 * @param name - 名前.
 * @param fields - 変える項目.
 * @returns 描く内容.
 */
const buf = (name: string, fields: Partial<BufferFrame> = {}): BufferFrame => ({
  name,
  version: 0,
  text: null,
  changes: [],
  modified: false,
  read_only: false,
  file: null,
  directory: null,
  highlights: [],
  tokens: [],
  minor_modes: [],
  mode:
    name === '*scratch*'
      ? { name: 'Lisp Interaction', language: 'scheme', indent_tabs: true, tab_width: 8 }
      : { name: 'Fundamental', language: null, indent_tabs: true, tab_width: 8 },
  ...fields,
})

/**
 * 描く内容を送ります.
 *
 * @param frame - 描く内容 (省いた項目は, 1 つのウィンドウに *scratch*).
 */
const sendFrame = (frame: Partial<Frame> = {}) =>
  act(() =>
    handlerOf('frame')({
      payload: {
        windows: [win()],
        selected: 1,
        buffers: [buf('*scratch*', { text: ';; scratch' })],
        message: '',
        tabs: [],
        tab: 0,
        ...frame,
      },
    }),
  )

/** 頼みの番号. */
let nextId = 1

/**
 * エディタの頼みを送り, 返事を待ちます.
 *
 * @param op - 操作.
 * @param args - 引数.
 * @returns 返事 (値と失敗).
 */
async function request(op: string, args: unknown[] = []) {
  const id = nextId++
  act(() => handlerOf('editor-request')({ payload: { id, op, args } }))
  return reply(id)
}

/**
 * 頼みの返事を待ちます.
 *
 * @param id - 頼みの番号.
 * @returns 返事.
 */
async function reply(id: number): Promise<{ value: unknown; error: string | null }> {
  let found: { value: unknown; error: string | null } | undefined
  await vi.waitFor(() => {
    const call = mockedInvoke.mock.calls.find(
      ([cmd, arg]) => cmd === 'editor_reply' && (arg as { id: number }).id === id,
    )
    expect(call).toBeDefined()
    found = call?.[1] as { value: unknown; error: string | null }
  })
  return found as { value: unknown; error: string | null }
}

/**
 * 頼みを送ります (返事を待たない. 問いのとき).
 *
 * @param op - 操作.
 * @param args - 引数.
 * @returns 頼みの番号.
 */
function ask(op: string, args: unknown[]): number {
  const id = nextId++
  act(() => handlerOf('editor-request')({ payload: { id, op, args } }))
  return id
}

/**
 * 送った入力.
 *
 * @returns 入力.
 */
const inputs = () =>
  mockedInvoke.mock.calls
    .filter(([cmd]) => cmd === 'session_input')
    .map(([, arg]) => (arg as { input: unknown }).input)

/**
 * アプリを出して, 描く内容を受けるまで待ちます.
 *
 * @returns 出したもの.
 */
async function setup() {
  const view = render(<App />)
  await vi.waitFor(() => expect(inputs()).toContainEqual({ kind: 'redraw' }))
  sendFrame()
  return view
}

/**
 * ミニバッファの入力欄.
 *
 * @param view - 出したもの.
 * @returns 入力欄.
 */
const minibufferInput = (view: ReturnType<typeof render>) =>
  view.container.querySelector('.minibuffer input') as HTMLInputElement

beforeEach(() => {
  localStorage.clear()
  // 既定では、ツリーを出さない状態にする (初めての起動の既定は、専用の試験で確かめる)
  localStorage.setItem('rseditor.projectTree.root', '')
  // タブの行は、初めての起動では出さないが、試験の既定では出す (初めての起動の既定は、専用の試験で確かめる)
  localStorage.setItem('rseditor.tabBar.visible', 'true')
  vi.clearAllMocks()
  mockedInvoke.mockResolvedValue(undefined)
  mockedListen.mockResolvedValue(unlisten)
  onCloseRequested.mockResolvedValue(unlisten)
  mocked.getHomeDir.mockResolvedValue('/home/u')
  mocked.listDirectory.mockResolvedValue(['a.txt', 'b/'])
  mocked.projectRoot.mockResolvedValue('/proj/')
  getAppInfo.mockResolvedValue({ name: 'rseditor', version: '0.1.0' })
  close.mockResolvedValue(undefined)
})

describe('App (描く内容)', () => {
  it('描く内容を受けて, ウィンドウとモードラインとエコー領域を出すこと', async () => {
    const view = await setup()
    expect(view.container.querySelector('.cm-content')?.textContent).toBe(';; scratch')
    expect(view.container.querySelector('.mode-line')?.textContent).toContain('*scratch*')
    expect(view.container.querySelector('.mode-line')?.textContent).toContain('Lisp Interaction')
    // 変更を当てる. 2 つのウィンドウ, 2 つのバッファ, dired, エコー領域
    sendFrame({
      windows: [win({ width: 50, point: 3 }), win({ id: 2, left: 50, width: 50, buffer: 'd' })],
      selected: 2,
      buffers: [
        buf('*scratch*', { changes: [{ from: 0, to: 0, insert: 'x' }], modified: true }),
        buf('d', {
          text: '  /tmp:',
          directory: '/tmp',
          read_only: true,
          mode: { name: 'Dired by name', language: null, indent_tabs: true, tab_width: 8 },
        }),
      ],
      message: 'hello',
    })
    const lines = [...view.container.querySelectorAll('.mode-line')].map((e) => e.textContent)
    expect(lines[0]).toContain('-:**- *scratch* [1/2]')
    expect(lines[1]).toContain('Dired')
    expect(lines[1]).toContain('%%')
    expect(view.container.querySelector('.window-left-of')).not.toBeNull()
    expect(view.container.querySelector('.cm-content')?.textContent).toBe('x;; scratch')
    expect(view.container.querySelector('.minibuffer')?.textContent).toBe('hello')
  })

  it('タブの行は常に出し、タブが 1 つの間は、選んでいるバッファの名前の 1 つだけを出すこと', async () => {
    const view = await setup()
    const tabs = view.container.querySelectorAll('.tab-bar-tab')
    expect([...tabs].map((t) => t.textContent)).toEqual(['*scratch*'])
    // 1 つだけなら、閉じるボタンは出さない
    expect(view.container.querySelector('.tab-bar-close')).toBeNull()
    // 選んでいるバッファが無い (描く内容が空の) ときも、行は出す
    sendFrame({ windows: [], buffers: [] })
    expect(view.container.querySelectorAll('.tab-bar-tab')[0].textContent).toBe('')
  })

  it('タブがあれば、タブの行を出し、押すとタブを選び、× で閉じ、+ で新しいタブを作ること', async () => {
    const view = await setup()
    sendFrame({ tabs: ['one', 'two'], tab: 1 })
    const tabs = view.container.querySelectorAll('.tab-bar-tab')
    expect([...tabs].map((t) => t.textContent)).toEqual(['one', 'two'])
    fireEvent.click(tabs[0])
    expect(inputs()).toContainEqual({ kind: 'select-tab', number: 1 })
    fireEvent.click(view.container.querySelectorAll('.tab-bar-close')[1])
    expect(inputs()).toContainEqual({ kind: 'close-tab', number: 2 })
    fireEvent.click(view.container.querySelector('.tab-bar-new') as HTMLElement)
    expect(inputs()).toContainEqual({ kind: 'command', name: 'tab-new' })
  })

  it('タブの行は、サイドバーではなく、エディタの側にあること', async () => {
    const view = await setup()
    expect(view.container.querySelector('.editor-pane > .tab-bar')).not.toBeNull()
    expect(view.container.querySelector('.app > .tab-bar')).toBeNull()
    // ミニバッファも、同じく、エディタの側にある
    expect(view.container.querySelector('.editor-pane > .minibuffer')).not.toBeNull()
    expect(view.container.querySelector('.app > .minibuffer')).toBeNull()
  })

  it('タブをドラッグして動かすと、move-tab を送ること', async () => {
    const view = await setup()
    sendFrame({ tabs: ['one', 'two'], tab: 0 })
    const items = [...view.container.querySelectorAll<HTMLElement>('.tab-bar-item')]
    items.forEach((el, i) => {
      el.getBoundingClientRect = () => ({ left: i * 100, right: i * 100 + 100 }) as DOMRect
    })
    fireEvent.mouseDown(items[0], { button: 0, clientX: 10 })
    fireEvent.mouseMove(window, { clientX: 150 })
    fireEvent.mouseUp(window)
    expect(inputs()).toContainEqual({ kind: 'move-tab', from: 1, to: 2 })
  })

  it('「≡」のメニューの「新しいタブ」で tab-new を送り、「rseditor について」でダイアログを出して、閉じられること', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('新しいタブ'))
    expect(inputs()).toContainEqual({ kind: 'command', name: 'tab-new' })
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('rseditor について'))
    const dialog = await vi.waitFor(() => view.getByRole('dialog'))
    expect(dialog.textContent).toContain('0.1.0')
    fireEvent.click(view.getByText('閉じる'))
    expect(view.queryByRole('dialog')).toBeNull()
    // 名前とバージョンを読めなくても、画面は使える
    getAppInfo.mockRejectedValue(new Error('x'))
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('rseditor について'))
    await act(async () => {})
    expect(view.queryByRole('dialog')).toBeNull()
  })

  it('「≡」のメニューの「更新の通知」は、切り替えて覚えること', async () => {
    const view = await setup()
    const item = () => {
      fireEvent.click(view.getByLabelText('メニュー'))
      return view.getByText('更新の通知').closest('li') as HTMLElement
    }
    fireEvent.click(item())
    expect(localStorage.getItem('update.disabled')).toBe('true')
    const off = item()
    expect(off.getAttribute('aria-checked')).toBe('false')
    fireEvent.click(off)
    expect(localStorage.getItem('update.disabled')).toBe('false')
  })

  it('見えている行の数を知らせ, 変わらなければ知らせないこと', async () => {
    await setup()
    await vi.waitFor(() =>
      expect(inputs()).toContainEqual({ kind: 'resize', heights: [[1, expect.any(Number)]] }),
    )
    const count = inputs().length
    sendFrame({ message: 'again' })
    expect(inputs().length).toBe(count)
  })

  it('色付けは, 使える正規表現だけにし, 既定の face は下線にすること', async () => {
    const view = await setup()
    sendFrame({
      buffers: [
        buf('*scratch*', {
          highlights: [
            { regexp: 'scratch', face: 'hi-yellow', group: 0 },
            { regexp: '(;;) ', face: 'org-todo', group: 1 },
            { regexp: 'x*', face: 'hi-yellow', group: 0 },
            { regexp: '(', face: 'hi-yellow', group: 0 },
            // 大文字と小文字を区別しない指定と, `u` の印が要る文字のクラス
            { regexp: 'SCR\\p{L}+', face: 'lazy-highlight', group: 0, fold: true },
          ],
        }),
      ],
    })
    expect(view.container.querySelector('.cm-lisp-highlight')?.textContent).toBe('scratch')
    expect(view.container.querySelector('.cm-face-org-todo')?.textContent).toBe(';;')
    expect(view.container.querySelector('.cm-face-lazy-highlight')?.textContent).toBe('scratch')
  })

  it('目印を付けた行を, 核が返した位置に出すこと', async () => {
    const view = await setup()
    sendFrame({ buffers: [buf('*scratch*', { line_marks: [0, 100000] })] })
    expect(view.container.querySelectorAll('.cm-line-mark')).toHaveLength(1)
    sendFrame({ buffers: [buf('*scratch*', { line_marks: [] })] })
    expect(view.container.querySelector('.cm-line-mark')).toBeNull()
  })

  it('最後のコミットから変わった行に, 種類ごとの印を付けること', async () => {
    const view = await setup()
    sendFrame({
      buffers: [
        buf('*scratch*', {
          line_changes: [
            { from: 0, to: 0, kind: 'change' },
            // 本文より後ろの位置には付けない
            { from: 0, to: 100000, kind: 'insert' },
          ],
        }),
      ],
    })
    expect(view.container.querySelectorAll('.cm-diff-change')).toHaveLength(1)
    expect(view.container.querySelector('.cm-diff-insert')).toBeNull()
    sendFrame({ buffers: [buf('*scratch*', { line_changes: [] })] })
    expect(view.container.querySelector('.cm-diff-change')).toBeNull()
  })

  it('行の印は, 核が返した位置の行に付け, 消えたら外すこと', async () => {
    const view = await setup()
    sendFrame({ buffers: [buf('*scratch*', { arrow: 0 })] })
    expect(view.container.querySelector('.cm-overlay-arrow')).not.toBeNull()
    // 本文より後ろの位置には付けない
    sendFrame({ buffers: [buf('*scratch*', { arrow: 100000 })] })
    expect(view.container.querySelector('.cm-overlay-arrow')).toBeNull()
    sendFrame({ buffers: [buf('*scratch*', { arrow: null })] })
    expect(view.container.querySelector('.cm-overlay-arrow')).toBeNull()
  })

  it('核が返した字句を色付けし, 同じ内容なら引き直さないこと', async () => {
    const view = await setup()
    const tokens = [{ from: 0, to: 2, kind: 'comment-delimiter' }]
    sendFrame({ buffers: [buf('*scratch*', { tokens })] })
    expect(view.container.querySelector('.cm-tok-comment-delimiter')?.textContent).toBe(';;')
    // 内容が同じなら (長さも中身も), 引き直さない
    sendFrame({ buffers: [buf('*scratch*', { tokens: tokens.map((t) => ({ ...t })) })] })
    expect(view.container.querySelector('.cm-tok-comment-delimiter')?.textContent).toBe(';;')
    // 中身が違っても, 長さが同じなら, 引き直す
    sendFrame({ buffers: [buf('*scratch*', { tokens: [{ from: 3, to: 10, kind: 'string' }] })] })
    expect(view.container.querySelector('.cm-tok-comment-delimiter')).toBeNull()
    expect(view.container.querySelector('.cm-tok-string')?.textContent).toBe('scratch')
    // 長さが違えば, 引き直す
    sendFrame({ buffers: [buf('*scratch*', { tokens: [] })] })
    expect(view.container.querySelector('.cm-tok-string')).toBeNull()
  })

  it('ウィンドウの外で押したキーも, エディタに送ること', async () => {
    await setup()
    fireEvent.keyDown(document.body, { key: 'x', ctrlKey: true })
    expect(inputs()).toContainEqual({ kind: 'key', key: 'C-x' })
    // 修飾キーだけと, 入力欄の中のキーは送らない
    const count = inputs().length
    fireEvent.keyDown(document.body, { key: 'Control' })
    const field = document.createElement('input')
    document.body.appendChild(field)
    fireEvent.keyDown(field, { key: 'a' })
    field.remove()
    expect(inputs().length).toBe(count)
  })

  it('受け始める前に閉じたら, 受けるのをやめること', async () => {
    let resolve: (f: () => void) => void = () => {}
    mockedListen.mockReturnValue(new Promise((r) => (resolve = r)))
    mocked.getHomeDir.mockRejectedValue(new Error('no home'))
    const view = render(<App />)
    view.unmount()
    await act(async () => resolve(unlisten))
    expect(unlisten).toHaveBeenCalled()
    expect(inputs()).not.toContainEqual({ kind: 'redraw' })
  })
})

describe('App (問い)', () => {
  it('答えを待っている間も、タブの操作を送ること', async () => {
    const view = await setup()
    sendFrame({ tabs: ['one', 'two'], tab: 0 })
    ask('read-string', ['Name: ', ''])
    fireEvent.click(view.getAllByRole('tab')[1])
    fireEvent.click(view.getAllByTitle('タブを閉じる')[0])
    fireEvent.click(view.getByTitle('新しいタブ'))
    expect(inputs()).toContainEqual({ kind: 'select-tab', number: 2 })
    expect(inputs()).toContainEqual({ kind: 'close-tab', number: 1 })
    expect(inputs()).toContainEqual({ kind: 'command', name: 'tab-new' })
  })

  it('答えを待っている間に窓を閉じると、問いをやめてから、終わるように頼むこと', async () => {
    await setup()
    const id = ask('read-string', ['Name: ', ''])
    const onClose = onCloseRequested.mock.calls[0][0] as (event: {
      preventDefault: () => void
    }) => void
    onClose({ preventDefault: vi.fn() })
    expect(await reply(id)).toMatchObject({ error: 'Quit' })
    expect(inputs()).toContainEqual({ kind: 'close-window' })
  })

  it('答えを待つ間に、ミニバッファの外でキーを打つと、C-g なら問いをやめ、ほかのキーならミニバッファに戻すこと', async () => {
    const view = await setup()
    const id = ask('read-string', ['Name: ', ''])
    const input = minibufferInput(view)
    // ミニバッファの中のキーには、手を出さない
    expect(fireEvent.keyDown(input, { key: 'a' })).toBe(true)
    // 外 (body) のキーは、ミニバッファにフォーカスを戻す
    ;(document.activeElement as HTMLElement).blur()
    expect(fireEvent.keyDown(document.body, { key: 'a' })).toBe(false)
    expect(document.activeElement).toBe(input)
    // 外の C-g は、問いをやめる
    fireEvent.keyDown(document.body, { key: 'g', ctrlKey: true })
    expect(await reply(id)).toMatchObject({ error: 'Quit' })
    // 答えが済めば、外のキーは、普通に処理する
    expect(fireEvent.keyDown(document.body, { key: 'a' })).toBe(false)
    expect(inputs()).toContainEqual({ kind: 'key', key: 'a' })
  })

  it('タブの行は、サイドバーではなく、エディタの側にあること', async () => {
    const view = await setup()
    expect(view.container.querySelector('.editor-pane > .tab-bar')).not.toBeNull()
    expect(view.container.querySelector('.app > .tab-bar')).toBeNull()
  })

  it('タブをドラッグして動かすと、move-tab を送ること', async () => {
    const view = await setup()
    sendFrame({ tabs: ['one', 'two'], tab: 0 })
    const items = [...view.container.querySelectorAll<HTMLElement>('.tab-bar-item')]
    items.forEach((el, i) => {
      el.getBoundingClientRect = () => ({ left: i * 100, right: i * 100 + 100 }) as DOMRect
    })
    fireEvent.mouseDown(items[0], { button: 0, clientX: 10 })
    fireEvent.mouseMove(window, { clientX: 150 })
    fireEvent.mouseUp(window)
    expect(inputs()).toContainEqual({ kind: 'move-tab', from: 1, to: 2 })
  })

  it('「≡」のメニューの「新しいタブ」で tab-new を送り、「rseditor について」でダイアログを出して、閉じられること', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('新しいタブ'))
    expect(inputs()).toContainEqual({ kind: 'command', name: 'tab-new' })
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('rseditor について'))
    const dialog = await vi.waitFor(() => view.getByRole('dialog'))
    expect(dialog.textContent).toContain('0.1.0')
    fireEvent.click(view.getByText('閉じる'))
    expect(view.queryByRole('dialog')).toBeNull()
    // 名前とバージョンを読めなくても、画面は使える
    getAppInfo.mockRejectedValue(new Error('x'))
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('rseditor について'))
    await act(async () => {})
    expect(view.queryByRole('dialog')).toBeNull()
  })

  it('見えている行の数を知らせ, 変わらなければ知らせないこと', async () => {
    await setup()
    await vi.waitFor(() =>
      expect(inputs()).toContainEqual({ kind: 'resize', heights: [[1, expect.any(Number)]] }),
    )
    const count = inputs().length
    sendFrame({ message: 'again' })
    expect(inputs().length).toBe(count)
  })

  it('色付けは, 使える正規表現だけにし, 既定の face は下線にすること', async () => {
    const view = await setup()
    sendFrame({
      buffers: [
        buf('*scratch*', {
          highlights: [
            { regexp: 'scratch', face: 'hi-yellow', group: 0 },
            { regexp: '(;;) ', face: 'org-todo', group: 1 },
            { regexp: 'x*', face: 'hi-yellow', group: 0 },
            { regexp: '(', face: 'hi-yellow', group: 0 },
          ],
        }),
      ],
    })
    expect(view.container.querySelector('.cm-lisp-highlight')?.textContent).toBe('scratch')
    expect(view.container.querySelector('.cm-face-org-todo')?.textContent).toBe(';;')
  })

  it('核が返した字句を色付けし, 同じ内容なら引き直さないこと', async () => {
    const view = await setup()
    const tokens = [{ from: 0, to: 2, kind: 'comment-delimiter' }]
    sendFrame({ buffers: [buf('*scratch*', { tokens })] })
    expect(view.container.querySelector('.cm-tok-comment-delimiter')?.textContent).toBe(';;')
    // 内容が同じなら (長さも中身も), 引き直さない
    sendFrame({ buffers: [buf('*scratch*', { tokens: tokens.map((t) => ({ ...t })) })] })
    expect(view.container.querySelector('.cm-tok-comment-delimiter')?.textContent).toBe(';;')
    // 中身が違っても, 長さが同じなら, 引き直す
    sendFrame({ buffers: [buf('*scratch*', { tokens: [{ from: 3, to: 10, kind: 'string' }] })] })
    expect(view.container.querySelector('.cm-tok-comment-delimiter')).toBeNull()
    expect(view.container.querySelector('.cm-tok-string')?.textContent).toBe('scratch')
    // 長さが違えば, 引き直す
    sendFrame({ buffers: [buf('*scratch*', { tokens: [] })] })
    expect(view.container.querySelector('.cm-tok-string')).toBeNull()
  })

  it('ウィンドウの外で押したキーも, エディタに送ること', async () => {
    await setup()
    fireEvent.keyDown(document.body, { key: 'x', ctrlKey: true })
    expect(inputs()).toContainEqual({ kind: 'key', key: 'C-x' })
    // 修飾キーだけと, 入力欄の中のキーは送らない
    const count = inputs().length
    fireEvent.keyDown(document.body, { key: 'Control' })
    const field = document.createElement('input')
    document.body.appendChild(field)
    fireEvent.keyDown(field, { key: 'a' })
    field.remove()
    expect(inputs().length).toBe(count)
  })

  it('受け始める前に閉じたら, 受けるのをやめること', async () => {
    let resolve: (f: () => void) => void = () => {}
    mockedListen.mockReturnValue(new Promise((r) => (resolve = r)))
    mocked.getHomeDir.mockRejectedValue(new Error('no home'))
    const view = render(<App />)
    view.unmount()
    await act(async () => resolve(unlisten))
    expect(unlisten).toHaveBeenCalled()
    expect(inputs()).not.toContainEqual({ kind: 'redraw' })
  })
})

describe('App (問い)', () => {
  it('read-string: 入力を返し, 履歴を M-p で出し, C-g でやめること', async () => {
    const view = await setup()
    let id = ask('read-string', ['Name: ', 'init'])
    expect(view.container.querySelector('.minibuffer-prompt')?.textContent).toBe('Name: ')
    expect(minibufferInput(view).value).toBe('init')
    fireEvent.change(minibufferInput(view), { target: { value: 'typed' } })
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect(await reply(id)).toMatchObject({ value: 'typed', error: null })
    // 履歴
    id = ask('read-string', ['Name: '])
    fireEvent.keyDown(minibufferInput(view), { key: 'p', altKey: true })
    expect(minibufferInput(view).value).toBe('typed')
    fireEvent.keyDown(minibufferInput(view), { key: 'g', ctrlKey: true })
    expect(await reply(id)).toMatchObject({ value: null, error: 'Quit' })
    // M-x は, 別の履歴
    id = ask('read-string', ['M-x '])
    fireEvent.keyDown(minibufferInput(view), { key: 'p', altKey: true })
    expect(minibufferInput(view).value).toBe('')
    fireEvent.keyDown(minibufferInput(view), { key: 'Escape' })
    await reply(id)
  })

  it('read-string: 結果を見せる問いは, 入力が変わるたびに知らせること', async () => {
    const view = await setup()
    const sent = () =>
      inputs()
        .filter((input) => (input as { kind: string }).kind === 'minibuffer')
        .map((input) => (input as { input: string }).input)
    const id = ask('read-string', ['String: ', 'a', null, null, null, null, true])
    fireEvent.change(minibufferInput(view), { target: { value: 'ab' } })
    expect(sent()).toEqual(['a', 'ab'])
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect(await reply(id)).toMatchObject({ value: 'ab' })
  })

  it('read-string: M-n で核が渡した既定の値を出すこと', async () => {
    const view = await setup()
    const id = ask('read-string', ['Name: ', '', 'minibuffer', ['dflt', 1]])
    fireEvent.keyDown(minibufferInput(view), { key: 'n', altKey: true })
    expect(minibufferInput(view).value).toBe('dflt')
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect(await reply(id)).toMatchObject({ value: 'dflt', error: null })
  })

  it('read-string: 核が渡した履歴を, 始めの位置からたどり, 加えないこと', async () => {
    const view = await setup()
    let id = ask('read-string', ['I-search: ', 'foo', ['isearch-ring', 1], [], ['foo', 'bar'], 1])
    expect(minibufferInput(view).value).toBe('foo')
    fireEvent.keyDown(minibufferInput(view), { key: 'p', altKey: true })
    expect(minibufferInput(view).value).toBe('bar')
    fireEvent.keyDown(minibufferInput(view), { key: 'n', altKey: true })
    fireEvent.keyDown(minibufferInput(view), { key: 'n', altKey: true })
    expect(minibufferInput(view).value).toBe('foo')
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect(await reply(id)).toMatchObject({ value: 'foo', error: null })
    // 名前の履歴には加えない. 始めの位置は, 履歴の数までにする
    id = ask('read-string', ['Name: ', '', 'minibuffer', [], null, 5])
    fireEvent.keyDown(minibufferInput(view), { key: 'p', altKey: true })
    expect(minibufferInput(view).value).toBe('')
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    await reply(id)
  })

  it('read-file-name: 既定のディレクトリから始め, ~ を展開して補完すること', async () => {
    const view = await setup()
    await vi.waitFor(() => expect(mocked.getHomeDir).toHaveBeenCalled())
    let id = ask('read-file-name', ['Find file: ', ''])
    expect(minibufferInput(view).value).toBe('/home/u/')
    fireEvent.change(minibufferInput(view), { target: { value: '~/a' } })
    await act(async () => {
      fireEvent.keyDown(minibufferInput(view), { key: 'Tab' })
    })
    expect(mocked.listDirectory).toHaveBeenCalledWith('/home/u/')
    expect(minibufferInput(view).value).toBe('~/a.txt')
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect((await reply(id)).value).toBe('~/a.txt')
    // ファイルのバッファは, そのディレクトリ. dired はそのディレクトリ. 渡した始めの入力は, そのまま
    sendFrame({ buffers: [buf('*scratch*', { file: '/w/x.scm' })] })
    id = ask('read-file-name', ['Find file: '])
    expect(minibufferInput(view).value).toBe('/w/')
    fireEvent.keyDown(minibufferInput(view), { key: 'Escape' })
    await reply(id)
    sendFrame({ buffers: [buf('*scratch*', { directory: '/d' })] })
    id = ask('read-file-name', ['Find file: ', ''])
    expect(minibufferInput(view).value).toBe('/d/')
    fireEvent.keyDown(minibufferInput(view), { key: 'Escape' })
    await reply(id)
    sendFrame({ buffers: [buf('*scratch*', { directory: '/d/' })] })
    id = ask('read-file-name', ['Find file: ', '/given/'])
    expect(minibufferInput(view).value).toBe('/given/')
    fireEvent.change(minibufferInput(view), { target: { value: '/abs/' } })
    await act(async () => {
      fireEvent.keyDown(minibufferInput(view), { key: 'Tab' })
    })
    expect(mocked.listDirectory).toHaveBeenLastCalledWith('/abs/')
    fireEvent.keyDown(minibufferInput(view), { key: 'Escape' })
    await reply(id)
  })

  it('ホームディレクトリが / で終わっていれば, そのまま使うこと', async () => {
    mocked.getHomeDir.mockResolvedValue('/')
    const view = await setup()
    await vi.waitFor(() => expect(mocked.getHomeDir).toHaveBeenCalled())
    const id = ask('read-file-name', ['Find file: ', ''])
    expect(minibufferInput(view).value).toBe('/')
    fireEvent.keyDown(minibufferInput(view), { key: 'Escape' })
    await reply(id)
  })

  it('Tab の候補を *Completions* に出させ、そのウィンドウで押した候補を入力に入れること', async () => {
    const view = await setup()
    const id = ask('completing-read', ['M-x ', ['kill-line', 'kill-word'], 'kill'])
    await act(async () => {
      fireEvent.keyDown(minibufferInput(view), { key: 'Tab' })
    })
    expect(inputs()).toContainEqual({
      kind: 'completions',
      items: ['kill-line', 'kill-word'],
      selected: null,
      width: expect.any(Number),
    })
    const text =
      'Click or type M-RET\nType M-<down>\n\n2 possible completions:\nkill-line\nkill-word\n'
    sendFrame({
      windows: [
        win(),
        win({ id: 2, buffer: '*Completions*', point: text.indexOf('kill-word') + 2 }),
      ],
      buffers: [buf('*scratch*', { text: ';; scratch' }), buf('*Completions*', { text })],
    })
    const contents = view.container.querySelectorAll('.cm-content')
    // 説明の行と、ほかのウィンドウを押しても、入力は変わらない
    fireEvent.mouseUp(contents[0])
    expect(minibufferInput(view).value).toBe('kill-')
    sendFrame({
      windows: [win(), win({ id: 2, buffer: '*Completions*', point: 3 })],
      buffers: [buf('*scratch*', { text: ';; scratch' }), buf('*Completions*', { text })],
    })
    fireEvent.mouseUp(view.container.querySelectorAll('.cm-content')[1])
    expect(minibufferInput(view).value).toBe('kill-')
    // 候補の行を押すと、入力に入れる
    sendFrame({
      windows: [
        win(),
        win({ id: 2, buffer: '*Completions*', point: text.indexOf('kill-word') + 2 }),
      ],
      buffers: [buf('*scratch*', { text: ';; scratch' }), buf('*Completions*', { text })],
    })
    const points = () => inputs().filter((i) => (i as { kind: string }).kind === 'point').length
    const before = points()
    fireEvent.mouseUp(view.container.querySelectorAll('.cm-content')[1])
    expect(minibufferInput(view).value).toBe('kill-word')
    // 問いの間は、*Completions* のウィンドウを選ばない (位置を送らない)
    expect(points()).toBe(before)
    fireEvent.keyDown(minibufferInput(view), { key: 'Escape' })
    await reply(id)
    // 問いが済んだあとは、*Completions* を押しても、何も起きない
    fireEvent.mouseUp(view.container.querySelectorAll('.cm-content')[1])
  })

  it('completing-read と read-key に答えること', async () => {
    const view = await setup()
    let id = ask('completing-read', ['Switch to buffer: ', ['*scratch*', 'other'], ''])
    fireEvent.change(minibufferInput(view), { target: { value: 'ot' } })
    fireEvent.keyDown(minibufferInput(view), { key: 'Tab' })
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect((await reply(id)).value).toBe('other')
    id = ask('completing-read', ['M-x ', ['forward-char']])
    fireEvent.keyDown(minibufferInput(view), { key: 'Enter' })
    expect((await reply(id)).value).toBe('')
    id = ask('read-key', ['Key: '])
    expect(view.container.querySelector('.minibuffer-prompt')?.textContent).toBe('Key: ')
    fireEvent.keyDown(minibufferInput(view), { key: 'g', ctrlKey: true })
    expect((await reply(id)).value).toBe('C-g')
    id = ask('read-key', [])
    fireEvent.keyDown(minibufferInput(view), { key: 'y' })
    expect((await reply(id)).value).toBe('y')
  })
})

describe('App (画面だけの操作)', () => {
  it('スクロール, 隠すこと, 一番上の行に答えること', async () => {
    await setup()
    expect((await request('window-top-line', [1])).value).toBe(0)
    expect((await request('window-top-line', [9])).value).toBe(0)
    expect((await request('recenter')).error).toBeNull()
    expect((await request('recenter', [2])).error).toBeNull()
    // 位置は 1 から, 文字で数える
    expect((await request('outline-flag-region', [3, 6, true])).error).toBeNull()
    expect((await request('outline-invisible-p', [4])).value).toBe(true)
    expect((await request('outline-flag-region', [6, 3, false])).error).toBeNull()
    expect((await request('outline-invisible-p', [4])).value).toBe(false)
    expect((await request('outline-invisible-p', [99])).value).toBe(false)
    expect((await request('outline-invisible-p', [0])).value).toBe(false)
    // ウィンドウが無ければ, 失敗
    sendFrame({ windows: [] })
    expect((await request('recenter')).error).toBe('No window is selected')
  })

  it('色とフォントを変え, 読めなければ失敗すること', async () => {
    await setup()
    const root = document.documentElement
    expect((await request('set-background-color', ['black'])).error).toBeNull()
    expect(root.style.getPropertyValue('--background')).toBe('black')
    expect((await request('set-foreground-color', ['white'])).error).toBeNull()
    expect(root.style.getPropertyValue('--foreground')).toBe('white')
    expect((await request('set-font', ['Mono', 12])).error).toBeNull()
    expect(root.style.getPropertyValue('--font-size')).toBe('12pt')
    expect((await request('set-font', [null, null])).error).toBeNull()
    expect((await request('set-background-color', ['nocolor'])).error).toContain('Undefined')
    expect((await request('no-such-op')).error).toBe('Unknown editor operation: no-such-op')
  })

  it('クリップボードに書き, 読み, 使えなければ nil を返すこと', async () => {
    await setup()
    const clipboard = {
      writeText: vi.fn().mockResolvedValue(undefined),
      readText: vi.fn().mockResolvedValue('pasted'),
    }
    Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true })
    expect(await request('gui-set-selection', ['copied'])).toMatchObject({
      value: null,
      error: null,
    })
    expect(clipboard.writeText).toHaveBeenCalledWith('copied')
    expect(await request('gui-selection-value')).toMatchObject({ value: 'pasted', error: null })
    clipboard.writeText.mockRejectedValue(new Error('denied'))
    clipboard.readText.mockRejectedValue(new Error('denied'))
    expect(await request('gui-set-selection', ['x'])).toMatchObject({ value: null, error: null })
    expect(await request('gui-selection-value')).toMatchObject({ value: null, error: null })
    Object.defineProperty(navigator, 'clipboard', { value: undefined, configurable: true })
  })

  it('初めての起動では、ツリーもタブの行も出さず、「≡」だけの行を出すこと', async () => {
    localStorage.clear()
    const view = await setup()
    await act(async () => {})
    expect(mocked.projectRoot).not.toHaveBeenCalled()
    expect(view.container.querySelector('.project-tree')).toBeNull()
    expect(view.container.querySelector('.tab-bar')).toBeNull()
    expect(view.container.querySelector('.app-menu-strip')).not.toBeNull()
    expect(view.queryByTestId('terminal')).toBeNull()
  })

  it('メニューのチェックは、project-tree のコマンドを送り、ツリーを出すと、チェックが付くこと', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('プロジェクトツリー表示'))
    expect(inputs()).toContainEqual({ kind: 'command', name: 'project-tree' })
    // コマンドは、核が toggle-project-tree の頼みにする
    expect((await request('toggle-project-tree', ['toggle', ''])).error).toBeNull()
    await vi.waitFor(() => expect(view.container.querySelector('.project-tree')).not.toBeNull())
    expect(localStorage.getItem('rseditor.projectTree.root')).toBe('/proj')
    fireEvent.click(view.getByLabelText('メニュー'))
    expect(view.getAllByRole('menuitemcheckbox')[0].getAttribute('aria-checked')).toBe('true')
    // 隠すのは、核に頼まず、すぐに行う
    const before = inputs().length
    fireEvent.click(view.getAllByRole('menuitemcheckbox')[0])
    expect(view.container.querySelector('.project-tree')).toBeNull()
    expect(inputs().length).toBe(before)
    expect(localStorage.getItem('rseditor.projectTree.root')).toBe('')
  })

  it('設定の根 (project-tree-default-root) があれば、プロジェクトの根を調べずに、それを根にすること', async () => {
    const view = await setup()
    expect((await request('toggle-project-tree', ['toggle', '/cfg/root/'])).error).toBeNull()
    await vi.waitFor(() =>
      expect(
        (view.container.querySelector('.project-tree-title') as HTMLElement | null)?.title,
      ).toBe('/cfg/root'),
    )
    expect(mocked.projectRoot).not.toHaveBeenCalled()
    // フォーカスを移すときも、同じ
    expect((await request('toggle-project-tree', ['focus', '/cfg/root/'])).error).toBeNull()
    // 保存していないバッファが変わったら、git の状態を読み直す
    const count = mocked.gitStatus.mock.calls.length
    sendFrame({ buffers: [buf('*scratch*', { modified: true })] })
    await vi.waitFor(() => expect(mocked.gitStatus.mock.calls.length).toBeGreaterThan(count))
  })

  it('設定の根が空なら、バッファのプロジェクトの根を使うこと', async () => {
    const view = await setup()
    expect((await request('toggle-project-tree', ['focus', ''])).error).toBeNull()
    await vi.waitFor(() =>
      expect(
        (view.container.querySelector('.project-tree-title') as HTMLElement | null)?.title,
      ).toBe('/proj'),
    )
    expect(mocked.projectRoot).toHaveBeenCalledWith('/home/u/')
  })

  it('ツリーのディレクトリを右クリックしてプロジェクトルートに設定すると、その根でツリーを出し直し、覚えること', async () => {
    mocked.listDirectory.mockResolvedValue(['sub/', 'a.txt'])
    const view = await setup()
    expect((await request('toggle-project-tree', ['toggle', '/work'])).error).toBeNull()
    await vi.waitFor(() => expect(view.getByText('sub')).toBeTruthy())
    fireEvent.contextMenu(view.getByText('sub'))
    fireEvent.click(view.getByText('プロジェクトルートに設定'))
    await vi.waitFor(() =>
      expect(
        (view.container.querySelector('.project-tree-title') as HTMLElement | null)?.title,
      ).toBe('/work/sub'),
    )
    expect(localStorage.getItem('rseditor.projectTree.root')).toBe('/work/sub')
  })

  it('toggle という名前のディレクトリも、根にできること (モードと取り違えない)', async () => {
    const view = await setup()
    expect((await request('toggle-project-tree', ['set', 'toggle'])).error).toBeNull()
    await vi.waitFor(() =>
      expect(
        (view.container.querySelector('.project-tree-title') as HTMLElement | null)?.title,
      ).toBe('toggle'),
    )
  })

  it('タブを右クリックして、ファイルのパスをコピーできること (ファイルの無いバッファには出さない)。失敗しても落ちないこと', async () => {
    const clipboard = { writeText: vi.fn().mockResolvedValue(undefined), readText: vi.fn() }
    Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true })
    const view = await setup()
    sendFrame({
      tabs: ['one.txt', 'two.txt', '*scratch*'],
      tab: 0,
      buffers: [
        buf('one.txt', { file: '/w/one.txt' }),
        buf('two.txt', { file: '/w/two.txt' }),
        buf('*scratch*'),
      ],
    })
    fireEvent.contextMenu(view.getAllByRole('tab')[1])
    fireEvent.click(view.getByText('フルパスをコピー'))
    expect(clipboard.writeText).toHaveBeenCalledWith('/w/two.txt')
    fireEvent.contextMenu(view.getAllByRole('tab')[1])
    fireEvent.click(view.getByText('ファイル名をコピー'))
    expect(clipboard.writeText).toHaveBeenLastCalledWith('two.txt')
    fireEvent.contextMenu(view.getAllByRole('tab')[2])
    expect(view.queryByText('ファイル名をコピー')).toBeNull()
    expect(view.queryByText('フルパスをコピー')).toBeNull()
    fireEvent.mouseDown(document.body)
    clipboard.writeText.mockRejectedValue(new Error('denied'))
    fireEvent.contextMenu(view.getAllByRole('tab')[0])
    fireEvent.click(view.getByText('ファイル名をコピー'))
    await act(async () => {})
    expect(clipboard.writeText).toHaveBeenCalledTimes(3)
  })

  it('Markdown のタブを右クリックしてビューアを開き、本文の変更に合わせて更新し、閉じられること', async () => {
    const view = await setup()
    const md = (text: string, extra: Partial<Frame> = {}) =>
      sendFrame({
        tabs: ['a.md'],
        tab: 0,
        windows: [win({ buffer: 'a.md' })],
        buffers: [buf('a.md', { file: '/w/a.md', text })],
        ...extra,
      })
    await md('# First')
    expect(view.queryByLabelText('文書のビューア')).toBeNull()
    fireEvent.contextMenu(view.getByRole('tab'))
    fireEvent.click(view.getByText('ビューアを開く'))
    const viewer = view.getByLabelText('文書のビューア')
    expect(within(viewer).getByRole('heading', { name: 'First' })).toBeTruthy()
    await md('# Second')
    await waitFor(() =>
      expect(within(viewer).getByRole('heading', { name: 'Second' })).toBeTruthy(),
    )
    // 本文が変わらない frame では、渡し直さない
    await sendFrame({
      tabs: ['a.md'],
      tab: 0,
      windows: [win({ buffer: 'a.md' })],
      buffers: [buf('a.md', { file: '/w/a.md' })],
    })
    expect(within(viewer).getByRole('heading', { name: 'Second' })).toBeTruthy()
    // 見ているバッファが無くなったら、出さない
    await sendFrame()
    expect(view.queryByLabelText('文書のビューア')).toBeNull()
    await md('# Third')
    fireEvent.click(view.getByTitle('ビューアを閉じる'))
    expect(view.queryByLabelText('文書のビューア')).toBeNull()
    await md('# Fourth')
    expect(view.queryByLabelText('文書のビューア')).toBeNull()
  })

  it('メニューのチェックで、タブの行を隠し、「≡」だけの行を残し、覚えること', async () => {
    const view = await setup()
    expect(view.container.querySelector('.tab-bar')).not.toBeNull()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('タブ表示'))
    expect(view.container.querySelector('.tab-bar')).toBeNull()
    expect(view.container.querySelector('.app-menu-strip')).not.toBeNull()
    expect(localStorage.getItem('rseditor.tabBar.visible')).toBe('false')
    // 隠していても、メニューから戻せる
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('タブ表示'))
    expect(view.container.querySelector('.tab-bar')).not.toBeNull()
    expect(localStorage.getItem('rseditor.tabBar.visible')).toBe('true')
  })

  it('タブの行を隠していたことを、次の起動で保つこと', async () => {
    localStorage.setItem('rseditor.tabBar.visible', 'false')
    const view = await setup()
    expect(view.container.querySelector('.tab-bar')).toBeNull()
    expect(view.container.querySelector('.app-menu-strip')).not.toBeNull()
  })

  it('メニューのチェックで、下のターミナルを出し、隠しても動かしたままにし、覚えること', async () => {
    const view = await setup()
    expect(view.queryByTestId('terminal')).toBeNull()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    expect(view.getByTestId('terminal').dataset.visible).toBe('true')
    expect(terminalProps.current?.focusSignal).toBe(1)
    // シェルは、プロジェクトの根で始める (調べられなければ、バッファのディレクトリ)
    const getCwd = terminalProps.current?.getCwd as () => Promise<string>
    await expect(getCwd()).resolves.toBe('/proj/')
    expect(mocked.projectRoot).toHaveBeenCalledWith('/home/u/')
    mocked.projectRoot.mockRejectedValue(new Error('x'))
    await expect(getCwd()).resolves.toBe('/home/u/')
    // 設定 (project-default-root) で根を決めていれば、調べずに、それで始める
    mocked.projectRoot.mockClear()
    expect((await request('project-root', ['/cfg/work'])).error).toBeNull()
    await expect(getCwd()).resolves.toBe('/cfg/work')
    expect(mocked.projectRoot).not.toHaveBeenCalled()
    expect(localStorage.getItem('rseditor.terminal.visible')).toBe('true')
    // ターミナルは、エディタのウィンドウとミニバッファの下にある
    const pane = view.container.querySelector('.editor-pane') as HTMLElement
    const order = [...pane.children].map((c) => c.getAttribute('data-testid') ?? c.className)
    expect(order.indexOf('terminal')).toBeGreaterThan(order.indexOf('windows'))
    expect(order.indexOf('terminal')).toBeGreaterThan(order.indexOf('minibuffer'))
    expect(order.indexOf('minibuffer')).toBeGreaterThan(order.indexOf('windows'))
    // 隠しても、作ったままにする (シェルを止めない)
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getAllByRole('menuitemcheckbox')[2])
    expect(view.getByTestId('terminal').dataset.visible).toBe('false')
    expect(localStorage.getItem('rseditor.terminal.visible')).toBe('false')
    // 出し直すと、同じものを出す
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getAllByRole('menuitemcheckbox')[2])
    expect(view.getByTestId('terminal').dataset.ids).toBe('1')
    expect(terminalProps.current?.focusSignal).toBe(2)
  })

  it('ターミナルのシェルが終わったら、片付けて、次に出すときは、作り直すこと', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    act(() => (terminalProps.current?.onExit as (id: number) => void)(1))
    expect(view.queryByTestId('terminal')).toBeNull()
    expect(localStorage.getItem('rseditor.terminal.visible')).toBe('false')
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    expect(view.getByTestId('terminal').dataset.ids).toBe('2')
  })

  it('ターミナルをタブにして、増やし、選び、閉じること (隣を選び、無くなればパネルを隠す)', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    const props = () => terminalProps.current as Record<string, (id?: number) => void>
    const terminal = () => view.getByTestId('terminal').dataset
    act(() => props().onNew())
    expect([terminal().ids, terminal().active]).toEqual(['1,2', '2'])
    act(() => props().onNew())
    expect([terminal().ids, terminal().active]).toEqual(['1,2,3', '3'])
    act(() => props().onSelect(1))
    expect(terminal().active).toBe('1')
    // 選んでいないタブを閉じても、選んだままにする
    act(() => props().onClose(2))
    expect([terminal().ids, terminal().active]).toEqual(['1,3', '1'])
    // 選んでいるタブを閉じると、隣を選ぶ
    act(() => props().onClose(1))
    expect([terminal().ids, terminal().active]).toEqual(['3', '3'])
    // 最後の 1 つを閉じると、パネルを隠す
    act(() => props().onClose(3))
    expect(view.queryByTestId('terminal')).toBeNull()
    expect(localStorage.getItem('rseditor.terminal.visible')).toBe('false')
    // 閉じた番号は、使い回さない
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    expect(terminal().ids).toBe('4')
  })

  it('続けて閉じても、最新の一覧から閉じること (シェルが同時に終わるとき)', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    const props = () => terminalProps.current as Record<string, (id?: number) => void>
    act(() => props().onNew())
    act(() => props().onNew())
    // 1 回の描画の中で、2 つ閉じる
    act(() => {
      const { onClose } = props()
      onClose(2)
      onClose(3)
    })
    expect(view.getByTestId('terminal').dataset.ids).toBe('1')
    expect(view.getByTestId('terminal').dataset.active).toBe('1')
  })

  it('一番右の、選んでいるタブを閉じたら、左隣を選ぶこと', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    const props = () => terminalProps.current as Record<string, (id?: number) => void>
    act(() => props().onNew())
    act(() => props().onClose(2))
    expect(view.getByTestId('terminal').dataset.active).toBe('1')
  })

  it('ターミナルの高さをドラッグで変えると、覚えること。C-x o で、フォーカスをエディタへ戻すこと', async () => {
    const view = await setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('ターミナル表示'))
    act(() => (terminalProps.current?.onHeightChange as (h: number) => void)(310))
    expect(terminalProps.current?.height).toBe(310)
    expect(localStorage.getItem('rseditor.terminal.height')).toBe('310')
    const field = document.createElement('input')
    document.body.appendChild(field)
    field.focus()
    expect(document.activeElement).toBe(field)
    act(() => (terminalProps.current?.onLeave as () => void)())
    expect(document.activeElement).toBe(document.body)
    field.remove()
  })

  it('前にターミナルを出していたら、起動のときに出し、前の高さにすること', async () => {
    localStorage.setItem('rseditor.terminal.visible', 'true')
    localStorage.setItem('rseditor.terminal.height', '333')
    const view = await setup()
    expect(view.getByTestId('terminal').dataset.visible).toBe('true')
    expect(terminalProps.current?.height).toBe(333)
  })

  it('ツリーを出していたことと、消したことを、次の起動で保つこと', async () => {
    // 消した (空の印): 出さない
    localStorage.setItem('rseditor.projectTree.root', '')
    let view = await setup()
    expect(view.container.querySelector('.project-tree')).toBeNull()
    expect(mocked.projectRoot).not.toHaveBeenCalled()
    view.unmount()
    // 出していた: 同じ根で出す
    localStorage.setItem('rseditor.projectTree.root', '/old')
    view = await setup()
    expect(view.container.querySelector('.project-tree-title')?.textContent).toBe('OLD')
    expect(mocked.projectRoot).not.toHaveBeenCalled()
  })

  it('サイドバーのツリーを出し, ファイルを選ぶと開き, もう一度で消すこと', async () => {
    mocked.listDirectory.mockResolvedValue(['a.txt'])
    const view = await setup()
    expect((await request('toggle-project-tree')).error).toBeNull()
    expect(mocked.projectRoot).toHaveBeenCalledWith('/home/u/')
    const file = await vi.waitFor(() => {
      const found = [...view.container.querySelectorAll('.project-tree-item')].find(
        (e) => e.textContent === 'a.txt',
      )
      expect(found).toBeDefined()
      return found as HTMLElement
    })
    fireEvent.click(file)
    expect(inputs()).toContainEqual({ kind: 'find-file', path: '/proj/a.txt' })
    await request('toggle-project-tree')
    expect(view.container.querySelector('.project-tree')).toBeNull()
    // 'focus なら, 出していなければ出して, フォーカスを移す
    expect((await request('toggle-project-tree', ['focus'])).error).toBeNull()
    const tree = view.container.querySelector('.project-tree') as HTMLElement
    await vi.waitFor(() => expect(document.activeElement).toBe(tree))
    tree.blur()
    // 出していれば, 消さずにフォーカスだけ移す
    await request('toggle-project-tree', ['focus'])
    await vi.waitFor(() => expect(document.activeElement).toBe(tree))
    await request('toggle-project-tree')
    expect(view.container.querySelector('.project-tree')).toBeNull()
    // 根が / なら, そのまま
    mocked.projectRoot.mockResolvedValue('/')
    await request('toggle-project-tree')
    expect(view.container.querySelector('.project-tree-title')?.textContent).toBe('/')
    // ディレクトリを渡すと, それを根にする (後ろの / は取る. / だけなら /)
    await request('toggle-project-tree', ['set', '/work/x/'])
    expect(view.container.querySelector('.project-tree-title')?.textContent).toBe('X')
    expect(localStorage.getItem('rseditor.projectTree.root')).toBe('/work/x')
    await request('toggle-project-tree', ['set', '/'])
    expect(localStorage.getItem('rseditor.projectTree.root')).toBe('/')
    // 消すと, 覚えているのも消える
    await request('toggle-project-tree')
    expect(localStorage.getItem('rseditor.projectTree.root')).toBe('')
  })

  it('前に出していたツリーを, 起動のときに出すこと', async () => {
    localStorage.setItem('rseditor.projectTree.root', '/proj')
    const view = await setup()
    expect(view.container.querySelector('.project-tree')).not.toBeNull()
  })

  it('2 つ目からのフレームのウィンドウには, ツリーとターミナルを出さず, 選んだことを知らせること', async () => {
    windowLabel.current = 'frame-F2'
    localStorage.setItem('rseditor.projectTree.root', '/p')
    try {
      const view = await setup()
      expect(view.container.querySelector('.project-tree')).toBeNull()
      fireEvent.click(view.getByLabelText('メニュー'))
      expect(view.queryByText('ターミナル表示')).toBeNull()
      expect(view.queryByText('プロジェクトツリー表示')).toBeNull()
      expect(view.queryByText('更新の通知')).toBeNull()
      expect(view.getByText('タブ表示')).not.toBeNull()
      fireEvent.focus(window)
      expect(inputs()).toContainEqual({ kind: 'focus' })
    } finally {
      windowLabel.current = 'main'
    }
  })

  it('窓を閉じるときはエディタに聞き, kill-emacs で閉じること', async () => {
    await setup()
    const onClose = onCloseRequested.mock.calls[0][0] as (event: {
      preventDefault: () => void
    }) => void
    const event = { preventDefault: vi.fn() }
    onClose(event)
    expect(event.preventDefault).toHaveBeenCalled()
    expect(inputs()).toContainEqual({ kind: 'close-window' })
    expect((await request('kill-emacs')).error).toBeNull()
    expect(close).toHaveBeenCalled()
    // 全ての文字の大きさは, CSS の変数で変える
    expect((await request('frame--set-text-scale', [2])).error).toBeNull()
    expect(document.documentElement.style.getPropertyValue('--global-text-scale')).toBe('1.1')
    // C-z は, 窓を最小化する
    minimize.mockResolvedValue(undefined)
    expect((await request('frame--suspend')).error).toBeNull()
    expect(minimize).toHaveBeenCalled()
    // 終わってよいと答えた後は, そのまま閉じる
    const after = { preventDefault: vi.fn() }
    onClose(after)
    expect(after.preventDefault).not.toHaveBeenCalled()
  })
})
