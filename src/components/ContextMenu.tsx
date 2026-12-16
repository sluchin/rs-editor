/**
 * 右クリックのメニュー. 項目を選ぶ、外を押す、キーを押すと、閉じます. 画面の外にはみ出すときは、中に収めます.
 */

import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'

/** メニューの項目. */
export interface ContextMenuItem {
  /** 出す文字列 (翻訳したもの). */
  label: string
  /** 選んだときに呼びます (呼ぶ前に、メニューを閉じます). */
  onSelect: () => void
}

/** {@link ContextMenu} の引数. */
interface ContextMenuProps {
  /** 開く位置 (画面の x). */
  x: number
  /** 開く位置 (画面の y). */
  y: number
  /** 項目. */
  items: ContextMenuItem[]
  /** 閉じるときに呼びます. */
  onClose: () => void
}

/**
 * 右クリックのメニュー.
 *
 * @param props - 引数.
 * @returns メニュー.
 */
export default function ContextMenu({ x, y, items, onClose }: ContextMenuProps): ReactElement {
  const ref = useRef<HTMLUListElement>(null)
  // 右と下の縁からはみ出さないよう、位置を動かす
  useEffect(() => {
    const menu = ref.current as HTMLUListElement
    const { width, height } = menu.getBoundingClientRect()
    menu.style.left = `${Math.max(0, Math.min(x, window.innerWidth - width))}px`
    menu.style.top = `${Math.max(0, Math.min(y, window.innerHeight - height))}px`
  }, [x, y])
  useEffect(() => {
    const close = (event: Event): void => {
      if (event.target instanceof Element && event.target.closest('.context-menu')) return
      onClose()
    }
    window.addEventListener('mousedown', close, true)
    window.addEventListener('keydown', close, true)
    return () => {
      window.removeEventListener('mousedown', close, true)
      window.removeEventListener('keydown', close, true)
    }
  }, [onClose])
  return (
    <ul
      ref={ref}
      role="menu"
      className="app-menu context-menu"
      style={{ left: x, top: y, right: 'auto' }}
    >
      {items.map((item) => (
        <li
          key={item.label}
          role="menuitem"
          className="app-menu-item"
          onClick={() => {
            onClose()
            item.onSelect()
          }}
        >
          {item.label}
        </li>
      ))}
    </ul>
  )
}
