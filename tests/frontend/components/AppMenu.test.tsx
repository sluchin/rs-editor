import { describe, it, expect, vi } from 'vitest'
import { fireEvent, render } from '@testing-library/react'
import AppMenu from '@/components/AppMenu'

function setup(treeShown = false, tabBarShown = true, terminalShown = false) {
  const onNewTab = vi.fn()
  const onAbout = vi.fn()
  const onToggleTree = vi.fn()
  const onToggleTabBar = vi.fn()
  const onToggleTerminal = vi.fn()
  const onToggleUpdateNotice = vi.fn()
  const onCheckForUpdates = vi.fn()
  const view = render(
    <AppMenu
      panels
      onNewTab={onNewTab}
      onAbout={onAbout}
      treeShown={treeShown}
      onToggleTree={onToggleTree}
      tabBarShown={tabBarShown}
      onToggleTabBar={onToggleTabBar}
      terminalShown={terminalShown}
      onToggleTerminal={onToggleTerminal}
      updateNoticeOn
      onToggleUpdateNotice={onToggleUpdateNotice}
      onCheckForUpdates={onCheckForUpdates}
    />,
  )
  return {
    view,
    onNewTab,
    onAbout,
    onToggleTree,
    onToggleTabBar,
    onToggleTerminal,
    onToggleUpdateNotice,
    onCheckForUpdates,
  }
}

describe('AppMenu', () => {
  it('「≡」を押すと、新しいタブ、更新を確認、「rseditor について」のメニューが開くこと', () => {
    const { view } = setup()
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(view.getByLabelText('メニュー'))
    expect(view.getAllByRole('menuitem').map((i) => i.textContent)).toEqual([
      '新しいタブ',
      '更新を確認',
      'rseditor について',
    ])
    expect(view.getByLabelText('メニュー').getAttribute('aria-expanded')).toBe('true')
  })

  it('タブ表示が off のとき、「新しいタブ」は出ないこと', () => {
    const { view } = setup(false, false)
    fireEvent.click(view.getByLabelText('メニュー'))
    expect(view.queryByText('新しいタブ')).toBeNull()
  })

  it('項目を選ぶと、その処理を呼んで、閉じること', () => {
    const { view, onNewTab, onAbout } = setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('新しいタブ'))
    expect(onNewTab).toHaveBeenCalledOnce()
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('rseditor について'))
    expect(onAbout).toHaveBeenCalledOnce()
  })

  it('もう一度「≡」を押すか、外を押すか、Esc を押すと、閉じること。メニューの中は、閉じないこと', () => {
    const { view } = setup()
    const button = view.getByLabelText('メニュー')
    fireEvent.click(button)
    fireEvent.click(button)
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(button)
    fireEvent.mouseDown(view.getByRole('menu'))
    fireEvent.mouseDown(button)
    expect(view.queryByRole('menu')).not.toBeNull()
    fireEvent.mouseDown(document.body)
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(button)
    fireEvent.keyDown(window, { key: 'a' })
    expect(view.queryByRole('menu')).not.toBeNull()
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(view.queryByRole('menu')).toBeNull()
  })

  it('ツリーとタブの行の表示を、チェックで出し、選ぶと切り替えを呼んで、閉じること', () => {
    const { view, onToggleTree, onToggleTabBar } = setup(false, true)
    fireEvent.click(view.getByLabelText('メニュー'))
    const [tree, tabs] = view.getAllByRole('menuitemcheckbox')
    expect(tree.textContent).toBe('プロジェクトツリー表示')
    expect(tree.getAttribute('aria-checked')).toBe('false')
    expect(tabs.textContent).toBe('✓タブ表示')
    expect(tabs.getAttribute('aria-checked')).toBe('true')
    fireEvent.click(tree)
    expect(onToggleTree).toHaveBeenCalledOnce()
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getAllByRole('menuitemcheckbox')[1])
    expect(onToggleTabBar).toHaveBeenCalledOnce()
  })

  it('ツリーを出しているときは、ツリーにチェックが付くこと', () => {
    const { view } = setup(true, false)
    fireEvent.click(view.getByLabelText('メニュー'))
    const [tree, tabs] = view.getAllByRole('menuitemcheckbox')
    expect(tree.textContent).toBe('✓プロジェクトツリー表示')
    expect(tabs.getAttribute('aria-checked')).toBe('false')
  })

  it('ターミナルの表示も、チェックで出し、選ぶと切り替えを呼ぶこと', () => {
    const { view, onToggleTerminal } = setup(false, true, true)
    fireEvent.click(view.getByLabelText('メニュー'))
    const terminal = view.getAllByRole('menuitemcheckbox')[2]
    expect(terminal.textContent).toBe('✓ターミナル表示')
    expect(terminal.getAttribute('aria-checked')).toBe('true')
    fireEvent.click(terminal)
    expect(onToggleTerminal).toHaveBeenCalledOnce()
  })

  it('更新の通知も、チェックで切り替えること', () => {
    const { view, onToggleUpdateNotice } = setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('更新の通知'))
    expect(onToggleUpdateNotice).toHaveBeenCalledOnce()
  })

  it('更新を確認を選ぶと、処理を呼んで、閉じること', () => {
    const { view, onCheckForUpdates } = setup()
    fireEvent.click(view.getByLabelText('メニュー'))
    fireEvent.click(view.getByText('更新を確認'))
    expect(onCheckForUpdates).toHaveBeenCalledOnce()
    expect(view.queryByRole('menu')).toBeNull()
  })
})
