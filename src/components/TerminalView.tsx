/**
 * ターミナルの 1 つの画面 (xterm.js). シェルを疑似端末の中で動かす. 隠していても、シェルは動かしたままにする.
 */

import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import log from 'loglevel'
import { t, translateMessage } from '../lib/i18n'
import { createKeyHandler } from '../lib/terminalKeys'
import {
  onTerminalExit,
  onTerminalOutput,
  resizeTerminal,
  startTerminal,
  stopTerminal,
  writeTerminal,
} from '../lib/terminalApi'
import '@xterm/xterm/css/xterm.css'

/** {@link TerminalView} の引数. */
export interface TerminalViewProps {
  /** 疑似端末の ID. 動いているあいだ、変えない. */
  id: number
  /** シェルを起動するディレクトリ (プロジェクトの根) を返す関数 (起動のときに 1 回だけ呼ぶ). */
  getCwd: () => Promise<string>
  /** 出しているか (選んでいるタブで、パネルも出しているとき). 隠していても、シェルは動かしたままにする. */
  visible: boolean
  /** フォーカスを移す頼みの数 (増えるたびに、端末へフォーカスを移す). */
  focusSignal: number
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
 * @param props - {@link TerminalViewProps}.
 * @returns ターミナルの要素.
 */
export default function TerminalView({
  id,
  getCwd,
  visible,
  focusSignal,
  onLeave,
  onExit,
}: TerminalViewProps): ReactElement {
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
          return getCwdRef.current().then((cwd) => {
            if (!disposed) return startTerminal(id, terminal.rows, terminal.cols, cwd)
          })
        }
      })
      .catch((e) => {
        log.error('start_terminal failed', e)
        terminal.write(
          `\r\n[${t('Could not start the shell: {error}', { error: translateMessage(String(e)) })}]\r\n`,
        )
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
  }, [visible])

  useEffect(() => {
    if (focusSignal > 0) terminalRef.current?.focus()
  }, [focusSignal])

  return (
    <div
      ref={containerRef}
      className="terminal-view"
      style={{ display: visible ? 'block' : 'none' }}
    />
  )
}
