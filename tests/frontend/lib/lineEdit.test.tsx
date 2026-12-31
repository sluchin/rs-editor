import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, fireEvent } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import Minibuffer, { MinibufferInputState, MinibufferState } from '@/components/Minibuffer'
import { editLine, isLineKey, NO_EDIT, breakEdit, isPrefixKey, startEdit } from '@/lib/lineEdit'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const writeText = vi.fn(async () => undefined)
const readText = vi.fn(async () => 'clip')

beforeEach(() => {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText, readText },
    configurable: true,
  })
})
afterEach(() => vi.clearAllMocks())

/** 文字とカーソル (UTF-16) を持つ入力欄. */
function inputWith(value: string, cursor: number): HTMLInputElement {
  const input = document.createElement('input')
  input.value = value
  input.setSelectionRange(cursor, cursor)
  return input
}

describe('行の編集', () => {
  it('行の編集のキーを見分けること', () => {
    expect(isLineKey('C-k')).toBe(true)
    expect(isLineKey('RET')).toBe(false)
    expect(isLineKey(null)).toBe(false)
  })

  it('前置引数のキーと, 打っている途中の文字も, 行の編集にすること', () => {
    for (const key of ['C-u', 'M-5', 'C-3', 'M--']) expect(isLineKey(key)).toBe(true)
    expect(isLineKey('x')).toBe(false)
    expect(isLineKey('5')).toBe(false)
    for (const key of ['x', '5', '-', 'DEL', 'SPC']) expect(isLineKey(key, true)).toBe(true)
    expect(isLineKey('RET', true)).toBe(false)
    expect(isPrefixKey('5', true)).toBe(true)
    expect(isPrefixKey('x', true)).toBe(false)
    expect(isPrefixKey(null, true)).toBe(false)
  })

  it('始めの状態は始めの入力を覚え, ほかのキーは続きだけを打ち切ること', () => {
    const state = startEdit('𠮷a')
    expect(state.seen).toEqual(['𠮷a', 2])
    expect(breakEdit({ ...state, last: { kind: 'kill' }, mark: 1, prefix: 'u' })).toEqual({
      ...state,
      mark: 1,
      prefix: '',
    })
  })

  it('核には文字で数えた位置を渡し, 結果を入力欄に入れ, 切った文字をクリップボードに書くこと', async () => {
    vi.mocked(invoke).mockResolvedValue({
      text: '𠮷a',
      cursor: 1,
      last: { last: { kind: 'kill' } },
      killed: 'bc',
    })
    const input = inputWith('𠮷abc', 3)
    const edited = await editLine(input, 'C-k', NO_EDIT)
    expect(invoke).toHaveBeenCalledWith('minibuffer_edit', {
      edit: { key: 'C-k', text: '𠮷abc', cursor: 2, last: NO_EDIT, clipboard: null },
    })
    expect(edited).toEqual({ text: '𠮷a', changed: true, last: { last: { kind: 'kill' } } })
    expect(input.value).toBe('𠮷a')
    expect(input.selectionStart).toBe(2)
    await vi.waitFor(() => expect(writeText).toHaveBeenCalledWith('bc'))
  })

  it('貼るときはクリップボードを読み, 使えなくても続けること', async () => {
    // アプリ側で読めないとき (null) は, WebView で読む
    vi.mocked(invoke).mockImplementation(async (command) =>
      command === 'read_clipboard' ? null : { text: 'x', cursor: 1, last: NO_EDIT, killed: null },
    )
    const sent = () => vi.mocked(invoke).mock.calls.filter((c) => c[0] === 'minibuffer_edit')
    await editLine(inputWith('', 0), 'C-y', NO_EDIT)
    expect(sent()[0][1]).toMatchObject({ edit: { clipboard: 'clip' } })
    readText.mockRejectedValueOnce(new Error('denied'))
    await editLine(inputWith('', 0), 'C-y', NO_EDIT)
    expect(sent()[1][1]).toMatchObject({ edit: { clipboard: null } })
    expect(writeText).not.toHaveBeenCalled()
    // 書けなくても, 失敗にしない
    writeText.mockRejectedValueOnce(new Error('denied'))
    vi.mocked(invoke).mockResolvedValue({ text: '', cursor: 0, last: NO_EDIT, killed: 'x' })
    await expect(editLine(inputWith('x', 0), 'C-k', NO_EDIT)).resolves.not.toBeNull()
  })

  it('核が何もしないか, 待つあいだに入力が変われば, 何もしないこと', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(null)
    expect(await editLine(inputWith('a', 1), 'C-a', NO_EDIT)).toBeNull()
    const input = inputWith('a', 1)
    vi.mocked(invoke).mockImplementationOnce(async () => {
      input.value = 'ab'
      return { text: '', cursor: 0, last: NO_EDIT, killed: null }
    })
    expect(await editLine(input, 'C-a', NO_EDIT)).toBeNull()
    expect(input.value).toBe('ab')
  })

  it('ミニバッファは, 順に処理し, 直前の編集を渡し, ほかのキーで打ち切ること', async () => {
    let state: MinibufferState = { mode: 'input', prompt: 'Q: ', input: 'abc' }
    const onInputChange = vi.fn((value: string) => {
      state = { ...(state as MinibufferInputState), input: value }
    })
    const props = {
      onInputChange,
      onSubmit: vi.fn(),
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions: vi.fn(),
      picked: null,
    }
    const view = render(<Minibuffer state={state} {...props} />)
    const input = view.container.querySelector('input') as HTMLInputElement
    const press = (key: string, init: object = { ctrlKey: true }) =>
      fireEvent.keyDown(input, { key, ...init })
    const lasts = () =>
      vi
        .mocked(invoke)
        .mock.calls.map(
          (call) => (call[1] as { edit: { last: { last: { kind: string } } } }).edit.last.last.kind,
        )

    vi.mocked(invoke).mockResolvedValueOnce({
      text: 'a',
      cursor: 1,
      last: { last: { kind: 'kill' } },
      killed: 'bc',
    })
    // 動くだけのキーは, 入力を知らせない
    vi.mocked(invoke).mockResolvedValueOnce({
      text: 'a',
      cursor: 0,
      last: { last: { kind: 'kill' } },
      killed: null,
    })
    press('k')
    press('a')
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(2))
    expect(lasts()).toEqual(['other', 'kill'])
    expect(onInputChange).toHaveBeenCalledTimes(1)
    // 修飾キーだけでは打ち切らず, ほかのキーで打ち切る
    vi.mocked(invoke).mockResolvedValueOnce(null)
    press('Control')
    press('e')
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(3))
    vi.mocked(invoke).mockRejectedValueOnce(new Error('no editor'))
    press('x', {})
    press('e')
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(4))
    expect(lasts().slice(2)).toEqual(['kill', 'other'])
  })

  it('編集の返事を待つあいだの文字と Enter は, 編集の後にすること', async () => {
    const onInputChange = vi.fn()
    const onSubmit = vi.fn()
    const view = render(
      <Minibuffer
        state={{ mode: 'input', prompt: 'Q: ', input: 'abc' }}
        onInputChange={onInputChange}
        onSubmit={onSubmit}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )
    const input = view.container.querySelector('input') as HTMLInputElement
    let answer: (reply: unknown) => void = () => undefined
    vi.mocked(invoke).mockImplementationOnce(
      () => new Promise<never>((resolve) => (answer = resolve as (reply: unknown) => void)),
    )
    fireEvent.keyDown(input, { key: 'k', ctrlKey: true })
    fireEvent.keyDown(input, { key: 'x' })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(onSubmit).not.toHaveBeenCalled()
    await vi.waitFor(() => expect(invoke).toHaveBeenCalled())
    answer({ text: 'a', cursor: 1, last: { last: { kind: 'kill' } }, killed: null })
    await vi.waitFor(() => expect(onSubmit).toHaveBeenCalledWith('ax'))
    expect(onInputChange).toHaveBeenLastCalledWith('ax', expect.anything())
  })
})
