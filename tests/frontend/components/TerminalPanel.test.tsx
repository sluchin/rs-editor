import { describe, it, expect, vi } from 'vitest'
import { fireEvent, render } from '@testing-library/react'
import TerminalPanel from '@/components/TerminalPanel'
import { startTerminalLog, stopTerminalLog } from '@/lib/terminalApi'

vi.mock('@/lib/terminalApi', () => ({
  startTerminalLog: vi.fn(),
  stopTerminalLog: vi.fn(),
}))

const views = vi.hoisted(() => ({ props: [] as Record<string, unknown>[] }))
vi.mock('@/components/TerminalView', () => ({
  default: (props: Record<string, unknown>) => {
    views.props.push(props)
    return <div data-testid={`view-${props.id}`} data-visible={String(props.visible)} />
  },
}))

function setup(props: Partial<React.ComponentProps<typeof TerminalPanel>> = {}) {
  const handlers = {
    onHeightChange: vi.fn(),
    onSelect: vi.fn(),
    onNew: vi.fn(),
    onClose: vi.fn(),
    onLeave: vi.fn(),
    onExit: vi.fn(),
  }
  const view = render(
    <TerminalPanel
      ids={[1, 3]}
      activeId={3}
      getCwd={() => Promise.resolve('/work')}
      height={240}
      visible
      focusSignal={4}
      {...handlers}
      {...props}
    />,
  )
  return { view, ...handlers }
}

describe('TerminalPanel', () => {
  it('タブごとに画面を置き、選んでいるタブだけを出し、フォーカスの頼みも選んでいるタブにだけ渡すこと', () => {
    views.props.length = 0
    const { view } = setup()
    expect(view.getAllByRole('tab').map((t) => t.textContent)).toEqual([
      'ターミナル×',
      'ターミナル×',
    ])
    expect(view.getAllByRole('tab').map((t) => t.getAttribute('aria-selected'))).toEqual([
      'false',
      'true',
    ])
    expect(view.getByTestId('view-1').dataset.visible).toBe('false')
    expect(view.getByTestId('view-3').dataset.visible).toBe('true')
    const byId = (id: number) => views.props.find((p) => p.id === id)
    expect(byId(1)?.focusSignal).toBe(0)
    expect(byId(3)?.focusSignal).toBe(4)
    expect((view.container.firstChild as HTMLElement).style.height).toBe('240px')
  })

  it('パネルを隠すと、どのタブも出さないこと', () => {
    const { view } = setup({ visible: false })
    expect((view.container.firstChild as HTMLElement).style.display).toBe('none')
    expect(view.getByTestId('view-3').dataset.visible).toBe('false')
  })

  it('タブを押すと選び、「×」で閉じ (選ぶ操作にはしない)、「+」で新しいタブを作ること', () => {
    const { view, onSelect, onClose, onNew } = setup()
    fireEvent.click(view.getAllByRole('tab')[0])
    expect(onSelect).toHaveBeenCalledWith(1)
    onSelect.mockClear()
    fireEvent.click(view.getAllByTitle('ターミナルを閉じる')[1])
    expect(onClose).toHaveBeenCalledWith(3)
    expect(onSelect).not.toHaveBeenCalled()
    fireEvent.click(view.getByTitle('新しいターミナル'))
    expect(onNew).toHaveBeenCalledOnce()
  })

  it('画面の終了と C-x o を、そのまま知らせること', () => {
    views.props.length = 0
    const { onExit, onLeave } = setup()
    ;(views.props.find((p) => p.id === 1)?.onExit as () => void)()
    expect(onExit).toHaveBeenCalledWith(1)
    ;(views.props[0].onLeave as () => void)()
    expect(onLeave).toHaveBeenCalledOnce()
  })

  it('上の縁をドラッグして、高さを変えること (下限と上限に収める)', () => {
    const { view, onHeightChange } = setup()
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

  it('タブを右クリックすると、「タブを開く」が出て、選ぶと新しいタブを作り、メニューを閉じること', () => {
    const { view, onNew } = setup()
    expect(fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })).toBe(
      false,
    )
    expect(view.getAllByRole('menuitem').map((i) => i.textContent)).toEqual([
      'タブを開く',
      'タイトルを設定',
      'ログを開始',
      'タブを閉じる',
    ])
    fireEvent.click(view.getByText('タブを開く'))
    expect(onNew).toHaveBeenCalledOnce()
    expect(view.queryByRole('menu')).toBeNull()
  })

  it('「タブを閉じる」を選ぶと、右クリックしたタブを閉じること', () => {
    const { view, onClose } = setup()
    fireEvent.contextMenu(view.getAllByRole('tab')[1], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('タブを閉じる'))
    expect(onClose).toHaveBeenCalledWith(3)
    expect(view.queryByRole('menu')).toBeNull()
  })

  it('「タブを開く」のほかに、「ログを開始」を出し、選ぶと、そのタブの記録を始めて、印を付けること', async () => {
    vi.mocked(startTerminalLog).mockResolvedValue('/data/terminal-3.log')
    const { view } = setup()
    fireEvent.contextMenu(view.getAllByRole('tab')[1], { clientX: 5, clientY: 6 })
    expect(view.getAllByRole('menuitem').map((i) => i.textContent)).toEqual([
      'タブを開く',
      'タイトルを設定',
      'ログを開始',
      'タブを閉じる',
    ])
    fireEvent.click(view.getByText('ログを開始'))
    expect(startTerminalLog).toHaveBeenCalledWith(3)
    expect((await view.findByTitle('/data/terminal-3.log')).textContent).toBe('●')
    expect(view.getAllByRole('tab')[0].textContent).toBe('ターミナル×')
  })

  it('記録中のタブでは、「ログを停止」を出し、選ぶと、記録を止めて、印を消すこと', async () => {
    vi.mocked(startTerminalLog).mockResolvedValue('/data/terminal-1.log')
    vi.mocked(stopTerminalLog).mockResolvedValue()
    const { view } = setup()
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('ログを開始'))
    await view.findByTitle('/data/terminal-1.log')
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('ログを停止'))
    expect(stopTerminalLog).toHaveBeenCalledWith(1)
    expect(view.queryByTitle('/data/terminal-1.log')).toBeNull()
  })

  it('記録を始められなくても止められなくても、印を変えず、ログに残すだけで落ちないこと', async () => {
    vi.mocked(startTerminalLog).mockRejectedValue(new Error('no'))
    const { view } = setup()
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('ログを開始'))
    await vi.waitFor(() => expect(startTerminalLog).toHaveBeenCalled())
    expect(view.container.querySelector('.terminal-tab-recording')).toBeNull()

    vi.mocked(startTerminalLog).mockResolvedValue('/data/x.log')
    vi.mocked(stopTerminalLog).mockRejectedValue(new Error('no'))
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('ログを開始'))
    await view.findByTitle('/data/x.log')
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('ログを停止'))
    await vi.waitFor(() => expect(stopTerminalLog).toHaveBeenCalled())
  })

  it('「タイトルを設定」で名前を付け、Enter で決め、空にすると「ターミナル」に戻ること', () => {
    const { view, onSelect } = setup()
    const rename = (index: number) => {
      fireEvent.contextMenu(view.getAllByRole('tab')[index], { clientX: 5, clientY: 6 })
      fireEvent.click(view.getByText('タイトルを設定'))
    }
    rename(1)
    const input = view.getByLabelText('タイトル') as HTMLInputElement
    expect(input.value).toBe('ターミナル')
    // 入力欄を押しても、タブは選ばない
    fireEvent.click(input)
    expect(onSelect).not.toHaveBeenCalled()
    fireEvent.change(input, { target: { value: '  作業  ' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(view.getAllByRole('tab').map((t) => t.textContent)).toEqual(['ターミナル×', '作業×'])
    // 付けた名前が、入力欄の初めの文字列になる. 空にして決めると、戻る
    rename(1)
    const again = view.getByLabelText('タイトル') as HTMLInputElement
    expect(again.value).toBe('作業')
    fireEvent.change(again, { target: { value: ' ' } })
    fireEvent.keyDown(again, { key: 'Enter' })
    expect(view.getAllByRole('tab').map((t) => t.textContent)).toEqual([
      'ターミナル×',
      'ターミナル×',
    ])
  })

  it('名前を変えている途中で Escape を押すと、変えずにやめ、入力欄を離れると、決めること', () => {
    const { view } = setup()
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('タイトルを設定'))
    const input = view.getByLabelText('タイトル')
    fireEvent.change(input, { target: { value: '捨てる' } })
    fireEvent.keyDown(input, { key: 'Escape' })
    expect(view.queryByLabelText('タイトル')).toBeNull()
    expect(view.getAllByRole('tab')[0].textContent).toBe('ターミナル×')
    // Escape と Enter 以外のキーは、何もしない
    fireEvent.contextMenu(view.getAllByRole('tab')[0], { clientX: 5, clientY: 6 })
    fireEvent.click(view.getByText('タイトルを設定'))
    const second = view.getByLabelText('タイトル')
    fireEvent.keyDown(second, { key: 'a' })
    expect(view.getByLabelText('タイトル')).toBe(second)
    fireEvent.change(second, { target: { value: '残す' } })
    fireEvent.blur(second)
    expect(view.getAllByRole('tab')[0].textContent).toBe('残す×')
  })
})
