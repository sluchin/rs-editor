/**
 * 文書のビューア (Markdown と AsciiDoc). バッファの本文を HTML にして, 読み取り専用で出す (エディタの右に置く).
 * リンクを押しても, 画面は移らない.
 */

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { highlightCode, readImage } from '../lib/fileOps'
import type { CodeSegment } from '../lib/fileOps'
import { fileDirectory } from '../lib/paths'
import { escapeHtml, imagePath, renderMarkdown } from '../lib/markdown'
import { isAsciidocFile, renderAsciidoc } from '../lib/asciidoc'
import { isHtmlFile, viewerDocument } from '../lib/htmlDocument'
import { t } from '../lib/i18n'
import '../styles/MarkdownViewer.css'

/** 本文を出し直すまでに待つ時間 (ミリ秒). 打つたびに, 変換し直さないため. */
export const VIEWER_DELAY_MS = 300

/** ビューアの引数. */
interface MarkdownViewerProps {
  /** 見出しに出す名前 (バッファの名前). */
  title: string
  /** Markdown の本文. */
  text: string
  /** Markdown のファイルのパス (相対パスの画像を探す所. ファイルが無ければ null). */
  file: string | null
  /** 「×」を押したときに呼びます. */
  onClose: () => void
}

/** 本文の表示の引数 (Markdown と AsciiDoc). */
interface DocumentBodyProps {
  /** 見出しの名前 (拡張子で, 形式を決める). */
  title: string
  /** 本文. */
  text: string
  /** ファイルのパス (相対パスの画像を探す所. 無ければ null). */
  file: string | null
}

/**
 * コードブロックを, 色を付けた一片で置き換えます (一片が無ければ, そのまま).
 *
 * @param code - コードブロックの `code` の要素.
 * @param segments - 色を付けた一片.
 */
function paintCode(code: Element, segments: readonly CodeSegment[]): void {
  if (segments.length === 0) return
  code.replaceChildren(
    ...segments.map((segment) => {
      if (segment.kind === null) return document.createTextNode(segment.text)
      const span = document.createElement('span')
      span.className = `cm-tok-${segment.kind}`
      span.textContent = segment.text
      return span
    }),
  )
}

/**
 * Markdown か AsciiDoc の本文を, HTML にして出します.
 *
 * @param props - 引数.
 * @returns 画面.
 */
function DocumentBody({ title, text: latest, file }: DocumentBodyProps): ReactElement {
  // 本文は, 打つのが止まってから出し直す
  const [text, setText] = useState(latest)
  useEffect(() => {
    const timer = setTimeout(() => setText(latest), VIEWER_DELAY_MS)
    return () => clearTimeout(timer)
  }, [latest])
  const asciidoc = isAsciidocFile(file ?? title)
  const markdownHtml = useMemo(() => (asciidoc ? '' : renderMarkdown(text)), [asciidoc, text])
  // AsciiDoc は, 変換が非同期 (変換の部品を, 初めて使うときに読み込む). 失敗したら, 本文をそのまま出す
  const [asciidocHtml, setAsciidocHtml] = useState('')
  useEffect(() => {
    if (!asciidoc) return
    let stopped = false
    renderAsciidoc(text)
      .then((result) => {
        if (!stopped) setAsciidocHtml(result)
      })
      .catch(() => {
        if (!stopped) setAsciidocHtml(`<pre>${escapeHtml(text)}</pre>`)
      })
    return () => {
      stopped = true
    }
  }, [asciidoc, text])
  const html = asciidoc ? asciidocHtml : markdownHtml
  const body = useRef<HTMLDivElement>(null)
  // 読んだ画像と, 色を付けたコード (出し直すたびに, 読み直さない)
  const images = useRef(new Map<string, string>())
  const codes = useRef(new Map<string, CodeSegment[]>())
  // 本文を出した後で, コードブロックに色を付け, 相対パスの画像を読む (どちらも, 失敗したら, そのまま).
  // 覚えている結果は, 描く前に当てる (画像が, 一度壊れた形で出ないように)
  useLayoutEffect(() => {
    let stopped = false
    const root = body.current as HTMLDivElement
    root.querySelectorAll('pre > code[class*="language-"]').forEach((code) => {
      const language = /(?:^|\s)language-(\S+)/.exec(code.className)?.[1] as string
      const source = code.textContent as string
      const key = `${language}\n${source}`
      const known = codes.current.get(key)
      if (known !== undefined) {
        paintCode(code, known)
        return
      }
      highlightCode(language, source)
        .then((segments) => {
          codes.current.set(key, segments)
          if (!stopped) paintCode(code, segments)
        })
        .catch(() => undefined)
    })
    if (file !== null) {
      root.querySelectorAll('img').forEach((image) => {
        const src = image.getAttribute('src')
        const path = src === null ? null : imagePath(fileDirectory(file), src)
        if (path === null) return
        const known = images.current.get(path)
        if (known !== undefined) {
          image.src = known
          return
        }
        readImage(path)
          .then((url) => {
            images.current.set(path, url)
            if (!stopped) image.src = url
          })
          .catch(() => undefined)
      })
    }
    return () => {
      stopped = true
    }
  }, [html, file])
  return (
    <div
      ref={body}
      className="markdown-viewer-body"
      onClick={(event) => {
        // ページ内のリンク (`#...`) のほかは, 画面を移さない
        const link = (event.target as Element).closest('a')
        if (link !== null && !(link.getAttribute('href') ?? '').startsWith('#')) {
          event.preventDefault()
        }
      }}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  )
}

/**
 * 文書のビューア.
 *
 * @param props - 引数.
 * @returns 画面.
 */
export default function MarkdownViewer({
  title,
  text,
  file,
  onClose,
}: MarkdownViewerProps): ReactElement {
  return (
    <aside className="markdown-viewer" aria-label={t('Document viewer')}>
      <div className="markdown-viewer-header">
        <span className="markdown-viewer-title" title={title}>
          {title}
        </span>
        <button className="markdown-viewer-close" title={t('Close viewer')} onClick={onClose}>
          ×
        </button>
      </div>
      {isHtmlFile(file ?? title) ? (
        // スクリプトは動かさず, 外への接続も許さない. 同じ出所にするのは, 中の右クリックの
        // WebView の標準のメニューを止めるためだけ (`allow-scripts` が無いので, 中のスクリプトは動かない)
        <iframe
          className="markdown-viewer-frame"
          title={title}
          sandbox="allow-same-origin"
          onLoad={(event) =>
            event.currentTarget.contentDocument?.addEventListener('contextmenu', (menu) =>
              menu.preventDefault(),
            )
          }
          srcDoc={viewerDocument(text)}
        />
      ) : (
        <DocumentBody title={title} text={text} file={file} />
      )}
    </aside>
  )
}
