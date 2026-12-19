/**
 * 画面の下のターミナル. エディタの下に置き、タブごとに、シェルを 1 つずつ動かす (画面は `TerminalView`).
 * 上の縁を、ドラッグして高さを変えられる. 隠しても、シェルは動かしたままにする.
 */

import { useState } from 'react'
import type { MouseEvent, ReactElement } from 'react'
import log from 'loglevel'
import { t } from '../lib/i18n'
import { startTerminalLog, stopTerminalLog } from '../lib/terminalApi'
import { MIN_TERMINAL_HEIGHT } from '../lib/terminalState'
import ContextMenu from './ContextMenu'
import TerminalView from './TerminalView'
import '../styles/Terminal.css'

/** {@link TerminalPanel} の引数. */
export interface TerminalPanelProps {
  /** タブの疑似端末の ID (並べる順. 1 から振る). */
  ids: number[]
  /** 選んでいるタブの ID. */
  activeId: number
  /** シェルを起動するディレクトリ (プロジェクトの根) を返す関数 (起動のときに 1 回だけ呼ぶ). */
  getCwd: () => Promise<string>
  /** 高さ (px). */
  height: number
  /** 出しているか. 隠していても、シェルは動かしたままにする. */
  visible: boolean
  /** フォーカスを移す頼みの数 (増えるたびに、選んでいるタブの端末へフォーカスを移す). */
  focusSignal: number
  /** 高さをドラッグで変えたときに、新しい高さで呼ぶ. */
  onHeightChange: (height: number) => void
  /** タブを押したときに、その ID で呼ぶ. */
  onSelect: (id: number) => void
  /** 「+」を押したときに呼ぶ (新しいタブ). */
  onNew: () => void
  /** 「×」を押したときに、その ID で呼ぶ. */
  onClose: (id: number) => void
  /** `C-x o` でエディタへ戻るときに呼ぶ. */
  onLeave: () => void
  /** タブのシェルが終了したときに、その ID で呼ぶ. */
  onExit: (id: number) => void
}

/**
 * ターミナルのパネル.
 *
 * @param props - {@link TerminalPanelProps}.
 * @returns パネル.
 */
export default function TerminalPanel({
  ids,
  activeId,
  getCwd,
  height,
  visible,
  focusSignal,
  onHeightChange,
  onSelect,
  onNew,
  onClose,
  onLeave,
  onExit,
}: TerminalPanelProps): ReactElement {
  // タブの右クリックのメニュー (開いている位置. null なら閉じている)
  const [menu, setMenu] = useState<{ id: number; x: number; y: number } | null>(null)
  // 出力を記録中のタブの ID と、記録するファイルのパス (ID は使い回さないので、閉じたタブの分が残っても害はない)
  const [logs, setLogs] = useState<Record<number, string>>({})

  /** タブの出力の記録を、始める (記録中なら止める). 失敗したら、ログに残す. */
  const toggleLog = (id: number): void => {
    if (logs[id] !== undefined) {
      setLogs((current) =>
        Object.fromEntries(Object.entries(current).filter(([key]) => Number(key) !== id)),
      )
      stopTerminalLog(id).catch((e) => log.error('Failed to stop recording the terminal', e))
      return
    }
    startTerminalLog(id)
      .then((path) => setLogs((current) => ({ ...current, [id]: path })))
      .catch((e) => log.error('Failed to start recording the terminal', e))
  }

  /** 上の縁を押したら、動かした分だけ、高さを変える. */
  const startDrag = (event: MouseEvent<HTMLDivElement>): void => {
    event.preventDefault()
    const startY = event.clientY
    const startHeight = height
    const move = (e: globalThis.MouseEvent): void => {
      const max = Math.floor(window.innerHeight * 0.8)
      onHeightChange(Math.min(max, Math.max(MIN_TERMINAL_HEIGHT, startHeight + startY - e.clientY)))
    }
    const up = (): void => {
      window.removeEventListener('mousemove', move)
      window.removeEventListener('mouseup', up)
    }
    window.addEventListener('mousemove', move)
    window.addEventListener('mouseup', up)
  }

  return (
    <div className="terminal-panel" style={{ height, display: visible ? 'flex' : 'none' }}>
      <div
        className="terminal-resizer"
        role="separator"
        aria-orientation="horizontal"
        onMouseDown={startDrag}
      />
      <div className="terminal-tabs" role="tablist">
        {ids.map((id) => (
          <span
            key={id}
            role="tab"
            aria-selected={id === activeId}
            className={id === activeId ? 'terminal-tab terminal-tab-current' : 'terminal-tab'}
            onClick={() => onSelect(id)}
            onContextMenu={(event) => {
              event.preventDefault()
              setMenu({ id, x: event.clientX, y: event.clientY })
            }}
          >
            {t('Terminal {n}', { n: String(id) })}
            {logs[id] !== undefined && (
              <span className="terminal-tab-recording" title={logs[id]}>
                ●
              </span>
            )}
            <button
              className="terminal-tab-close"
              title={t('Close terminal')}
              onClick={(event) => {
                event.stopPropagation()
                onClose(id)
              }}
            >
              ×
            </button>
          </span>
        ))}
        <button className="terminal-tab-new" title={t('New terminal')} onClick={onNew}>
          +
        </button>
      </div>
      {menu !== null && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onClose={() => setMenu(null)}
          items={[
            { label: t('Open new tab'), onSelect: onNew },
            {
              label: logs[menu.id] === undefined ? t('Start logging') : t('Stop logging'),
              onSelect: () => toggleLog(menu.id),
            },
          ]}
        />
      )}
      {ids.map((id) => (
        <TerminalView
          key={id}
          id={id}
          getCwd={getCwd}
          visible={visible && id === activeId}
          focusSignal={id === activeId ? focusSignal : 0}
          onLeave={onLeave}
          onExit={() => onExit(id)}
        />
      ))}
    </div>
  )
}
