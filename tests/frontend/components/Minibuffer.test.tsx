import { describe, it, expect, vi } from 'vitest'
import { act, render, screen, fireEvent } from '@testing-library/react'
import Minibuffer, { MinibufferInputState, MinibufferState } from '@/components/Minibuffer'

/**
 * Minibuffer コンポーネント のテストスイート.
 * メッセージ表示と入力プロンプトをテストします.
 */
describe('Minibuffer Component (補完)', () => {
  it('Tab で補完し, 候補が複数なら一覧を, 無ければ [No match] を出すこと', () => {
    let state: MinibufferState = {
      mode: 'input',
      prompt: 'M-x ',
      input: 'kill',
      completions: ['kill-line', 'kill-word', 'yank'],
    }
    const onInputChange = vi.fn((value: string) => {
      state = { ...(state as MinibufferInputState), input: value }
    })
    const onCompletions = vi.fn()
    const props = {
      onInputChange,
      onSubmit: vi.fn(),
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions,
      picked: null,
    }
    const view = render(<Minibuffer state={state} {...props} />)
    const input = () => view.container.querySelector('input') as HTMLInputElement
    const tab = () => {
      fireEvent.keyDown(input(), { key: 'Tab' })
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    tab()
    expect(onInputChange).toHaveBeenLastCalledWith('kill-', expect.anything())
    expect(onCompletions).toHaveBeenLastCalledWith(['kill-line', 'kill-word'], null)
    // 入力すると, 一覧を消す
    fireEvent.change(input(), { target: { value: 'kill-l' } })
    view.rerender(<Minibuffer state={state} {...props} />)
    expect(onCompletions).toHaveBeenLastCalledWith([], null)
    tab()
    expect(onInputChange).toHaveBeenLastCalledWith('kill-line', expect.anything())
    expect(onCompletions).toHaveBeenLastCalledWith([], null)
    state = { ...(state as MinibufferInputState), input: 'zz' }
    view.rerender(<Minibuffer state={state} {...props} />)
    tab()
    expect(view.container.textContent).toContain('[No match]')
    // 別の入力に移ると, 出さない
    state = { mode: 'input', prompt: 'Find file: ', input: '' }
    view.rerender(<Minibuffer state={state} {...props} />)
    expect(view.container.textContent).not.toContain('[No match]')
    // 候補がなければ, Tab で補完しない
    fireEvent.keyDown(input(), { key: 'Tab' })
    expect(onInputChange).toHaveBeenCalledTimes(4)
  })
})

describe('Minibuffer Component (ファイルの名前の補完)', () => {
  it('Tab で, 補完する関数の結果を待って補完し, 待つあいだに入力が変われば捨てること', async () => {
    let state: MinibufferState = {
      mode: 'input',
      prompt: 'Find file: ',
      input: '/home/u/s',
      complete: async (input) => ({ value: input + 'rc/', matches: ['src/'] }),
    }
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
    const input = () => view.container.querySelector('input') as HTMLInputElement
    await act(async () => {
      fireEvent.keyDown(input(), { key: 'Tab' })
    })
    expect(onInputChange).toHaveBeenLastCalledWith('/home/u/src/', expect.anything())
    view.rerender(<Minibuffer state={state} {...props} />)
    // 補完を待つあいだに, ミニバッファを閉じた
    let finish: (value: { value: string; matches: string[] }) => void = () => {}
    state = {
      ...(state as MinibufferInputState),
      complete: () => new Promise((resolve) => (finish = resolve)),
    }
    view.rerender(<Minibuffer state={state} {...props} />)
    fireEvent.keyDown(input(), { key: 'Tab' })
    view.rerender(<Minibuffer state={{ mode: 'message', text: '' }} {...props} />)
    await act(async () => finish({ value: '/x', matches: [] }))
    expect(onInputChange).toHaveBeenCalledTimes(1)
  })
})

describe('Minibuffer Component (問い)', () => {
  it('問いでは, 押したキーを Emacs の書き方で知らせること (C-g も. 修飾キーだけと, 変換中のキーは知らせない)', () => {
    const onQueryKey = vi.fn()
    const onCancel = vi.fn()
    const view = render(
      <Minibuffer
        state={{ mode: 'query', prompt: 'Query replacing a with b: ' }}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={onCancel}
        onQueryKey={onQueryKey}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )
    expect(view.container.textContent).toContain('Query replacing a with b: ')
    const input = view.container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input, { key: 'y' })
    expect(onQueryKey).toHaveBeenLastCalledWith('y')
    fireEvent.keyDown(input, { key: ' ' })
    expect(onQueryKey).toHaveBeenLastCalledWith('SPC')
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(onQueryKey).toHaveBeenLastCalledWith('RET')
    fireEvent.keyDown(input, { key: 'x', ctrlKey: true })
    expect(onQueryKey).toHaveBeenLastCalledWith('C-x')
    fireEvent.keyDown(input, { key: 'x', altKey: true })
    expect(onQueryKey).toHaveBeenLastCalledWith('M-x')
    fireEvent.keyDown(input, { key: 'x', metaKey: true })
    expect(onQueryKey).toHaveBeenLastCalledWith('s-x')
    fireEvent.keyDown(input, { key: 'g', ctrlKey: true })
    expect(onQueryKey).toHaveBeenLastCalledWith('C-g')
    fireEvent.keyDown(input, { key: 'Control', ctrlKey: true })
    fireEvent.keyDown(input, { key: 'Shift' })
    fireEvent.keyDown(input, { key: 'a', isComposing: true })
    fireEvent.keyDown(input, { key: 'a', keyCode: 229 })
    expect(onQueryKey).toHaveBeenCalledTimes(7)
    expect(onCancel).not.toHaveBeenCalled()
    // 変換中は知らせず, 確定したら, 1 文字ずつの列で知らせる (文字が届かなければ, 欄の中身)
    fireEvent.compositionStart(input)
    input.value = 'にほん'
    fireEvent.input(input)
    expect(onQueryKey).toHaveBeenCalledTimes(7)
    fireEvent.compositionEnd(input, { data: '日 本' })
    expect(onQueryKey).toHaveBeenLastCalledWith(['日', 'SPC', '本'])
    expect(input.value).toBe('')
    fireEvent.compositionStart(input)
    input.value = 'に'
    fireEvent.compositionEnd(input, { data: '' })
    expect(onQueryKey).toHaveBeenLastCalledWith(['に'])
    // 取り消した変換は, 知らせない
    fireEvent.compositionStart(input)
    fireEvent.compositionEnd(input, { data: '' })
    expect(onQueryKey).toHaveBeenCalledTimes(9)
    // 変換を経ずに入った文字. 貼り付けは受けない
    input.value = 'é'
    fireEvent.input(input)
    expect(onQueryKey).toHaveBeenLastCalledWith(['é'])
    expect(fireEvent.paste(input)).toBe(false)
  })
})

describe('Minibuffer Component', () => {
  it('displays message when in message mode', () => {
    // メッセージモードでメッセージが表示されることを確認.
    const state: MinibufferState = { mode: 'message', text: 'Test message' }
    render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    expect(screen.getByText('Test message')).toBeTruthy()
  })

  it('displays default message when text is empty', () => {
    // テキストが空のときデフォルトメッセージが表示されることを確認.
    const state: MinibufferState = { mode: 'message', text: '' }
    render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    expect(screen.getByText('For information about this editor, see the README.')).toBeTruthy()
  })

  it('displays input field when in input mode', () => {
    // 入力モードで入力フィールドが表示されることを確認.
    const state: MinibufferState = { mode: 'input', prompt: 'Open file: ', input: '' }
    const { container } = render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    expect(container.querySelector('input')).toBeTruthy()
    const prompt = container.querySelector('.minibuffer-prompt')
    expect(prompt?.textContent).toBe('Open file: ')
  })

  it('calls onInputChange when input changes', () => {
    // 入力値が変更されると onInputChange が呼ばれることを確認.
    const onInputChange = vi.fn()
    const state: MinibufferState = { mode: 'input', prompt: 'Open file: ', input: '' }
    const { container } = render(
      <Minibuffer
        state={state}
        onInputChange={onInputChange}
        onSubmit={vi.fn()}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    const input = container.querySelector('input') as HTMLInputElement
    fireEvent.change(input, { target: { value: 'test.scm' } })

    expect(onInputChange).toHaveBeenCalledWith('test.scm', state)
  })

  it('calls onSubmit on Enter key', () => {
    // Enter キーが押されると onSubmit が呼ばれることを確認.
    const onSubmit = vi.fn()
    const state: MinibufferState = { mode: 'input', prompt: 'Open file: ', input: 'test.scm' }
    const { container } = render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={onSubmit}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    const input = container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input, { key: 'Enter' })

    expect(onSubmit).toHaveBeenCalledWith('test.scm')
  })

  it('変換中のキー (変換を確定する Enter, Escape) では, 確定もやめもしない', () => {
    const onSubmit = vi.fn()
    const onCancel = vi.fn()
    const state: MinibufferState = { mode: 'input', prompt: 'Find file: ', input: 'にほんご' }
    const { container } = render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={onSubmit}
        onCancel={onCancel}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )
    const input = container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input, { key: 'Enter', isComposing: true })
    fireEvent.keyDown(input, { key: 'Escape', isComposing: true })
    fireEvent.keyDown(input, { key: 'Enter', keyCode: 229 })
    expect(onSubmit).not.toHaveBeenCalled()
    expect(onCancel).not.toHaveBeenCalled()

    // 確定のあとの Enter で, 入力を確定する
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(onSubmit).toHaveBeenCalledWith('にほんご')
  })

  it('calls onCancel on Escape key', () => {
    // Escape キーが押されると onCancel が呼ばれることを確認.
    const onCancel = vi.fn()
    const state: MinibufferState = { mode: 'input', prompt: 'Open file: ', input: 'test.scm' }
    const { container } = render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={onCancel}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    const input = container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input, { key: 'Escape' })

    expect(onCancel).toHaveBeenCalled()
  })

  it('calls onCancel on C-g', () => {
    // C-g が押されると onCancel が呼ばれることを確認.
    const onCancel = vi.fn()
    const state: MinibufferState = { mode: 'input', prompt: 'Open file: ', input: 'test.scm' }
    const { container } = render(
      <Minibuffer
        state={state}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={onCancel}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )

    const input = container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input, { key: 'g', ctrlKey: true })

    expect(onCancel).toHaveBeenCalled()
    // C-] (abort-recursive-edit) でもやめる. Ctrl の無い ] は, 入力
    fireEvent.keyDown(input, { key: ']', ctrlKey: true })
    expect(onCancel).toHaveBeenCalledTimes(2)
    fireEvent.keyDown(input, { key: ']' })
    expect(onCancel).toHaveBeenCalledTimes(2)
  })
})

describe('Minibuffer Component (やめるキー)', () => {
  it('Ctrl と g 以外のキーは, 取り消さない', () => {
    const onCancel = vi.fn()
    const { container } = render(
      <Minibuffer
        state={{ mode: 'input', prompt: 'M-x ', input: '' }}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={onCancel}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )
    fireEvent.keyDown(container.querySelector('input') as HTMLInputElement, {
      key: 'a',
      ctrlKey: true,
    })
    expect(onCancel).not.toHaveBeenCalled()
  })
})

describe('Minibuffer Component (履歴の端)', () => {
  it('履歴の新しい端より先へは進まず, 知らせること', () => {
    const { container } = render(
      <Minibuffer
        state={{ mode: 'input', prompt: 'M-x ', input: '', history: ['a'] }}
        onInputChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={vi.fn()}
        onQueryKey={vi.fn()}
        onCompletions={vi.fn()}
        picked={null}
      />,
    )
    fireEvent.keyDown(container.querySelector('input') as HTMLInputElement, {
      key: 'n',
      altKey: true,
    })
    expect(container.textContent).toContain('[End of history; no default available]')
  })
})

describe('Minibuffer Component (履歴を戻る)', () => {
  it('↑ で古い方へ, ↓ で入力していた文字に戻り、Ctrl と Meta つきの矢印では動かないこと', () => {
    let state: MinibufferInputState = {
      mode: 'input',
      prompt: 'M-x ',
      input: 'typed',
      history: ['a', 'b'],
    }
    const onInputChange = vi.fn((value: string, next: MinibufferInputState) => {
      state = { ...next, input: value }
    })
    const props = {
      onSubmit: vi.fn(),
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions: vi.fn(),
      picked: null,
      onInputChange,
    }
    const view = render(<Minibuffer state={state} {...props} />)
    const press = (init: object) => {
      fireEvent.keyDown(view.container.querySelector('input') as HTMLInputElement, init)
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    press({ key: 'ArrowUp', ctrlKey: true })
    expect(onInputChange).not.toHaveBeenCalled()
    press({ key: 'ArrowUp' })
    expect(state.input).toBe('a')
    press({ key: 'ArrowUp' })
    expect(state.input).toBe('b')
    press({ key: 'ArrowDown' })
    press({ key: 'ArrowDown' })
    expect(state.input).toBe('typed')
  })

  it('M-p で古い方へ, M-n で入力していた文字に戻ること', () => {
    let state: MinibufferInputState = {
      mode: 'input',
      prompt: 'M-x ',
      input: 'typed',
      history: ['a', 'b'],
    }
    const onInputChange = vi.fn((value: string, next: MinibufferInputState) => {
      state = { ...next, input: value }
    })
    const props = {
      onSubmit: vi.fn(),
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions: vi.fn(),
      picked: null,
      onInputChange,
    }
    const view = render(<Minibuffer state={state} {...props} />)
    const key = (k: string) => {
      fireEvent.keyDown(view.container.querySelector('input') as HTMLInputElement, {
        key: k,
        altKey: true,
      })
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    key('p')
    key('p')
    expect(state.input).toBe('b')
    key('n')
    expect(state.input).toBe('a')
    key('n')
    expect(state.input).toBe('typed')
  })
})

describe('Minibuffer Component (既定の値と履歴の検索)', () => {
  /** 入力欄を描いてキーを送る道具を返す. */
  function setup(initial: MinibufferInputState) {
    let state = initial
    const onInputChange = vi.fn((value: string, next: MinibufferInputState) => {
      state = { ...next, input: value }
    })
    const props = {
      onSubmit: vi.fn(),
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions: vi.fn(),
      picked: null,
      onInputChange,
    }
    const view = render(<Minibuffer state={state} {...props} />)
    const alt = (k: string) => {
      fireEvent.keyDown(view.container.querySelector('input') as HTMLInputElement, {
        key: k,
        altKey: true,
      })
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    const type = (text: string) => {
      fireEvent.change(view.container.querySelector('input') as HTMLInputElement, {
        target: { value: text },
      })
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    const enter = () => {
      fireEvent.keyDown(view.container.querySelector('input') as HTMLInputElement, {
        key: 'Enter',
      })
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    return { view, alt, type, enter, get: () => state }
  }

  it('M-n で履歴の先の既定の値を出し, M-p で入力していた文字に戻ること', () => {
    const t = setup({
      mode: 'input',
      prompt: 'p: ',
      input: 'typed',
      history: ['a'],
      defaults: ['d1', 'd2'],
    })
    t.alt('n')
    expect(t.get().input).toBe('d1')
    t.alt('n')
    expect(t.get().input).toBe('d2')
    t.alt('n')
    expect(t.view.container.textContent).toContain('[End of defaults; no next item]')
    t.alt('p')
    t.alt('p')
    expect(t.get().input).toBe('typed')
    t.alt('p')
    expect(t.get().input).toBe('a')
  })

  it('M-r で正規表現を入力して, 古い履歴を探すこと', () => {
    const t = setup({
      mode: 'input',
      prompt: 'p: ',
      input: 'typed',
      history: ['foo2', 'bar', 'foo1'],
    })
    t.alt('r')
    expect(t.view.container.textContent).toContain('Previous element matching (regexp): ')
    t.type('foo')
    t.enter()
    expect(t.get().input).toBe('foo2')
    expect(t.view.container.textContent).toContain('p: ')
    // 空の入力は, 前に探した正規表現
    t.alt('r')
    t.enter()
    expect(t.get().input).toBe('foo1')
    // もう無い
    t.alt('r')
    t.enter()
    expect(t.view.container.textContent).toContain('[No earlier matching history item]')
    expect(t.get().input).toBe('foo1')
  })

  it('前に探した正規表現が無いまま Enter なら, 空の正規表現 (全てに合う) で探すこと', () => {
    const t = setup({ mode: 'input', prompt: 'p: ', input: '', history: ['a', 'b'] })
    t.alt('r')
    t.enter()
    expect(t.get().input).toBe('a')
  })

  it('履歴が無いときの M-r は, 見つからないと知らせること', () => {
    const t = setup({ mode: 'input', prompt: 'p: ', input: 'typed' })
    t.alt('r')
    t.type('x')
    t.enter()
    expect(t.view.container.textContent).toContain('[No earlier matching history item]')
    expect(t.get().input).toBe('typed')
  })

  it('M-s で新しい履歴を探し, 誤った正規表現は知らせること', () => {
    const t = setup({
      mode: 'input',
      prompt: 'p: ',
      input: 'typed',
      history: ['foo2', 'bar', 'foo1'],
    })
    t.alt('p')
    t.alt('p')
    t.alt('p')
    expect(t.get().input).toBe('foo1')
    t.alt('s')
    expect(t.view.container.textContent).toContain('Next element matching (regexp): ')
    t.type('foo')
    t.enter()
    expect(t.get().input).toBe('foo2')
    t.alt('s')
    t.type('(')
    t.enter()
    expect(t.view.container.textContent).toMatch(/\[.*\]/)
    // 検索の入力の間は M-p / M-n が効かない
    t.alt('s')
    t.alt('p')
    expect(t.get().input).toBe('')
  })

  it('一覧の候補を M-<down> / M-<up> / M-v で選び, RET と M-RET で入力に入れること', () => {
    let state: MinibufferState = {
      mode: 'input',
      prompt: 'M-x ',
      input: 'kill',
      completions: ['kill-line', 'kill-word', 'kill-region'],
    }
    const onInputChange = vi.fn((value: string) => {
      state = { ...(state as MinibufferInputState), input: value }
    })
    const onSubmit = vi.fn()
    const onCompletions = vi.fn()
    const props = {
      onInputChange,
      onSubmit,
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions,
      picked: null,
    }
    const view = render(<Minibuffer state={state} {...props} />)
    const input = () => view.container.querySelector('input') as HTMLInputElement
    const press = (init: KeyboardEventInit) => {
      fireEvent.keyDown(input(), init)
      view.rerender(<Minibuffer state={state} {...props} />)
    }
    const all = ['kill-line', 'kill-region', 'kill-word']
    const selected = () => onCompletions.mock.lastCall?.[1]
    press({ key: 'Tab' })
    expect(onCompletions).toHaveBeenLastCalledWith(all, null)
    press({ key: 'ArrowDown', altKey: true })
    expect(onCompletions).toHaveBeenLastCalledWith(all, 0)
    press({ key: 'ArrowDown', altKey: true })
    expect(selected()).toBe(1)
    press({ key: 'ArrowDown', altKey: true })
    expect(selected()).toBe(2)
    press({ key: 'ArrowDown', altKey: true })
    expect(selected()).toBe(0)
    press({ key: 'ArrowUp', altKey: true })
    expect(selected()).toBe(2)
    press({ key: 'ArrowUp', altKey: true })
    expect(selected()).toBe(1)
    press({ key: 'v', altKey: true })
    expect(selected()).toBe(0)
    press({ key: 'Enter' })
    expect(onInputChange).toHaveBeenLastCalledWith('kill-line', expect.anything())
    expect(onSubmit).not.toHaveBeenCalled()
    expect(onCompletions).toHaveBeenLastCalledWith([], null)
    // 選んでいないときの RET は, 確定する. M-RET は, 何も選んでいなければ, 何もしない
    state = { ...(state as MinibufferInputState), input: 'kill' }
    view.rerender(<Minibuffer state={state} {...props} />)
    press({ key: 'Tab' })
    press({ key: 'Enter', altKey: true })
    expect(onSubmit).not.toHaveBeenCalled()
    expect(onInputChange).toHaveBeenLastCalledWith('kill-', expect.anything())
    // 選んだ候補は, M-RET でも入れる
    press({ key: 'ArrowDown', altKey: true })
    press({ key: 'ArrowDown', altKey: true })
    press({ key: 'Enter', altKey: true })
    expect(onInputChange).toHaveBeenLastCalledWith('kill-region', expect.anything())
    press({ key: 'Tab' })
    press({ key: 'Enter' })
    expect(onSubmit).toHaveBeenCalledWith('kill-region')
  })

  it('一覧のウィンドウで押した候補を、入力に入れること (同じ候補を、もう一度押しても)', () => {
    let state: MinibufferState = {
      mode: 'input',
      prompt: 'M-x ',
      input: 'kill',
      completions: ['kill-line', 'kill-word'],
    }
    const onInputChange = vi.fn((value: string) => {
      state = { ...(state as MinibufferInputState), input: value }
    })
    const onCompletions = vi.fn()
    const props = {
      onInputChange,
      onSubmit: vi.fn(),
      onCancel: vi.fn(),
      onQueryKey: vi.fn(),
      onCompletions,
    }
    const view = render(<Minibuffer state={state} {...props} picked={null} />)
    const input = () => view.container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input(), { key: 'Tab' })
    view.rerender(<Minibuffer state={state} {...props} picked={null} />)
    // 一覧に無い候補は、無視する
    view.rerender(<Minibuffer state={state} {...props} picked={{ text: 'nothing', n: 1 }} />)
    expect(onInputChange).toHaveBeenCalledTimes(1)
    view.rerender(<Minibuffer state={state} {...props} picked={{ text: 'kill-word', n: 2 }} />)
    expect(onInputChange).toHaveBeenLastCalledWith('kill-word', expect.anything())
    expect(onCompletions).toHaveBeenLastCalledWith([], null)
    // 同じ番号では、もう一度入れない
    view.rerender(<Minibuffer state={state} {...props} picked={{ text: 'kill-word', n: 2 }} />)
    expect(onInputChange).toHaveBeenCalledTimes(2)
  })

  it('ファイルの名前は, 最後の / の後ろだけを選んだ候補で置き換えること', async () => {
    let state: MinibufferState = {
      mode: 'input',
      prompt: 'Find file: ',
      input: '/p/ab',
      complete: async () => ({ value: '/p/ab', matches: ['abc.txt', 'abd.txt'] }),
    }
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
    const input = () => view.container.querySelector('input') as HTMLInputElement
    fireEvent.keyDown(input(), { key: 'Tab' })
    await vi.waitFor(() =>
      expect(props.onCompletions).toHaveBeenLastCalledWith(['abc.txt', 'abd.txt'], null),
    )
    fireEvent.keyDown(input(), { key: 'ArrowDown', altKey: true })
    fireEvent.keyDown(input(), { key: 'ArrowDown', altKey: true })
    fireEvent.keyDown(input(), { key: 'Enter' })
    expect(onInputChange).toHaveBeenLastCalledWith('/p/abd.txt', expect.anything())
  })
})
