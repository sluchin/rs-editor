import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import {
  DEFAULT_TERMINAL_HEIGHT,
  loadTerminalHeight,
  loadTerminalVisible,
  saveTerminalHeight,
  saveTerminalVisible,
} from '@/lib/terminalState'

describe('terminalState', () => {
  beforeEach(() => localStorage.clear())
  afterEach(() => vi.restoreAllMocks())

  it('表示は、保存が無ければ隠し、保存した状態を読むこと', () => {
    expect(loadTerminalVisible()).toBe(false)
    saveTerminalVisible(true)
    expect(loadTerminalVisible()).toBe(true)
    saveTerminalVisible(false)
    expect(loadTerminalVisible()).toBe(false)
  })

  it('高さを保存して読み、数でない値や小さすぎる値は、既定にすること', () => {
    expect(loadTerminalHeight()).toBe(DEFAULT_TERMINAL_HEIGHT)
    saveTerminalHeight(300)
    expect(loadTerminalHeight()).toBe(300)
    localStorage.setItem('rseditor.terminal.height', 'abc')
    expect(loadTerminalHeight()).toBe(DEFAULT_TERMINAL_HEIGHT)
    localStorage.setItem('rseditor.terminal.height', '10')
    expect(loadTerminalHeight()).toBe(DEFAULT_TERMINAL_HEIGHT)
  })

  it('保存先が使えなくても失敗しないこと', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('denied')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('denied')
    })
    expect(loadTerminalVisible()).toBe(false)
    expect(loadTerminalHeight()).toBe(DEFAULT_TERMINAL_HEIGHT)
    expect(() => saveTerminalVisible(true)).not.toThrow()
    expect(() => saveTerminalHeight(300)).not.toThrow()
  })
})
