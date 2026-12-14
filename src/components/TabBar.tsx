/**
 * タブの行 (Emacs の tab-bar). 常に出す (タブが 1 つなら, 1 つだけ). 押すと, そのタブに切り替える. タブが 2 つ以上あれば, 「×」で閉じる.
 */

import type { ReactElement } from 'react'
import '../styles/TabBar.css'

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
  /** 「+」を押したときに呼びます (新しいタブ). */
  onNew: () => void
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
  onNew,
}: TabBarProps): ReactElement {
  return (
    // 押してもフォーカスを取らない (キーは, エディタのまま)
    <div className="tab-bar" role="tablist" onMouseDown={(e) => e.preventDefault()}>
      {tabs.map((name, index) => (
        <span key={index} className={`tab-bar-item${index === current ? ' tab-bar-current' : ''}`}>
          <button
            role="tab"
            aria-selected={index === current}
            className="tab-bar-tab"
            title={name}
            onClick={() => onSelect(index + 1)}
          >
            {name}
          </button>
          {tabs.length > 1 && (
            <button className="tab-bar-close" title="Close tab" onClick={() => onClose(index + 1)}>
              ×
            </button>
          )}
        </span>
      ))}
      <button className="tab-bar-new" title="New tab" onClick={onNew}>
        +
      </button>
    </div>
  )
}
