import { describe, it, expect } from 'vitest'
import { imagePath, isMarkdownFile, renderMarkdown } from '@/lib/markdown'

describe('markdown', () => {
  it('拡張子が .md か .markdown (大文字も) のファイルを、Markdown と見なすこと', () => {
    expect(isMarkdownFile('/w/README.md')).toBe(true)
    expect(isMarkdownFile('/w/notes.MARKDOWN')).toBe(true)
    expect(isMarkdownFile('/w/a.txt')).toBe(false)
    expect(isMarkdownFile('/w/a.md.bak')).toBe(false)
    expect(isMarkdownFile(null)).toBe(false)
  })

  it('見出し、強調、リスト、表、コードを HTML にすること', () => {
    const html = renderMarkdown(
      '# Title\n\n**bold** and `code`\n\n- a\n- b\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n```\nlet a\n```\n',
    )
    expect(html).toContain('<h1>Title</h1>')
    expect(html).toContain('<strong>bold</strong>')
    expect(html).toContain('<code>code</code>')
    expect(html).toContain('<li>a</li>')
    expect(html).toContain('<table>')
    expect(html).toContain('<pre><code>let a')
  })

  it('本文の HTML のタグは、文字として出すこと (スクリプトを動かさない)', () => {
    const html = renderMarkdown('<script>alert(1)</script>\n\n[x](javascript:alert(1))')
    expect(html).not.toContain('<script>')
    expect(html).toContain('&lt;script&gt;')
    expect(html).not.toContain('href="javascript:')
  })

  it('URL を、リンクにすること', () => {
    expect(renderMarkdown('see https://example.com/a')).toContain(
      '<a href="https://example.com/a">',
    )
  })

  it('画像の参照を、ファイルのパスにすること (URL は null)', () => {
    expect(imagePath('/w/docs/', 'a.png')).toBe('/w/docs/a.png')
    expect(imagePath('/w/docs/', './img/a%20b.png?x=1#y')).toBe('/w/docs/img/a b.png')
    expect(imagePath('/w/docs/', '../a.png')).toBe('/w/a.png')
    expect(imagePath('/w/', '/abs/a.png')).toBe('/abs/a.png')
    expect(imagePath('/w/', '../../../a.png')).toBe('/a.png')
    expect(imagePath('/w/', '100%.png')).toBe('/w/100%.png')
    expect(imagePath('/w/', 'https://example.com/a.png')).toBeNull()
    expect(imagePath('/w/', 'data:image/png;base64,AA')).toBeNull()
    expect(imagePath('/w/', '//example.com/a.png')).toBeNull()
  })
})
