import { describe, it, expect, vi } from 'vitest'
import { act, fireEvent, render, waitFor } from '@testing-library/react'
import MarkdownViewer from '@/components/MarkdownViewer'
import { highlightCode, readImage } from '@/lib/fileOps'
import { renderAsciidoc } from '@/lib/asciidoc'

vi.mock('@/lib/asciidoc', async (original) => ({
  ...(await original<typeof import('@/lib/asciidoc')>()),
  renderAsciidoc: vi.fn(),
}))

vi.mock('@/lib/fileOps', () => ({
  highlightCode: vi.fn(),
  readImage: vi.fn(),
}))

describe('MarkdownViewer', () => {
  it('名前を見出しに出し、本文を HTML にして出すこと', () => {
    const view = render(
      <MarkdownViewer title="a.md" text={'# Head\n\ntext'} file={null} onClose={vi.fn()} />,
    )
    expect(view.getByText('a.md')).toBeTruthy()
    expect(view.getByRole('heading', { name: 'Head' })).toBeTruthy()
    expect(view.getByText('text')).toBeTruthy()
  })

  it('本文が変わったら、打つのが止まってから出し直すこと', async () => {
    const view = render(<MarkdownViewer title="a.md" text="one" file={null} onClose={vi.fn()} />)
    view.rerender(<MarkdownViewer title="a.md" text="two" file={null} onClose={vi.fn()} />)
    view.rerender(<MarkdownViewer title="a.md" text="three" file={null} onClose={vi.fn()} />)
    // すぐには変えない
    expect(view.getByText('one')).toBeTruthy()
    await waitFor(() => expect(view.getByText('three')).toBeTruthy())
    expect(view.queryByText('two')).toBeNull()
  })

  it('「×」で閉じること', () => {
    const onClose = vi.fn()
    const view = render(<MarkdownViewer title="a.md" text="x" file={null} onClose={onClose} />)
    fireEvent.click(view.getByTitle('ビューアを閉じる'))
    expect(onClose).toHaveBeenCalled()
  })

  it('リンクを押しても、画面を移さないこと (ページ内のリンクと、リンクでない所は除く)', () => {
    const view = render(
      <MarkdownViewer
        title="a.md"
        text={'[web](https://example.com)\n\n[in](#top)\n\nplain\n\n<a name="n">'}
        file={null}
        onClose={vi.fn()}
      />,
    )
    expect(fireEvent.click(view.getByText('web'))).toBe(false)
    expect(fireEvent.click(view.getByText('in'))).toBe(true)
    expect(fireEvent.click(view.getByText('plain'))).toBe(true)
  })

  it('href の無い a は、画面を移さないこと', () => {
    const view = render(<MarkdownViewer title="a.md" text="x" file={null} onClose={vi.fn()} />)
    const a = document.createElement('a')
    a.textContent = 'bare'
    view.container.querySelector('.markdown-viewer-body')?.appendChild(a)
    expect(fireEvent.click(a)).toBe(false)
  })

  it('コードブロックに、言語に合わせた色を付けること (知らない言語と、失敗は、そのまま)', async () => {
    vi.mocked(highlightCode).mockImplementation(async (language) =>
      language === 'rust'
        ? [
            { text: 'let', kind: 'keyword' },
            { text: ' x', kind: null },
          ]
        : [],
    )
    const view = render(
      <MarkdownViewer
        title="a.md"
        text={'```rust\nlet x\n```\n\n```nothing\nplain\n```\n\n```\nbare\n```\n'}
        file={null}
        onClose={vi.fn()}
      />,
    )
    await waitFor(() => expect(view.container.querySelector('.cm-tok-keyword')).not.toBeNull())
    expect(view.container.querySelector('.cm-tok-keyword')?.textContent).toBe('let')
    expect(view.container.querySelector('code.language-rust')?.textContent).toBe('let x')
    expect(view.getByText('plain')).toBeTruthy()
    expect(highlightCode).toHaveBeenCalledTimes(2)
    // 失敗しても、コードは残る
    vi.mocked(highlightCode).mockRejectedValue(new Error('no'))
    view.rerender(
      <MarkdownViewer title="a.md" text={'```rust\nkept\n```'} file={null} onClose={vi.fn()} />,
    )
    await waitFor(() => expect(view.getByText('kept')).toBeTruthy())
  })

  it('色を付けたコードと、読んだ画像を覚えて、出し直すときに頼み直さないこと', async () => {
    vi.mocked(highlightCode).mockReset()
    vi.mocked(highlightCode).mockResolvedValue([{ text: 'let', kind: 'keyword' }])
    vi.mocked(readImage).mockReset()
    vi.mocked(readImage).mockResolvedValue('data:image/png;base64,AAAA')
    const doc = (extra: string) => '```rust\nlet\n```\n\n![a](p.png)\n\n' + extra
    const view = render(
      <MarkdownViewer title="a.md" text={doc('one')} file="/w/a.md" onClose={vi.fn()} />,
    )
    await waitFor(() =>
      expect(view.container.querySelector('img')?.getAttribute('src')).toBe(
        'data:image/png;base64,AAAA',
      ),
    )
    await waitFor(() => expect(view.container.querySelector('.cm-tok-keyword')).not.toBeNull())
    view.rerender(
      <MarkdownViewer title="a.md" text={doc('two')} file="/w/a.md" onClose={vi.fn()} />,
    )
    await waitFor(() => expect(view.getByText('two')).toBeTruthy())
    // 覚えている結果を、すぐに当てる
    expect(view.container.querySelector('img')?.getAttribute('src')).toBe(
      'data:image/png;base64,AAAA',
    )
    expect(view.container.querySelector('.cm-tok-keyword')).not.toBeNull()
    expect(highlightCode).toHaveBeenCalledTimes(1)
    expect(readImage).toHaveBeenCalledTimes(1)
  })

  it('src の無い画像は、読まないこと (落ちない)', async () => {
    vi.mocked(readImage).mockReset()
    vi.mocked(renderAsciidoc).mockResolvedValue('<p><img alt="n"></p>')
    const view = render(
      <MarkdownViewer title="a.adoc" text="x" file="/w/a.adoc" onClose={vi.fn()} />,
    )
    await waitFor(() => expect(view.container.querySelector('img')).not.toBeNull())
    expect(readImage).not.toHaveBeenCalled()
  })

  it('相対パスの画像を、ファイルから読んで出すこと (URL と、読めない画像は、そのまま)', async () => {
    vi.mocked(readImage).mockImplementation(async (path) => {
      if (path === '/w/docs/pic.png') return 'data:image/png;base64,AAAA'
      throw new Error('no')
    })
    const view = render(
      <MarkdownViewer
        title="a.md"
        text={'![a](pic.png) ![b](https://example.com/b.png) ![c](missing.png)'}
        file="/w/docs/a.md"
        onClose={vi.fn()}
      />,
    )
    await waitFor(() =>
      expect(view.container.querySelector('img[alt="a"]')?.getAttribute('src')).toBe(
        'data:image/png;base64,AAAA',
      ),
    )
    expect(view.container.querySelector('img[alt="b"]')?.getAttribute('src')).toBe(
      'https://example.com/b.png',
    )
    await act(async () => {})
    expect(view.container.querySelector('img[alt="c"]')?.getAttribute('src')).toBe('missing.png')
    expect(readImage).toHaveBeenCalledTimes(2)
  })

  it('ファイルが無ければ、画像を読まないこと。閉じた後に結果が来ても、何も変えないこと', async () => {
    vi.mocked(readImage).mockClear()
    let finish: (url: string) => void = () => undefined
    vi.mocked(readImage).mockImplementation(() => new Promise((resolve) => (finish = resolve)))
    const noFile = render(
      <MarkdownViewer title="a.md" text="![a](p.png)" file={null} onClose={vi.fn()} />,
    )
    expect(readImage).not.toHaveBeenCalled()
    noFile.unmount()
    const view = render(
      <MarkdownViewer title="a.md" text="![a](p.png)" file="/w/a.md" onClose={vi.fn()} />,
    )
    const image = view.container.querySelector('img') as HTMLImageElement
    view.unmount()
    await act(async () => finish('data:late'))
    expect(image.getAttribute('src')).toBe('p.png')
  })

  it('.adoc のファイルは、AsciiDoc として出すこと (変換が済むまでは空。本文が変われば、変換し直す)', async () => {
    vi.mocked(renderAsciidoc).mockImplementation(async (text) => `<h2>${text}</h2>`)
    const view = render(
      <MarkdownViewer title="a.adoc" text="one" file="/w/a.adoc" onClose={vi.fn()} />,
    )
    expect(view.container.querySelector('.markdown-viewer-body')?.innerHTML).toBe('')
    await waitFor(() => expect(view.getByRole('heading', { name: 'one' })).toBeTruthy())
    view.rerender(<MarkdownViewer title="a.adoc" text="two" file="/w/a.adoc" onClose={vi.fn()} />)
    await waitFor(() => expect(view.getByRole('heading', { name: 'two' })).toBeTruthy())
  })

  it('AsciiDoc の変換に失敗したら、本文をそのまま出すこと。終わる前に閉じても、何も変えないこと', async () => {
    vi.mocked(renderAsciidoc).mockRejectedValue(new Error('no'))
    const view = render(
      <MarkdownViewer title="a.adoc" text="a < b" file={null} onClose={vi.fn()} />,
    )
    await waitFor(() => expect(view.container.querySelector('pre')?.textContent).toBe('a < b'))
    let finish: (html: string) => void = () => undefined
    vi.mocked(renderAsciidoc).mockImplementation(() => new Promise((resolve) => (finish = resolve)))
    const late = render(<MarkdownViewer title="b.adoc" text="x" file={null} onClose={vi.fn()} />)
    late.unmount()
    await act(async () => finish('<p>late</p>'))
    vi.mocked(renderAsciidoc).mockRejectedValue(new Error('no'))
    const failing = render(<MarkdownViewer title="c.adoc" text="x" file={null} onClose={vi.fn()} />)
    failing.unmount()
    await act(async () => {})
  })

  it('HTML のファイルは、スクリプトを許さない iframe に出すこと', () => {
    const view = render(
      <MarkdownViewer title="a.html" text="<h1>Hi</h1>" file="/w/a.html" onClose={vi.fn()} />,
    )
    const frame = view.container.querySelector('iframe') as HTMLIFrameElement
    expect(frame.getAttribute('sandbox')).toBe('allow-same-origin')
    // 中の右クリックでは, WebView の標準のメニューを出さない
    fireEvent.load(frame)
    const menu = new MouseEvent('contextmenu', { cancelable: true, bubbles: true })
    frame.contentDocument?.body.dispatchEvent(menu)
    expect(menu.defaultPrevented).toBe(true)
    expect(frame.getAttribute('srcdoc')).toContain('<h1>Hi</h1>')
    expect(frame.getAttribute('srcdoc')).toContain('Content-Security-Policy')
    expect(view.container.querySelector('.markdown-viewer-body')).toBeNull()
  })

  it('閉じた後に色付けの結果が来ても、何も変えないこと', async () => {
    let finish: (segments: { text: string; kind: string | null }[]) => void = () => undefined
    vi.mocked(highlightCode).mockImplementation(() => new Promise((resolve) => (finish = resolve)))
    const view = render(
      <MarkdownViewer title="a.md" text={'```c\nint x\n```'} file={null} onClose={vi.fn()} />,
    )
    const code = view.container.querySelector('code') as HTMLElement
    view.unmount()
    await act(async () => finish([{ text: 'int x', kind: 'type' }]))
    expect(code.querySelector('.cm-tok-type')).toBeNull()
  })
})
