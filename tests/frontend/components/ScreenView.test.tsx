import { describe, it, expect, vi, afterEach } from 'vitest'
import { createRef } from 'react'
import { fireEvent, render } from '@testing-library/react'
import ScreenView, { type WindowHandle } from '@/components/ScreenView'
import type { RowFrame, WindowFrame } from '@/lib/session'

/**
 * 画面の 1 行を作ります.
 *
 * @param text - 文字.
 * @param fields - 変える項目.
 * @returns 行.
 */
const row = (text: string, fields: Partial<RowFrame> = {}): RowFrame => ({
  line: 0,
  wrap: 0,
  text,
  tokens: [],
  faces: [],
  underline: [],
  trailing: [],
  region: [],
  region_eol: false,
  marks: [],
  arrow: false,
  line_mark: false,
  line_change: null,
  image: null,
  ...fields,
})

/**
 * ウィンドウの描く内容を作ります.
 *
 * @param fields - 変える項目.
 * @returns 描く内容.
 */
const windowFrame = (fields: Partial<WindowFrame> = {}): WindowFrame => ({
  id: 1,
  left: 0,
  top: 0,
  width: 100,
  height: 100,
  buffer: 'a',
  point: 0,
  rows: [row('abc'), row('', { line: 1 })],
  cursor: [0, 1],
  top_line: 3,
  lines: 2,
  line: 1,
  column: 1,
  ...fields,
})

/**
 * ウィンドウを出します.
 *
 * @param frame - 描く内容.
 * @returns 出したもの, 送った入力, 窓口.
 */
function setup(frame: WindowFrame = windowFrame(), active = true, minorModes: string[] = []) {
  const onInput = vi.fn()
  const handle = createRef<WindowHandle>()
  const view = render(
    <ScreenView
      frame={frame}
      minorModes={minorModes}
      active={active}
      asking={false}
      onInput={onInput}
      handle={handle}
    />,
  )
  const field = view.container.querySelector('textarea') as HTMLTextAreaElement
  return { view, onInput, handle, field }
}

/** `getBoundingClientRect` を, 要素ごとに決めた値にします (行は 20px, 文字は 8px). */
function mockRects() {
  const original = HTMLElement.prototype.getBoundingClientRect
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    const lines = [...document.querySelectorAll('.sv-line')]
    const line = this.closest('.sv-line')
    const i = line ? lines.indexOf(line) : 0
    const left = this.classList.contains('sv-line') ? 0 : 8
    const height = this.classList.contains('sv-probe') ? 20 : 20
    const width = this.classList.contains('sv-probe') ? 8 : 200
    return {
      top: i * 20,
      bottom: i * 20 + 20,
      left,
      right: left + width,
      width,
      height,
      x: left,
      y: i * 20,
      toJSON() {},
    } as DOMRect
  }
  return () => {
    HTMLElement.prototype.getBoundingClientRect = original
  }
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('ScreenView', () => {
  it('核が送った行を, 字句, 下線, 行末の空白, リージョン, カーソルと一緒に描くこと', () => {
    const frame = windowFrame({
      rows: [
        row('const a  ', {
          tokens: [[0, 5, 'keyword']],
          underline: [[6, 7]],
          trailing: [[7, 9]],
          region: [[0, 2]],
          region_eol: true,
        }),
        row('xy'),
      ],
      cursor: [1, 2],
    })
    const { view } = setup(frame)
    const lines = view.container.querySelectorAll('.sv-line')
    expect(lines.length).toBe(2)
    // リージョンが頭の 2 文字にかかるので, `const` は 2 つの部分に分かれる
    const keyword = [...lines[0].querySelectorAll('.cm-tok-keyword')].map((e) => e.textContent)
    expect(keyword).toEqual(['co', 'nst'])
    expect(lines[0].querySelector('.sv-underline')?.textContent).toBe('a')
    expect(lines[0].querySelector('.sv-trailing')?.textContent).toBe('  ')
    expect(lines[0].querySelectorAll('.sv-region').length).toBe(2)
    // カーソルは, 行の終わり
    // カーソルは, 行の終わり (空白 1 つ分の四角)
    expect(lines[1].querySelector('.sv-cursor')?.textContent).toBe(' ')
    expect(lines[1].firstElementChild?.textContent).toBe('xy')
  })

  it('カーソルを, その所の文字に重ねる四角で描くこと. 行が無ければ, 何も描かないこと', () => {
    const { view, handle } = setup(windowFrame({ rows: [row('abc')], cursor: [0, 1] }))
    // 子の要素の, 文字と, カーソルか
    const parts = () =>
      [...(view.container.querySelector('.sv-line') as HTMLElement).children].map((e) => [
        e.textContent,
        e.classList.contains('sv-cursor'),
      ])
    expect(parts()).toEqual([
      ['a', false],
      ['b', true],
      ['c', false],
    ])
    const line = view.container.querySelector('.sv-line') as HTMLElement
    expect(line.textContent).toBe('abc​')
    // 行の頭のカーソル
    view.rerender(
      <ScreenView
        frame={windowFrame({ rows: [row('abc')], cursor: [0, 0] })}
        active
        asking={false}
        onInput={vi.fn()}
        handle={handle}
      />,
    )
    expect(parts()).toEqual([
      ['a', true],
      ['bc', false],
    ])
    // 部分の最後の文字の上のカーソル. 選んでいない窓では, 中抜きの四角
    view.rerender(
      <ScreenView
        frame={windowFrame({ rows: [row('abc')], cursor: [0, 2] })}
        active={false}
        asking={false}
        onInput={vi.fn()}
        handle={handle}
      />,
    )
    expect(parts()).toEqual([
      ['ab', false],
      ['c', true],
    ])
    expect(view.container.querySelector('.sv-cursor')?.className).toContain('sv-cursor-inactive')
    view.rerender(
      <ScreenView
        frame={windowFrame({ rows: [], cursor: null })}
        active={false}
        asking={false}
        onInput={vi.fn()}
        handle={handle}
      />,
    )
    expect(view.container.querySelectorAll('.sv-line').length).toBe(0)
  })

  it('強調の face, 核の印, 行の印, 目印, 変わった行を描くこと', () => {
    const frame = windowFrame({
      rows: [
        row('ab red', {
          faces: [
            [0, 2, ['org-level-1']],
            [3, 6, ['', 'hi-yellow']],
          ],
          marks: [[3, 4, 'paren-match']],
          arrow: true,
          line_change: 'insert',
        }),
        row('x', { line: 1, line_mark: true, marks: [[0, 1, 'rectangle']] }),
      ],
      cursor: null,
    })
    const { view } = setup(frame)
    const lines = view.container.querySelectorAll('.sv-line')
    expect(lines[0].className).toBe('sv-line sv-overlay-arrow sv-diff-insert')
    expect(lines[0].querySelector('.cm-face-org-level-1')?.textContent).toBe('ab')
    // 名前の無い face と, 既定の face は, 下線
    const underline = [...lines[0].querySelectorAll('.cm-lisp-highlight')].map((e) => e.textContent)
    expect(underline).toEqual(['r', 'ed'])
    expect(lines[0].querySelector('.sv-paren-match')?.textContent).toBe('r')
    expect(lines[1].className).toBe('sv-line sv-line-mark')
    expect(lines[1].querySelector('.sv-rectangle')?.textContent).toBe('x')
  })

  it('行番号と現在行の強調を, 副モードが入っていれば描くこと. 文字の大きさを変えること', () => {
    const frame = windowFrame({
      rows: [row('a'), row('b', { wrap: 1 }), row('c', { line: 1 })],
      cursor: [1, 0],
      lines: 12,
    })
    const { view } = setup(frame, true, ['display-line-numbers', 'hl-line'])
    const numbers = [...view.container.querySelectorAll('.sv-number')].map((e) => e.textContent)
    // 桁は, 行の数に合わせる. 折り返した行には出さない
    expect(numbers).toEqual([' 1 ', '   ', ' 2 '])
    expect(view.container.querySelectorAll('.sv-number-current').length).toBe(2)
    // 現在行は, 折り返した行も含めて強調する
    expect(view.container.querySelectorAll('.sv-hl-line').length).toBe(2)
    view.rerender(
      <ScreenView frame={frame} textScale={1} active asking={false} onInput={vi.fn()} />,
    )
    expect(view.container.querySelectorAll('.sv-number').length).toBe(0)
    expect(view.container.querySelectorAll('.sv-hl-line').length).toBe(0)
    const box = view.container.firstChild as HTMLElement
    expect(box.style.getPropertyValue('--text-scale')).toBe('1.2')
    // カーソルが見えていなければ, 現在行を強調しない
    view.rerender(
      <ScreenView
        frame={windowFrame({ cursor: null })}
        minorModes={['display-line-numbers', 'hl-line']}
        active
        asking={false}
        onInput={vi.fn()}
      />,
    )
    expect(view.container.querySelectorAll('.sv-hl-line').length).toBe(0)
    expect(view.container.querySelectorAll('.sv-number-current').length).toBe(0)
  })

  it('窓の大きさから, 行と桁の数を測ること', () => {
    const restore = mockRects()
    Object.defineProperty(HTMLElement.prototype, 'clientHeight', { configurable: true, value: 208 })
    Object.defineProperty(HTMLElement.prototype, 'clientWidth', { configurable: true, value: 816 })
    const { handle } = setup()
    expect(handle.current?.bodyHeight()).toBe(10)
    expect(handle.current?.bodyWidth()).toBe(100)
    // 行番号の分 (桁と, 後ろの空白) は, 除く
    const numbered = setup(windowFrame({ lines: 100 }), true, ['display-line-numbers'])
    expect(numbered.handle.current?.bodyWidth()).toBe(96)
    restore()
    delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight
    delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth
  })

  it('キーと, 確定した文字と, 変換を経ない文字と, 貼り付けを送ること', () => {
    const { onInput, field } = setup()
    expect(document.activeElement).toBe(field)
    fireEvent.keyDown(field, { key: 'f', ctrlKey: true })
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'key', key: 'C-f' })
    // 変換中のキーと, 修飾キーだけは送らない
    fireEvent.keyDown(field, { key: 'a', keyCode: 229 })
    fireEvent.keyDown(field, { key: 'a', isComposing: true })
    fireEvent.keyDown(field, { key: 'Shift' })
    expect(onInput).toHaveBeenCalledTimes(1)
    // 変換中は送らず, 確定したら送る (文字が届かなければ, 入力欄の中身)
    fireEvent.compositionStart(field)
    expect(field.className).toContain('sv-composing')
    field.value = 'にほ'
    // 入力欄は, 変換中の文字の幅にする (窓の右端まで. 測れない jsdom では 16px)
    Object.defineProperty(field, 'scrollWidth', { value: 12, configurable: true })
    fireEvent.input(field)
    expect(field.style.width).toBe('12px')
    Object.defineProperty(field, 'scrollWidth', { value: 500, configurable: true })
    fireEvent.input(field)
    expect(field.style.width).toBe('16px')
    expect(onInput).toHaveBeenCalledTimes(1)
    fireEvent.compositionEnd(field, { data: '' })
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'text', text: 'にほ' })
    expect(field.className).not.toContain('sv-composing')
    fireEvent.compositionStart(field)
    fireEvent.compositionEnd(field, { data: '日本' })
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'text', text: '日本' })
    fireEvent.compositionStart(field)
    fireEvent.compositionEnd(field, { data: '' })
    expect(onInput).toHaveBeenCalledTimes(3)
    // 変換を経ずに入った文字
    field.value = 'é'
    fireEvent.input(field)
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'text', text: 'é' })
    expect(field.value).toBe('')
    fireEvent.input(field)
    expect(onInput).toHaveBeenCalledTimes(4)
    // 貼り付け (空なら送らない)
    const paste = (text: string) => {
      const event = new Event('paste', { bubbles: true, cancelable: true })
      Object.assign(event, { clipboardData: { getData: () => text } })
      fireEvent(field, event)
    }
    paste('pasted')
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'text', text: 'pasted' })
    paste('')
    expect(onInput).toHaveBeenCalledTimes(5)
  })

  it('ホイールで, スクロールを送ること', () => {
    const { view, onInput } = setup()
    const box = view.container.firstChild as Element
    fireEvent.wheel(box, { deltaY: 100 })
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'scroll', window: 1, lines: 3 })
    fireEvent.wheel(box, { deltaY: -50 })
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'scroll', window: 1, lines: -3 })
    fireEvent.wheel(box, { deltaY: 0 })
    expect(onInput).toHaveBeenCalledTimes(2)
  })

  it('押した所の行と文字の位置を送り, ドラッグでは始めた所も送ること', () => {
    const restore = mockRects()
    const frame = windowFrame({ rows: [row('abc'), row(''), row('def')], cursor: null })
    const { view, onInput } = setup(frame)
    const box = view.container.firstChild as Element
    const text = view.container.querySelectorAll('[data-col]')
    // 文字の上 (caretRangeFromPoint が, 文字を返す)
    const caret = (node: Node, offset: number) =>
      vi.fn(() => ({ startContainer: node, startOffset: offset }) as unknown as Range)
    document.caretRangeFromPoint = caret(text[0].firstChild as Node, 2)
    fireEvent.mouseDown(box, { clientX: 24, clientY: 10 })
    expect(onInput).toHaveBeenLastCalledWith({
      kind: 'click',
      window: 1,
      row: 0,
      column: 2,
      anchor: null,
      count: 1,
    })
    // 空行の上 (文字が無い). 行の終わり
    document.caretRangeFromPoint = caret(view.container.querySelectorAll('.sv-line')[1], 0)
    fireEvent.mouseMove(box, { clientX: 50, clientY: 30, buttons: 1 })
    expect(onInput).toHaveBeenLastCalledWith({
      kind: 'click',
      window: 1,
      row: 1,
      column: 0,
      anchor: [0, 2],
      count: 1,
    })
    // 一番下の行より下の, 文字より左. 行の始め
    fireEvent.mouseMove(box, { clientX: 2, clientY: 200, buttons: 1 })
    expect(onInput).toHaveBeenLastCalledWith({
      kind: 'click',
      window: 1,
      row: 2,
      column: 0,
      anchor: [0, 2],
      count: 1,
    })
    // 同じ所への動きは, 送らない. 始めた所に戻れば, 送る
    const moved = onInput.mock.calls.length
    fireEvent.mouseMove(box, { clientX: 2, clientY: 200, buttons: 1 })
    expect(onInput).toHaveBeenCalledTimes(moved)
    document.caretRangeFromPoint = caret(text[0].firstChild as Node, 2)
    fireEvent.mouseMove(box, { clientX: 24, clientY: 10, buttons: 1 })
    expect(onInput).toHaveBeenLastCalledWith(
      expect.objectContaining({ row: 0, column: 2, anchor: [0, 2] }),
    )
    // ボタンを押していない動きは, 送らない. 離したら, ドラッグは終わる
    const count = onInput.mock.calls.length
    fireEvent.mouseMove(box, { clientX: 50, clientY: 50, buttons: 0 })
    fireEvent.mouseUp(box)
    fireEvent.mouseMove(box, { clientX: 50, clientY: 50, buttons: 1 })
    expect(onInput).toHaveBeenCalledTimes(count)
    // 続けて押した回数 (3 回より多ければ, 3 回)
    fireEvent.mouseDown(box, { clientX: 24, clientY: 10, detail: 2 })
    expect(onInput).toHaveBeenLastCalledWith(expect.objectContaining({ count: 2 }))
    fireEvent.mouseDown(box, { clientX: 24, clientY: 10, detail: 5 })
    expect(onInput).toHaveBeenLastCalledWith(expect.objectContaining({ count: 3 }))
    // 文字より右. 行の終わり
    fireEvent.mouseDown(box, { clientX: 150, clientY: 50 })
    expect(onInput).toHaveBeenLastCalledWith({
      kind: 'click',
      window: 1,
      row: 2,
      column: 3,
      anchor: null,
      count: 1,
    })
    restore()
  })

  it('ツリーやターミナルのフォーカスは取り返さず, 問いの間は押してもフォーカスを移さないこと', () => {
    const owner = document.createElement('div')
    owner.className = 'project-tree'
    owner.tabIndex = -1
    document.body.appendChild(owner)
    const onInput = vi.fn()
    const view = render(
      <ScreenView frame={windowFrame()} active={false} asking={false} onInput={onInput} />,
    )
    owner.focus()
    view.rerender(<ScreenView frame={windowFrame()} active asking={false} onInput={onInput} />)
    expect(document.activeElement).toBe(owner)
    view.rerender(<ScreenView frame={windowFrame()} active asking onInput={onInput} />)
    fireEvent.mouseDown(view.container.firstChild as Element, { clientX: 1, clientY: 1 })
    expect(document.activeElement).toBe(owner)
    owner.remove()
  })

  it('行が無ければ, 押しても送らないこと. ドラッグの途中で行が無くなっても, 送らないこと', () => {
    const { view, onInput } = setup(windowFrame({ rows: [], cursor: null }))
    const box = view.container.firstChild as Element
    fireEvent.mouseDown(box, { clientX: 1, clientY: 1 })
    fireEvent.mouseMove(box, { clientX: 1, clientY: 1, buttons: 1 })
    expect(onInput).not.toHaveBeenCalled()
    const props = { active: true, asking: false, onInput }
    view.rerender(<ScreenView frame={windowFrame()} {...props} />)
    fireEvent.mouseDown(box, { clientX: 1, clientY: 1 })
    expect(onInput).toHaveBeenCalledTimes(1)
    view.rerender(<ScreenView frame={windowFrame({ rows: [], cursor: null })} {...props} />)
    fireEvent.mouseMove(box, { clientX: 1, clientY: 1, buttons: 1 })
    expect(onInput).toHaveBeenCalledTimes(1)
  })

  it('ヘルプのリンクを押して離したら, リンクをたどること (ドラッグしたときと, リンクの外は除く)', () => {
    const restore = mockRects()
    const frame = windowFrame({
      rows: [row('see car', { faces: [[4, 7, ['help-link']]] }), row('x', { line: 1 })],
      cursor: null,
    })
    const { view, onInput } = setup(frame)
    const box = view.container.firstChild as Element
    const link = view.container.querySelector('.cm-face-help-link') as Element
    const caret = (node: Node, offset: number) =>
      vi.fn(() => ({ startContainer: node, startOffset: offset }) as unknown as Range)
    document.caretRangeFromPoint = caret(link.firstChild as Node, 1)
    fireEvent.mouseDown(link, { clientX: 40, clientY: 10 })
    fireEvent.mouseUp(link)
    expect(onInput).toHaveBeenLastCalledWith({ kind: 'command', name: 'help-follow' })
    // リンクの外
    const count = onInput.mock.calls.length
    fireEvent.mouseDown(box, { clientX: 40, clientY: 10 })
    fireEvent.mouseUp(box)
    expect(onInput).toHaveBeenCalledTimes(count + 1)
    // ドラッグして, リンクの上で離した
    fireEvent.mouseDown(link, { clientX: 40, clientY: 10 })
    document.caretRangeFromPoint = caret(link.firstChild as Node, 2)
    fireEvent.mouseMove(link, { clientX: 48, clientY: 10, buttons: 1 })
    fireEvent.mouseUp(link)
    expect(onInput).not.toHaveBeenLastCalledWith({ kind: 'command', name: 'help-follow' })
    restore()
  })

  it('shows the image from the first visible line that it covers', () => {
    const image = (index: number): [string, number, number] => ['/tmp/a.png', index, 3]
    const { view } = setup(
      windowFrame({
        rows: [row('', { line: 0, image: image(1) }), row('', { line: 1, image: image(2) })],
      }),
    )
    expect(view.container.querySelectorAll('.sv-image-line')).toHaveLength(2)
  })
})
