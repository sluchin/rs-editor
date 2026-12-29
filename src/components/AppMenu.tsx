/**
 * タブの行の右端の「≡」ボタンと、アプリのメニュー (新しいタブ, ツリー・タブの行・ターミナルの表示, 「〜について」).
 */

import { useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { t } from '../lib/i18n'

/** アプリのメニューの引数. */
interface AppMenuProps {
  /** 「新しいタブ」を選んだときに呼びます. */
  onNewTab: () => void
  /** 「〜について」を選んだときに呼びます. */
  onAbout: () => void
  /** プロジェクトのツリーを出しているか. */
  treeShown: boolean
  /** 「プロジェクトツリー」を選んだときに呼びます. */
  onToggleTree: () => void
  /** タブの行を出しているか. */
  tabBarShown: boolean
  /** 「タブ」を選んだときに呼びます. */
  onToggleTabBar: () => void
  /** 下のターミナルを出しているか. */
  terminalShown: boolean
  /** 「ターミナル」を選んだときに呼びます. */
  onToggleTerminal: () => void
  /** 始めのウィンドウにだけ出すもの (ツリー, ターミナル, 更新の知らせ) の項目を出すか. */
  panels: boolean
  /** 新しいリリースを知らせるか. */
  updateNoticeOn: boolean
  /** 「更新の通知」を選んだときに呼びます. */
  onToggleUpdateNotice: () => void
  /** 「更新を確認」を選んだときに呼びます. */
  onCheckForUpdates: () => void
}

/** 「〜について」の項目に出す名前. */
export const APP_NAME = 'rseditor'

/**
 * 「≡」のボタンと、開いているメニュー. 項目を選ぶ、外を押す、Esc を押すと、閉じます.
 *
 * @param props - 引数.
 * @returns ボタンと、開いているメニュー.
 */
export default function AppMenu({
  panels,
  onNewTab,
  onAbout,
  treeShown,
  onToggleTree,
  tabBarShown,
  onToggleTabBar,
  terminalShown,
  onToggleTerminal,
  updateNoticeOn,
  onToggleUpdateNotice,
  onCheckForUpdates,
}: AppMenuProps): ReactElement {
  const buttonRef = useRef<HTMLButtonElement>(null)
  const menuRef = useRef<HTMLUListElement>(null)
  // メニューを開いている位置 (ボタンの右下). null なら閉じている.
  const [anchor, setAnchor] = useState<{ right: number; top: number } | null>(null)
  const open = anchor !== null

  useEffect(() => {
    if (!open) return
    const close = (event: MouseEvent): void => {
      const target = event.target as Node
      if (menuRef.current?.contains(target) || buttonRef.current?.contains(target)) return
      setAnchor(null)
    }
    const escape = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') setAnchor(null)
    }
    window.addEventListener('mousedown', close, true)
    window.addEventListener('keydown', escape, true)
    return () => {
      window.removeEventListener('mousedown', close, true)
      window.removeEventListener('keydown', escape, true)
    }
  }, [open])

  const toggle = (): void => {
    if (open) {
      setAnchor(null)
      return
    }
    const rect = (buttonRef.current as HTMLButtonElement).getBoundingClientRect()
    setAnchor({ right: window.innerWidth - rect.right, top: rect.bottom })
  }

  const choose = (action: () => void) => (): void => {
    setAnchor(null)
    action()
  }

  return (
    <>
      <button
        ref={buttonRef}
        className="app-menu-button"
        aria-label={t('Menu')}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={toggle}
      >
        ≡
      </button>
      {anchor !== null && (
        <ul
          ref={menuRef}
          role="menu"
          className="app-menu"
          style={{ right: anchor.right, top: anchor.top }}
        >
          {tabBarShown && (
            <li role="menuitem" className="app-menu-item" onClick={choose(onNewTab)}>
              {t('New tab')}
            </li>
          )}
          {panels && (
            <li
              role="menuitemcheckbox"
              aria-checked={treeShown}
              className="app-menu-item"
              onClick={choose(onToggleTree)}
            >
              <span className="app-menu-check">{treeShown ? '✓' : ''}</span>
              {t('Show project tree')}
            </li>
          )}
          <li
            role="menuitemcheckbox"
            aria-checked={tabBarShown}
            className="app-menu-item"
            onClick={choose(onToggleTabBar)}
          >
            <span className="app-menu-check">{tabBarShown ? '✓' : ''}</span>
            {t('Show tab bar')}
          </li>
          {panels && (
            <li
              role="menuitemcheckbox"
              aria-checked={terminalShown}
              className="app-menu-item"
              onClick={choose(onToggleTerminal)}
            >
              <span className="app-menu-check">{terminalShown ? '✓' : ''}</span>
              {t('Show terminal')}
            </li>
          )}
          {panels && (
            <li
              role="menuitemcheckbox"
              aria-checked={updateNoticeOn}
              className="app-menu-item"
              onClick={choose(onToggleUpdateNotice)}
            >
              <span className="app-menu-check">{updateNoticeOn ? '✓' : ''}</span>
              {t('Notify about updates')}
            </li>
          )}
          {panels && (
            <li role="menuitem" className="app-menu-item" onClick={choose(onCheckForUpdates)}>
              {t('Check for updates')}
            </li>
          )}
          <li role="menuitem" className="app-menu-item" onClick={choose(onAbout)}>
            {t('About {name}', { name: APP_NAME })}
          </li>
        </ul>
      )}
    </>
  )
}
