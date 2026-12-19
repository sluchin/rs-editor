import { describe, it, expect, vi, beforeEach } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  onTerminalExit,
  onTerminalOutput,
  resizeTerminal,
  startTerminal,
  startTerminalLog,
  stopTerminal,
  stopTerminalLog,
  writeTerminal,
} from '@/lib/terminalApi'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))

describe('terminalApi', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.mocked(invoke).mockResolvedValue(undefined)
  })

  it('コマンドを、名前と引数で呼ぶこと', async () => {
    await startTerminal(1, 24, 80, '/work')
    await writeTerminal(1, 'ls\r')
    await resizeTerminal(1, 30, 100)
    await stopTerminal(1)
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ['start_terminal', { id: 1, rows: 24, cols: 80, cwd: '/work' }],
      ['write_terminal', { id: 1, data: 'ls\r' }],
      ['resize_terminal', { id: 1, rows: 30, cols: 100 }],
      ['stop_terminal', { id: 1 }],
    ])
  })

  it('ログの記録を、始めるとパスを返し、止めること', async () => {
    vi.mocked(invoke).mockResolvedValueOnce('/data/terminal-1.log')
    expect(await startTerminalLog(1)).toBe('/data/terminal-1.log')
    await stopTerminalLog(1)
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ['start_terminal_log', { id: 1 }],
      ['stop_terminal_log', { id: 1 }],
    ])
  })

  it('出力と終了は、自分の ID のものだけを受けること', async () => {
    const unlisten = vi.fn()
    const handlers: Record<string, (e: { payload: unknown }) => void> = {}
    vi.mocked(listen).mockImplementation(((
      name: string,
      handler: (e: { payload: unknown }) => void,
    ) => {
      handlers[name] = handler
      return Promise.resolve(unlisten)
    }) as unknown as typeof listen)
    const output = vi.fn()
    const exit = vi.fn()
    expect(await onTerminalOutput(2, output)).toBe(unlisten)
    await onTerminalExit(2, exit)
    handlers['terminal-output']({ payload: { id: 1, data: 'other' } })
    handlers['terminal-output']({ payload: { id: 2, data: 'mine' } })
    handlers['terminal-exit']({ payload: { id: 1 } })
    handlers['terminal-exit']({ payload: { id: 2 } })
    expect(output.mock.calls).toEqual([['mine']])
    expect(exit).toHaveBeenCalledOnce()
  })
})
