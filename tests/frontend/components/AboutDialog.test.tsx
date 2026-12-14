import { describe, it, expect, vi } from 'vitest'
import { fireEvent, render } from '@testing-library/react'
import AboutDialog from '@/components/AboutDialog'

describe('AboutDialog', () => {
  const info = { name: 'rseditor', version: '0.1.0' }

  it('名前、バージョン、ライセンス、リポジトリを出し、フォーカスを取ること', () => {
    const view = render(<AboutDialog info={info} onClose={vi.fn()} />)
    const dialog = view.getByRole('dialog', { name: 'rseditor について' })
    expect(dialog.textContent).toContain('0.1.0')
    expect(dialog.textContent).toContain('GPL-3.0-or-later')
    expect(dialog.textContent).toContain('https://github.com/sluchin/rs-editor')
    expect(document.activeElement).toBe(dialog)
  })

  it('「閉じる」、Esc、Enter、外を押すと閉じ、ほかのキーと中の操作では閉じないこと', () => {
    const onClose = vi.fn()
    const view = render(<AboutDialog info={info} onClose={onClose} />)
    const dialog = view.getByRole('dialog')
    fireEvent.keyDown(dialog, { key: 'a' })
    fireEvent.mouseDown(dialog)
    expect(onClose).not.toHaveBeenCalled()
    fireEvent.click(view.getByText('閉じる'))
    fireEvent.keyDown(dialog, { key: 'Escape' })
    fireEvent.keyDown(dialog, { key: 'Enter' })
    fireEvent.mouseDown(dialog.parentElement as HTMLElement)
    expect(onClose).toHaveBeenCalledTimes(4)
  })
})
