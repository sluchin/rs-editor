import { describe, it, expect, vi } from 'vitest'
import { fireEvent, render } from '@testing-library/react'
import AppMenu from '@/components/AppMenu'

function setup() {
  const onNewTab = vi.fn()
  const onAbout = vi.fn()
  const view = render(<AppMenu onNewTab={onNewTab} onAbout={onAbout} />)
  return { view, onNewTab, onAbout }
}

describe('AppMenu', () => {
  it('「≡」を押すと、新しいタブと「rseditor について」のメニューが開くこと', () => {
    const { view } = setup()
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(view.getByLabelText('Menu'))
    expect(view.getAllByRole('menuitem').map((i) => i.textContent)).toEqual([
      '新しいタブ',
      'rseditor について',
    ])
    expect(view.getByLabelText('Menu').getAttribute('aria-expanded')).toBe('true')
  })

  it('項目を選ぶと、その処理を呼んで、閉じること', () => {
    const { view, onNewTab, onAbout } = setup()
    fireEvent.click(view.getByLabelText('Menu'))
    fireEvent.click(view.getByText('新しいタブ'))
    expect(onNewTab).toHaveBeenCalledOnce()
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.click(view.getByLabelText('Menu'))
    fireEvent.click(view.getByText('rseditor について'))
    expect(onAbout).toHaveBeenCalledOnce()
  })

  it('もう一度「≡」を押すか、外を押すか、Esc を押すと、閉じること。メニューの中は、閉じないこと', () => {
    const { view } = setup()
    const button = view.getByLabelText('Menu')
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
})
