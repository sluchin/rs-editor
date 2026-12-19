import { describe, it, expect } from 'vitest'
import { isAsciidocFile, renderAsciidoc, sanitizeHtml } from '@/lib/asciidoc'

describe('asciidoc', () => {
  it('拡張子が .adoc .asciidoc .asc (大文字も) のファイルを、AsciiDoc と見なすこと', () => {
    expect(isAsciidocFile('/w/README.adoc')).toBe(true)
    expect(isAsciidocFile('/w/a.ASCIIDOC')).toBe(true)
    expect(isAsciidocFile('/w/a.asc')).toBe(true)
    expect(isAsciidocFile('/w/a.md')).toBe(false)
    expect(isAsciidocFile('/w/a.adoc.bak')).toBe(false)
    expect(isAsciidocFile(null)).toBe(false)
  })

  it('スクリプトと、読み込み、イベントの属性、javascript: の URL を取り除くこと', () => {
    const html = sanitizeHtml(
      '<p onclick="x()">a</p><script>alert(1)</script><iframe src="x"></iframe>' +
        '<a href=" JavaScript:alert(1)">l</a><a href="https://ok.example/">m</a>' +
        '<img src="data:text/html,x" alt="i"><img src="a.png" alt="j" ONERROR="y()">' +
        '<style>p{}</style><form action="x"></form>',
    )
    expect(html).not.toMatch(/script|iframe|onclick|onerror|javascript|<style|<form/i)
    expect(html).toContain('<p>a</p>')
    expect(html).toContain('href="https://ok.example/"')
    expect(html).toContain('<img src="a.png" alt="j">')
    expect(html).not.toContain('data:text/html')
  })

  it('AsciiDoc を HTML にすること (タイトル、見出し、強調、リスト、コード)', async () => {
    const html = await renderAsciidoc(
      '= Title\n\n== Sec\n\n*bold* and `code`\n\n* a\n* b\n\n[source,rust]\n----\nlet x = 1;\n----\n\n' +
        '++++\n<script>alert(1)</script>\n++++\n',
    )
    expect(html).toContain('<h1>Title</h1>')
    expect(html).toContain('<h2 id="_sec">Sec</h2>')
    expect(html).toContain('<strong>bold</strong>')
    expect(html).toContain('<li>')
    expect(html).toContain('class="language-rust"')
    expect(html).not.toContain('<script>')
  })

  it('読み直すと意味が変わる要素 (noscript など) を取り除くこと', () => {
    const html = sanitizeHtml(
      '<noscript><p title="</noscript><img src=x onerror=alert(1)>"></p></noscript>' +
        '<svg><style><img src=x onerror=alert(2)></style></svg><math><mi>x</mi></math>' +
        '<template><img src=x onerror=alert(3)></template><xmp><b>x</b></xmp><p>ok</p>',
    )
    // 読み直しても (画面に出すときと同じ)、危ない要素と、イベントの属性が無い
    const body = new DOMParser().parseFromString(html, 'text/html').body
    expect(body.querySelectorAll('noscript, svg, math, template, xmp, style, script')).toHaveLength(
      0,
    )
    const attributes = [...body.querySelectorAll('*')].flatMap((e) =>
      [...e.attributes].map((a) => a.name),
    )
    expect(attributes.filter((name) => name.startsWith('on'))).toEqual([])
    expect(html).toContain('<p>ok</p>')
  })

  it('決めた回数で変わらなくならなければ、文字だけにすること', () => {
    expect(sanitizeHtml('<p onclick="x">a</p>', 1)).toBe('&lt;p&gt;a&lt;/p&gt;')
    expect(sanitizeHtml('<p>a</p>', 1)).toBe('<p>a</p>')
  })
})
