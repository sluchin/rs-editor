/**
 * 画面の下のターミナル (xterm.js). シェルを疑似端末の中で動かし、エディタの下に置く. 上の縁を、ドラッグして高さを変えられる.
 */

import { useEffect, useRef } from 'react'
import type { MouseEvent, ReactElement } from 'react'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import log from 'loglevel'
import { t } from '../lib/i18n'
import { createKeyHandler } from '../lib/terminalKeys'
import { MIN_TERMINAL_HEIGHT } from '../lib/terminalState'
import {
  onTerminalExit,
  onTerminalOutput,
  resizeTerminal,
  startTerminal,
  stopTerminal,
  writeTerminal,
} from '../lib/terminalApi'
import '@xterm/xterm/css/xterm.css'
import '../styles/Terminal.css'

/** {@link TerminalPanel} の引数. */
export interface TerminalPanelProps {
  /** 疑似端末の ID. 動いているあいだ、変えない. */
  id: number
  /** シェルを起動するディレクトリを返す関数 (起動のときに 1 回だけ呼ぶ). */
  getCwd: () => string
  /** 高さ (px). */
  height: number
  /** 出しているか. 隠していても、シェルは動かしたままにする. */
  visible: boolean
  /** フォーカスを移す頼みの数 (増えるたびに、端末へフォーカスを移す). */
  focusSignal: number
  /** 高さをドラッグで変えたときに、新しい高さで呼ぶ. */
  onHeightChange: (height: number) => void
  /** `C-x o` でエディタへ戻るときに呼ぶ. */
  onLeave: () => void
  /** 疑似端末の中のプロセスが終了したときに呼ぶ. */
  onExit: () => void
}

/**
 * CSS の変数の値を返します.
 *
 * @param name - 変数の名前 (`--background` など).
 * @returns 値 (前後の空白は除く).
 */
function cssVariable(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim()
}

/**
 * ターミナルの端末を作って、疑似端末とつなぎます. 出しているあいだ、端末の大きさと疑似端末の大きさを合わせます.
 *
 * @param props - {@link TerminalPanelProps}.
 * @returns ターミナルの要素.
 */
export default function TerminalPanel({
  id,
  getCwd,
  height,
  visible,
  focusSignal,
  onHeightChange,
  onLeave,
  onExit,
}: TerminalPanelProps): ReactElement {
  const containerRef = useRef<HTMLDivElement>(null)
  const terminalRef = useRef<Terminal | null>(null)
  const refitRef = useRef<(() => void) | null>(null)
  const onLeaveRef = useRef(onLeave)
  const onExitRef = useRef(onExit)
  const getCwdRef = useRef(getCwd)
  useEffect(() => {
    getCwdRef.current = getCwd
    onLeaveRef.current = onLeave
    onExitRef.current = onExit
  })

  useEffect(() => {
    const container = containerRef.current as HTMLDivElement
    const terminal = new Terminal({
      fontFamily: cssVariable('--font-family') || 'monospace',
      fontSize: parseFloat(cssVariable('--font-size')) || 14,
      theme: {
        background: cssVariable('--background') || '#ffffff',
        foreground: cssVariable('--foreground') || '#000000',
        cursor: cssVariable('--foreground') || '#000000',
      },
      cursorBlink: true,
    })
    const fit = new FitAddon()
    terminal.loadAddon(fit)
    terminal.open(container)
    terminalRef.current = terminal
    terminal.attachCustomKeyEventHandler(
      createKeyHandler(
        (data) => {
          writeTerminal(id, data).catch((e) => log.error('write_terminal failed', e))
        },
        () => onLeaveRef.current(),
      ),
    )

    // 開発時の StrictMode では、作成と破棄が続けて起きる. 破棄のあとに届いた結果は捨てる.
    let disposed = false
    const unlisteners: Array<() => void> = []
    const keep = (unlisten: () => void): void => {
      if (disposed) unlisten()
      else unlisteners.push(unlisten)
    }
    const input = terminal.onData((data) => {
      writeTerminal(id, data).catch((e) => log.error('write_terminal failed', e))
    })
    // 出力を取りこぼさないよう、受け取りの登録をしてから、シェルを起動する.
    Promise.all([
      onTerminalOutput(id, (text) => terminal.write(text)).then(keep),
      onTerminalExit(id, () => onExitRef.current()).then(keep),
    ])
      .then(() => {
        if (!disposed) {
          fit.fit()
          return startTerminal(id, terminal.rows, terminal.cols, getCwdRef.current())
        }
      })
      .catch((e) => {
        log.error('start_terminal failed', e)
        terminal.write(`\r\n[${t('Could not start the shell: {error}', { error: String(e) })}]\r\n`)
      })

    const refit = (): void => {
      fit.fit()
      resizeTerminal(id, terminal.rows, terminal.cols).catch((e) =>
        log.debug('resize_terminal failed', e),
      )
    }
    refitRef.current = refit
    const observer = new ResizeObserver(refit)
    observer.observe(container)

    return () => {
      disposed = true
      terminalRef.current = null
      refitRef.current = null
      observer.disconnect()
      input.dispose()
      unlisteners.forEach((unlisten) => unlisten())
      stopTerminal(id).catch((e) => log.debug('stop_terminal failed', e))
      terminal.dispose()
    }
  }, [id])

  // 出したら、大きさを合わせ直す (隠している間は、大きさが 0 のため)
  useEffect(() => {
    if (visible) refitRef.current?.()
  }, [visible, height])

  useEffect(() => {
    if (focusSignal > 0) terminalRef.current?.focus()
  }, [focusSignal])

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
      <div ref={containerRef} className="terminal-view" />
    </div>
  )
}
