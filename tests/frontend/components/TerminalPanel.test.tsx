import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { act, fireEvent, render } from '@testing-library/react'
import TerminalPanel from '@/components/TerminalPanel'

const mocks = vi.hoisted(() => {
  const terminal = {
    rows: 24,
    cols: 80,
    loadAddon: vi.fn(),
    open: vi.fn(),
    write: vi.fn(),
    dispose: vi.fn(),
    focus: vi.fn(),
    onData: vi.fn(),
    attachCustomKeyEventHandler: vi.fn(),
  }
  return {
    terminal,
    fit: vi.fn(),
    inputDispose: vi.fn(),
    api: {
      startTerminal: vi.fn(),
      writeTerminal: vi.fn(),
      resizeTerminal: vi.fn(),
      stopTerminal: vi.fn(),
      onTerminalOutput: vi.fn(),
      onTerminalExit: vi.fn(),
    },
  }
})

vi.mock('@xterm/xterm', () => ({
  Terminal: vi.fn(function () {
    return mocks.terminal
  }),
}))
vi.mock('@xterm/addon-fit', () => ({
  FitAddon: vi.fn(function () {
    return { fit: mocks.fit }
  }),
}))
vi.mock('@/lib/terminalApi', () => mocks.api)

let resizeCallback: () => void = () => undefined
const unlistenOutput = vi.fn()
const unlistenExit = vi.fn()
let outputHandler: (data: string) => void = () => undefined
let exitHandler: () => void = () => undefined

beforeEach(() => {
  vi.clearAllMocks()
  vi.stubGlobal(
    'ResizeObserver',
    vi.fn(function (callback: () => void) {
      resizeCallback = callback
      return { observe: vi.fn(), disconnect: vi.fn() }
    }),
  )
  mocks.terminal.onData.mockReturnValue({ dispose: mocks.inputDispose })
  mocks.api.startTerminal.mockResolvedValue(undefined)
  mocks.api.writeTerminal.mockResolvedValue(undefined)
  mocks.api.resizeTerminal.mockResolvedValue(undefined)
  mocks.api.stopTerminal.mockResolvedValue(undefined)
  mocks.api.onTerminalOutput.mockImplementation((_id: number, handler: (data: string) => void) => {
    outputHandler = handler
    return Promise.resolve(unlistenOutput)
  })
  mocks.api.onTerminalExit.mockImplementation((_id: number, handler: () => void) => {
    exitHandler = handler
    return Promise.resolve(unlistenExit)
  })
})

afterEach(() => vi.unstubAllGlobals())

function setup(props: Partial<React.ComponentProps<typeof TerminalPanel>> = {}) {
  const onHeightChange = vi.fn()
  const onLeave = vi.fn()
  const onExit = vi.fn()
  const view = render(
    <TerminalPanel
      id={7}
      getCwd={() => '/work'}
      height={240}
      visible
      focusSignal={0}
      onHeightChange={onHeightChange}
      onLeave={onLeave}
      onExit={onExit}
      {...props}
    />,
  )
  return { view, onHeightChange, onLeave, onExit }
}

describe('TerminalPanel', () => {
  it('端末を作って、受け取りを登録してから、今のバッファのディレクトリでシェルを起動すること', async () => {
    const { view } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalledWith(7, 24, 80, '/work'))
    expect(mocks.terminal.open).toHaveBeenCalled()
    expect(mocks.fit).toHaveBeenCalled()
    expect((view.container.firstChild as HTMLElement).style.height).toBe('240px')
  })

  it('入力をシェルへ送り、出力を端末へ書き、終了を知らせること', async () => {
    const { onExit } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    const onData = mocks.terminal.onData.mock.calls[0][0] as (data: string) => void
    onData('ls\r')
    expect(mocks.api.writeTerminal).toHaveBeenCalledWith(7, 'ls\r')
    outputHandler('hello')
    expect(mocks.terminal.write).toHaveBeenCalledWith('hello')
    exitHandler()
    expect(onExit).toHaveBeenCalledOnce()
  })

  it('キーの扱いは、C-x o でエディタへ戻り、C-x のあとの別のキーでは C-x を送ること', async () => {
    const { onLeave } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    const handler = mocks.terminal.attachCustomKeyEventHandler.mock.calls[0][0] as (
      e: KeyboardEvent,
    ) => boolean
    handler(new KeyboardEvent('keydown', { key: 'x', ctrlKey: true }))
    expect(handler(new KeyboardEvent('keydown', { key: 'o' }))).toBe(false)
    expect(onLeave).toHaveBeenCalledOnce()
    handler(new KeyboardEvent('keydown', { key: 'x', ctrlKey: true }))
    handler(new KeyboardEvent('keydown', { key: 'a' }))
    expect(mocks.api.writeTerminal).toHaveBeenCalledWith(7, '\x18')
  })

  it('入力の送信などの失敗は、ログに出すだけで、落ちないこと', async () => {
    mocks.api.writeTerminal.mockRejectedValue(new Error('x'))
    mocks.api.resizeTerminal.mockRejectedValue(new Error('x'))
    mocks.api.stopTerminal.mockRejectedValue(new Error('x'))
    const { view } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    ;(mocks.terminal.onData.mock.calls[0][0] as (d: string) => void)('a')
    ;(mocks.terminal.attachCustomKeyEventHandler.mock.calls[0][0] as (e: KeyboardEvent) => boolean)(
      new KeyboardEvent('keydown', { key: 'x', ctrlKey: true }),
    )
    ;(mocks.terminal.attachCustomKeyEventHandler.mock.calls[0][0] as (e: KeyboardEvent) => boolean)(
      new KeyboardEvent('keydown', { key: 'a' }),
    )
    resizeCallback()
    view.unmount()
    await Promise.resolve()
    expect(mocks.api.writeTerminal).toHaveBeenCalled()
  })

  it('シェルを起動できなければ、端末に理由を書くこと', async () => {
    mocks.api.startTerminal.mockRejectedValue('no shell')
    setup()
    await vi.waitFor(() =>
      expect(mocks.terminal.write).toHaveBeenCalledWith(expect.stringContaining('no shell')),
    )
  })

  it('大きさが変わったら、端末と疑似端末の大きさを合わせること', async () => {
    setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    resizeCallback()
    expect(mocks.api.resizeTerminal).toHaveBeenCalledWith(7, 24, 80)
  })

  it('隠しているときは表示せず、出したら大きさを合わせ直すこと', async () => {
    const { view } = setup({ visible: false })
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    const panel = view.container.firstChild as HTMLElement
    expect(panel.style.display).toBe('none')
    mocks.api.resizeTerminal.mockClear()
    view.rerender(
      <TerminalPanel
        id={7}
        getCwd={() => '/work'}
        height={240}
        visible
        focusSignal={0}
        onHeightChange={vi.fn()}
        onLeave={vi.fn()}
        onExit={vi.fn()}
      />,
    )
    expect(panel.style.display).toBe('flex')
    expect(mocks.api.resizeTerminal).toHaveBeenCalled()
  })

  it('フォーカスの頼みが増えたら、端末にフォーカスを移すこと', async () => {
    const { view } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    expect(mocks.terminal.focus).not.toHaveBeenCalled()
    view.rerender(
      <TerminalPanel
        id={7}
        getCwd={() => '/work'}
        height={240}
        visible
        focusSignal={1}
        onHeightChange={vi.fn()}
        onLeave={vi.fn()}
        onExit={vi.fn()}
      />,
    )
    expect(mocks.terminal.focus).toHaveBeenCalledOnce()
  })

  it('上の縁をドラッグして、高さを変えること (下限と上限に収める)', async () => {
    const { view, onHeightChange } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    const separator = view.getByRole('separator')
    fireEvent.mouseDown(separator, { clientY: 500 })
    fireEvent.mouseMove(window, { clientY: 450 })
    expect(onHeightChange).toHaveBeenLastCalledWith(290)
    fireEvent.mouseMove(window, { clientY: 900 })
    expect(onHeightChange).toHaveBeenLastCalledWith(80)
    fireEvent.mouseMove(window, { clientY: -5000 })
    expect(onHeightChange).toHaveBeenLastCalledWith(Math.floor(window.innerHeight * 0.8))
    fireEvent.mouseUp(window)
    onHeightChange.mockClear()
    fireEvent.mouseMove(window, { clientY: 400 })
    expect(onHeightChange).not.toHaveBeenCalled()
  })

  it('消えるときに、疑似端末を終了し、受け取りをやめ、端末を捨てること', async () => {
    const { view } = setup()
    await vi.waitFor(() => expect(mocks.api.startTerminal).toHaveBeenCalled())
    view.unmount()
    expect(mocks.api.stopTerminal).toHaveBeenCalledWith(7)
    expect(unlistenOutput).toHaveBeenCalled()
    expect(unlistenExit).toHaveBeenCalled()
    expect(mocks.terminal.dispose).toHaveBeenCalled()
    expect(mocks.inputDispose).toHaveBeenCalled()
  })

  it('受け取りの登録が終わる前に消えたときは、起動せず、登録を取り消すこと', async () => {
    const { view } = setup()
    view.unmount()
    await act(async () => {
      await Promise.resolve()
    })
    expect(mocks.api.startTerminal).not.toHaveBeenCalled()
    expect(unlistenOutput).toHaveBeenCalled()
    expect(unlistenExit).toHaveBeenCalled()
  })
})
