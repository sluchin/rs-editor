/**
 * 右クリックのメニュー. 項目を選ぶ、外を押す、Esc を押すと、閉じます.
 */

import { useEffect } from 'react'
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
  useEffect(() => {
    const close = (event: Event): void => {
      if (event instanceof KeyboardEvent && event.key !== 'Escape') return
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
    <ul role="menu" className="app-menu context-menu" style={{ left: x, top: y, right: 'auto' }}>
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
