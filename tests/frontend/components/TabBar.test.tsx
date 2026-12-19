import { describe, it, expect, vi } from 'vitest'
import { fireEvent, render } from '@testing-library/react'
import TabBar from '@/components/TabBar'

/** タブの要素を、幅 100 の箱として横に並べる (jsdom は大きさを持たないため). */
function layout(container: HTMLElement): HTMLElement[] {
  const items = [...container.querySelectorAll<HTMLElement>('.tab-bar-item')]
  items.forEach((el, i) => {
    el.getBoundingClientRect = () => ({ left: i * 100, right: i * 100 + 100 }) as DOMRect
  })
  return items
}

function setup(tabs: string[], current = 0) {
  const handlers = {
    onSelect: vi.fn(),
    onClose: vi.fn(),
    onMove: vi.fn(),
    onNew: vi.fn(),
    onCopyName: vi.fn(),
  }
  const view = render(<TabBar tabs={tabs} current={current} {...handlers} />)
  return { ...handlers, view }
}

describe('TabBar', () => {
  it('タブが 1 つでも行を出し、閉じるボタンは出さず、動かせないこと', () => {
    const { view, onMove } = setup(['a'])
    expect(view.getAllByRole('tab').map((t) => t.textContent)).toEqual(['a'])
    expect(view.queryByTitle('タブを閉じる')).toBeNull()
    expect(view.getByTitle('新しいタブ')).toBeTruthy()
    const [item] = layout(view.container)
    fireEvent.mouseDown(item, { button: 0, clientX: 10 })
    fireEvent.mouseMove(window, { clientX: 300 })
    fireEvent.mouseUp(window)
    expect(onMove).not.toHaveBeenCalled()
  })

  it('タブを並べ、選んでいるタブを示し、押すと番号 (1 から) を知らせること', () => {
    const { view, onSelect, onClose, onNew } = setup(['a', 'b'], 1)
    const tabs = view.getAllByRole('tab')
    expect(tabs.map((t) => t.textContent)).toEqual(['a', 'b'])
    expect(tabs[1].getAttribute('aria-selected')).toBe('true')
    expect(tabs[1].parentElement?.classList).toContain('tab-bar-current')
    expect(tabs[0].getAttribute('aria-selected')).toBe('false')
    fireEvent.click(tabs[0])
    expect(onSelect).toHaveBeenCalledWith(1)
    fireEvent.click(view.getAllByTitle('タブを閉じる')[0])
    expect(onClose).toHaveBeenCalledWith(1)
    fireEvent.click(view.getByTitle('新しいタブ'))
    expect(onNew).toHaveBeenCalled()
    // 押してもフォーカスを取らない
    expect(fireEvent.mouseDown(view.getByRole('tablist'))).toBe(false)
  })

  it('右端に trailing を出すこと (無ければ出さない)', () => {
    const view = render(
      <TabBar
        tabs={['a']}
        current={0}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onMove={vi.fn()}
        onNew={vi.fn()}
        onCopyName={vi.fn()}
        trailing={<span>メニュー</span>}
      />,
    )
    expect(view.container.querySelector('.tab-bar-trailing')?.textContent).toBe('メニュー')
    const { view: plain } = setup(['a'])
    expect(plain.container.querySelector('.tab-bar-trailing')).toBeNull()
  })

  it('タブをドラッグして放すと、動かすタブと動かした先の番号を知らせ、選ぶ操作にはしないこと', () => {
    const { view, onMove, onSelect } = setup(['a', 'b', 'c'])
    const items = layout(view.container)
    fireEvent.mouseDown(items[0], { button: 0, clientX: 10 })
    // しきい値より小さい動きは、ドラッグではない
    fireEvent.mouseMove(window, { clientX: 12 })
    expect(items[0].classList).not.toContain('tab-bar-dragging')
    fireEvent.mouseMove(window, { clientX: 250 })
    expect(items[0].classList).toContain('tab-bar-dragging')
    expect(items[2].classList).toContain('tab-bar-over')
    fireEvent.mouseUp(window)
    expect(onMove).toHaveBeenCalledWith(1, 3)
    // 放した直後の click は、タブを選ばない。そのあとの click は選ぶ
    fireEvent.click(view.getAllByRole('tab')[0])
    expect(onSelect).not.toHaveBeenCalled()
    fireEvent.click(view.getAllByRole('tab')[0])
    expect(onSelect).toHaveBeenCalledWith(1)
  })

  it('同じ場所で放したときと、動かさずに放したときは、何も知らせないこと。右端の外は最後のタブとして扱うこと', () => {
    const { view, onMove } = setup(['a', 'b', 'c'])
    const items = layout(view.container)
    fireEvent.mouseDown(items[1], { button: 0, clientX: 150 })
    fireEvent.mouseMove(window, { clientX: 160 })
    fireEvent.mouseUp(window)
    expect(onMove).not.toHaveBeenCalled()
    // 動かさずに放す
    fireEvent.mouseDown(items[1], { button: 0, clientX: 150 })
    fireEvent.mouseUp(window)
    expect(onMove).not.toHaveBeenCalled()
    // 左端の外と右端の外
    fireEvent.mouseDown(items[1], { button: 0, clientX: 150 })
    fireEvent.mouseMove(window, { clientX: -50 })
    fireEvent.mouseUp(window)
    expect(onMove).toHaveBeenLastCalledWith(2, 1)
    fireEvent.mouseDown(items[0], { button: 0, clientX: 50 })
    fireEvent.mouseMove(window, { clientX: 900 })
    fireEvent.mouseUp(window)
    expect(onMove).toHaveBeenLastCalledWith(1, 3)
  })

  it('左ボタン以外と、閉じるボタンからは、ドラッグを始めないこと', () => {
    const { view, onMove } = setup(['a', 'b'])
    const items = layout(view.container)
    fireEvent.mouseDown(items[0], { button: 2, clientX: 10 })
    fireEvent.mouseMove(window, { clientX: 150 })
    fireEvent.mouseUp(window)
    fireEvent.mouseDown(view.getAllByTitle('タブを閉じる')[0], { button: 0, clientX: 10 })
    fireEvent.mouseMove(window, { clientX: 150 })
    fireEvent.mouseUp(window)
    expect(onMove).not.toHaveBeenCalled()
  })

  it('タブを右クリックすると、タブを開くと、フルパスとファイル名をコピーするメニューが出て、選ぶと閉じること', () => {
    const onNew = vi.fn()
    const onCopyName = vi.fn()
    const view = render(
      <TabBar
        tabs={['a.txt', 'b.txt']}
        files={[null, '/work/b.txt']}
        current={0}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onMove={vi.fn()}
        onNew={onNew}
        onCopyName={onCopyName}
      />,
    )
    const [, second] = view.container.querySelectorAll('.tab-bar-item')
    expect(fireEvent.contextMenu(second, { clientX: 20, clientY: 30 })).toBe(false)
    expect(view.getAllByRole('menuitem').map((i) => i.textContent)).toEqual([
      'タブを開く',
      'フルパスをコピー',
      'ファイル名をコピー',
    ])
    fireEvent.click(view.getByText('フルパスをコピー'))
    expect(onCopyName).toHaveBeenLastCalledWith('/work/b.txt')
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.contextMenu(second)
    fireEvent.click(view.getByText('ファイル名をコピー'))
    expect(onCopyName).toHaveBeenLastCalledWith('b.txt')
    expect(view.queryByRole('menu')).toBeNull()
    fireEvent.contextMenu(second)
    fireEvent.click(view.getByText('タブを開く'))
    expect(onNew).toHaveBeenCalledOnce()
    expect(view.queryByRole('menu')).toBeNull()
  })

  it('Windows の区切り (\\) のパスでも、ファイル名だけを取り出すこと', () => {
    const onCopyName = vi.fn()
    const view = render(
      <TabBar
        tabs={['b.txt']}
        files={['C:\\work\\b.txt']}
        current={0}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onMove={vi.fn()}
        onNew={vi.fn()}
        onCopyName={onCopyName}
      />,
    )
    fireEvent.contextMenu(view.getByRole('tab'))
    fireEvent.click(view.getByText('ファイル名をコピー'))
    expect(onCopyName).toHaveBeenCalledWith('b.txt')
  })

  it('パスの終わりが区切りなら、それを除いた最後の名前を、ファイル名にすること (/ だけなら、そのまま)', () => {
    const onCopyName = vi.fn()
    const render1 = (file: string) =>
      render(
        <TabBar
          tabs={['d']}
          files={[file]}
          current={0}
          onSelect={vi.fn()}
          onClose={vi.fn()}
          onMove={vi.fn()}
          onNew={vi.fn()}
          onCopyName={onCopyName}
        />,
      )
    for (const [file, expected] of [
      ['/home/u/src/', 'src'],
      ['/', '/'],
    ]) {
      const view = render1(file)
      fireEvent.contextMenu(view.getByRole('tab'))
      fireEvent.click(view.getByText('ファイル名をコピー'))
      expect(onCopyName).toHaveBeenLastCalledWith(expected)
      view.unmount()
    }
  })

  it('ファイルの無いバッファのタブには、ファイル名のコピーを出さないこと (files を省いても同じ)', () => {
    const { view } = setup(['*scratch*', 'b'])
    fireEvent.contextMenu(view.getAllByRole('tab')[0])
    expect(view.getAllByRole('menuitem').map((i) => i.textContent)).toEqual(['タブを開く'])
  })

  it('Markdown のファイルのタブだけに、ビューアを開く項目を出し、バッファの名前で知らせること', () => {
    const onOpenViewer = vi.fn()
    const view = render(
      <TabBar
        tabs={['README.md', 'a.txt', '*scratch*', 'b.adoc', 'c.html']}
        files={['/w/README.md', '/w/a.txt', null, '/w/b.adoc', '/w/c.html']}
        current={0}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onMove={vi.fn()}
        onNew={vi.fn()}
        onCopyName={vi.fn()}
        onOpenViewer={onOpenViewer}
      />,
    )
    const [md, txt, none, adoc, html] = view.getAllByRole('tab')
    fireEvent.contextMenu(txt)
    expect(view.queryByText('ビューアを開く')).toBeNull()
    fireEvent.mouseDown(document.body)
    fireEvent.contextMenu(none)
    expect(view.queryByText('ビューアを開く')).toBeNull()
    fireEvent.mouseDown(document.body)
    fireEvent.contextMenu(md)
    fireEvent.click(view.getByText('ビューアを開く'))
    expect(onOpenViewer).toHaveBeenCalledWith('README.md')
    fireEvent.contextMenu(adoc)
    fireEvent.click(view.getByText('ビューアを開く'))
    expect(onOpenViewer).toHaveBeenLastCalledWith('b.adoc')
    fireEvent.mouseDown(document.body)
    fireEvent.contextMenu(html)
    fireEvent.click(view.getByText('ビューアを開く'))
    expect(onOpenViewer).toHaveBeenLastCalledWith('c.html')
  })

  it('onOpenViewer が無ければ、Markdown のファイルでも、ビューアを開く項目を出さないこと', () => {
    const view = render(
      <TabBar
        tabs={['README.md']}
        files={['/w/README.md']}
        current={0}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onMove={vi.fn()}
        onNew={vi.fn()}
        onCopyName={vi.fn()}
      />,
    )
    fireEvent.contextMenu(view.getByRole('tab'))
    expect(view.queryByText('ビューアを開く')).toBeNull()
  })
})
