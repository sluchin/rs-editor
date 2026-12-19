import { describe, it, expect } from 'vitest'
import { isHtmlFile, viewerDocument } from '@/lib/htmlDocument'

describe('htmlDocument', () => {
  it('拡張子が .html .htm .xhtml (大文字も) のファイルを、HTML と見なすこと', () => {
    expect(isHtmlFile('/w/index.html')).toBe(true)
    expect(isHtmlFile('/w/a.HTM')).toBe(true)
    expect(isHtmlFile('/w/a.xhtml')).toBe(true)
    expect(isHtmlFile('/w/a.md')).toBe(false)
    expect(isHtmlFile('/w/a.html.bak')).toBe(false)
    expect(isHtmlFile(null)).toBe(false)
  })

  it('本文の前に、読み込めるものを絞る meta を置くこと', () => {
    const doc = viewerDocument('<p>x</p>')
    expect(doc.startsWith('<meta http-equiv="Content-Security-Policy"')).toBe(true)
    expect(doc).toContain("default-src 'none'")
    expect(doc.endsWith('<p>x</p>')).toBe(true)
  })
})
