import { describe, it, expect, vi, afterEach } from 'vitest'
import { fireEvent, render } from '@testing-library/react'
import ContextMenu from '@/components/ContextMenu'

afterEach(() => vi.restoreAllMocks())

function setup(x = 10, y = 20) {
  const onClose = vi.fn()
  const onSelect = vi.fn()
  const view = render(
    <ContextMenu x={x} y={y} items={[{ label: 'Item', onSelect }]} onClose={onClose} />,
  )
  return { view, onClose, onSelect }
}

describe('ContextMenu', () => {
  it('押した位置に出し、項目を選ぶと、閉じてから、項目の動きを行うこと', () => {
    const { view, onClose, onSelect } = setup()
    const menu = view.getByRole('menu')
    expect([menu.style.left, menu.style.top]).toEqual(['10px', '20px'])
    fireEvent.click(view.getByText('Item'))
    expect(onClose).toHaveBeenCalledOnce()
    expect(onSelect).toHaveBeenCalledOnce()
  })

  it('画面の右と下の縁からはみ出すときは、中に収めること', () => {
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      width: 100,
      height: 50,
    } as DOMRect)
    const { view } = setup(window.innerWidth - 10, window.innerHeight - 5)
    const menu = view.getByRole('menu')
    expect(menu.style.left).toBe(`${window.innerWidth - 100}px`)
    expect(menu.style.top).toBe(`${window.innerHeight - 50}px`)
  })

  it('メニューの外を押す、または、どのキーを押しても、閉じること (メニューの中を押しても閉じない)', () => {
    const { view, onClose } = setup()
    fireEvent.mouseDown(view.getByText('Item'))
    expect(onClose).not.toHaveBeenCalled()
    fireEvent.mouseDown(document.body)
    expect(onClose).toHaveBeenCalledTimes(1)
    // 修飾キーと, 状態を変えるだけのキー (入力の途中を含む) では, 閉じない
    for (const key of [
      'Shift',
      'Control',
      'Alt',
      'AltGraph',
      'Meta',
      'OS',
      'Super',
      'Hyper',
      'CapsLock',
      'NumLock',
      'ScrollLock',
      'Fn',
      'FnLock',
      'Symbol',
      'SymbolLock',
      'Dead',
      'Process',
      'Compose',
    ])
      fireEvent.keyDown(window, { key })
    expect(onClose).toHaveBeenCalledTimes(1)
    fireEvent.keyDown(window, { key: 'a' })
    expect(onClose).toHaveBeenCalledTimes(2)
  })
})
