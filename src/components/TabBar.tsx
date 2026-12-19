/**
 * タブの行 (Emacs の tab-bar). 常に出す (タブが 1 つなら, 1 つだけ). 押すと, そのタブに切り替える.
 * タブが 2 つ以上あれば, 「×」で閉じ, ドラッグして並べ替える. 右端に, アプリのメニューを置く.
 */

import { useEffect, useRef, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import { indexAt } from '../lib/tabDrag'
import { isMarkdownFile } from '../lib/markdown'
import { isAsciidocFile } from '../lib/asciidoc'
import { isHtmlFile } from '../lib/htmlDocument'
import { t } from '../lib/i18n'
import ContextMenu from './ContextMenu'
import '../styles/TabBar.css'

/** ドラッグと見なす, マウスの動き (px). これより小さい動きは, クリックとして扱う. */
const DRAG_THRESHOLD_PX = 5

/**
 * パスの, 最後の名前 (ファイル名) を返します. 区切りは, `/` と `\\` の両方です.
 *
 * @param path - パス.
 * @returns ファイル名.
 */
function baseName(path: string): string {
  const name = path
    .replace(/[/\\]+$/, '')
    .split(/[/\\]/)
    .pop() as string
  // `/` だけのパスは, 名前が空になるので, そのままにする
  return name || path
}

/** タブの行の引数. */
interface TabBarProps {
  /** タブの名前. */
  tabs: string[]
  /** 選んでいるタブの番号 (0 から). */
  current: number
  /** タブを押したときに呼ぶ関数 (番号は 1 から). */
  onSelect: (number: number) => void
  /** 「×」を押したときに呼びます (番号は 1 から). */
  onClose: (number: number) => void
  /** タブをドラッグして動かしたときに呼びます (動かすタブと, 動かした先の番号. 1 から). */
  onMove: (from: number, to: number) => void
  /** 「+」か, 右クリックのメニューの「タブを開く」を選んだときに呼びます (新しいタブ). */
  onNew: () => void
  /** タブのバッファのファイルのパス (タブと同じ順. ファイルの無いバッファは null. 省くと, どれも無い). */
  files?: (string | null)[]
  /** 右クリックのメニューの「フルパスをコピー」と「ファイル名をコピー」を選んだときに, コピーする文字で呼びます. */
  onCopyName: (text: string) => void
  /** 右クリックのメニューの「ビューアを開く」(Markdown のファイルだけ) を選んだときに, タブの名前 (バッファの名前) で呼びます. */
  onOpenViewer?: (name: string) => void
  /** タブの行の右端に置くもの (アプリのメニューのボタン). */
  trailing?: ReactNode
}

/** ドラッグの状態. */
interface Drag {
  /** 動かしているタブの番号 (0 から). */
  from: number
  /** 押した位置の x 座標. */
  startX: number
  /** ドラッグと見なしたか (しきい値を超えたか). */
  active: boolean
  /** 今ポインターがあるタブの番号 (0 から). */
  over: number
}

/**
 * タブの行.
 *
 * @param props - 引数.
 * @returns 画面.
 */
export default function TabBar({
  tabs,
  current,
  onSelect,
  onClose,
  onMove,
  onNew,
  files = [],
  onCopyName,
  onOpenViewer,
  trailing,
}: TabBarProps): ReactElement {
  const items = useRef<(HTMLSpanElement | null)[]>([])
  // ドラッグの状態. イベントの関数から最新の値を読むために ref にも持ち, 見た目のために state にも持つ.
  const dragRef = useRef<Drag | null>(null)
  const [drag, setDrag] = useState<Drag | null>(null)
  // ドラッグを終えた直後の click は, タブを選ぶ操作にしない
  const dragged = useRef(false)
  const onMoveRef = useRef(onMove)
  useEffect(() => {
    onMoveRef.current = onMove
  }, [onMove])
  const dragging = drag !== null
  // 右クリックのメニュー (開いている位置と, タブの名前. null なら閉じている)
  const [menu, setMenu] = useState<{
    x: number
    y: number
    file: string | null
    name: string
  } | null>(null)
  const count = tabs.length

  const update = (next: Drag | null): void => {
    dragRef.current = next
    setDrag(next)
  }

  useEffect(() => {
    if (!dragging) return
    const move = (event: MouseEvent): void => {
      // 受け付けるのは, ドラッグの候補があるとき (dragging が真) だけなので, 空ではない.
      const state = dragRef.current as Drag
      if (!state.active && Math.abs(event.clientX - state.startX) < DRAG_THRESHOLD_PX) return
      const rects = Array.from({ length: count }, (_, i) =>
        (items.current[i] as HTMLSpanElement).getBoundingClientRect(),
      )
      update({ ...state, active: true, over: indexAt(event.clientX, rects) })
    }
    const up = (): void => {
      const state = dragRef.current as Drag
      if (state.active) {
        dragged.current = true
        if (state.over !== state.from) onMoveRef.current(state.from + 1, state.over + 1)
      }
      update(null)
    }
    window.addEventListener('mousemove', move)
    window.addEventListener('mouseup', up)
    return () => {
      window.removeEventListener('mousemove', move)
      window.removeEventListener('mouseup', up)
    }
  }, [dragging, count])

  return (
    // 押してもフォーカスを取らない (キーは, エディタのまま)
    <div className="tab-bar" role="tablist" onMouseDown={(e) => e.preventDefault()}>
      {tabs.map((name, index) => {
        const active = drag?.active === true
        const classes = [
          'tab-bar-item',
          index === current ? 'tab-bar-current' : '',
          active && drag.from === index ? 'tab-bar-dragging' : '',
          active && drag.from !== index && drag.over === index ? 'tab-bar-over' : '',
        ]
        return (
          <span
            key={index}
            ref={(element) => {
              items.current[index] = element
            }}
            className={classes.filter(Boolean).join(' ')}
            onMouseDown={(event) => {
              // 左ボタンで, 閉じるボタン以外から始めたときだけ, ドラッグの候補にする (タブが 1 つなら動かせない).
              if (event.button !== 0 || count < 2) return
              if ((event.target as Element).closest('.tab-bar-close')) return
              update({ from: index, startX: event.clientX, active: false, over: index })
            }}
            onContextMenu={(event) => {
              event.preventDefault()
              setMenu({ x: event.clientX, y: event.clientY, file: files[index] ?? null, name })
            }}
            onClickCapture={(event) => {
              if (dragged.current) {
                dragged.current = false
                event.stopPropagation()
              }
            }}
          >
            <button
              role="tab"
              aria-selected={index === current}
              className="tab-bar-tab"
              title={name}
              onClick={() => onSelect(index + 1)}
            >
              {name}
            </button>
            {count > 1 && (
              <button
                className="tab-bar-close"
                title={t('Close tab')}
                onClick={() => onClose(index + 1)}
              >
                ×
              </button>
            )}
          </span>
        )
      })}
      <button className="tab-bar-new" title={t('New tab')} onClick={onNew}>
        +
      </button>
      {trailing !== undefined && <div className="tab-bar-trailing">{trailing}</div>}
      {menu !== null && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onClose={() => setMenu(null)}
          items={[
            { label: t('Open new tab'), onSelect: onNew },
            ...(onOpenViewer !== undefined &&
            (isMarkdownFile(menu.file) || isAsciidocFile(menu.file) || isHtmlFile(menu.file))
              ? [{ label: t('Open viewer'), onSelect: () => onOpenViewer(menu.name) }]
              : []),
            // ファイルの無いバッファ (*scratch* など) には, コピーするものが無い
            ...(menu.file === null
              ? []
              : [
                  { label: t('Copy full path'), onSelect: () => onCopyName(menu.file as string) },
                  {
                    label: t('Copy file name'),
                    onSelect: () => onCopyName(baseName(menu.file as string)),
                  },
                ]),
          ]}
        />
      )}
    </div>
  )
}
