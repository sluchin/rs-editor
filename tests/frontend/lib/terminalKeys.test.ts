import { describe, it, expect, vi } from 'vitest'
import { createKeyHandler } from '@/lib/terminalKeys'

function key(init: KeyboardEventInit & { key: string }, type = 'keydown'): KeyboardEvent {
  return new KeyboardEvent(type, init)
}

function setup() {
  const send = vi.fn()
  const leave = vi.fn()
  return { send, leave, handler: createKeyHandler(send, leave) }
}

describe('terminalKeys', () => {
  it('ふつうのキーは、xterm に任せること', () => {
    const { handler, send, leave } = setup()
    expect(handler(key({ key: 'a' }))).toBe(true)
    expect(handler(key({ key: 'c', ctrlKey: true }))).toBe(true)
    expect(handler(key({ key: 'x', ctrlKey: true, shiftKey: true }))).toBe(true)
    expect(send).not.toHaveBeenCalled()
    expect(leave).not.toHaveBeenCalled()
  })

  it('キーを離すイベントは、xterm に任せ、待ちに入らないこと', () => {
    const { handler } = setup()
    expect(handler(key({ key: 'x', ctrlKey: true }, 'keyup'))).toBe(true)
    expect(handler(key({ key: 'o' }))).toBe(true)
  })

  it('C-x o で、エディタへ戻り、シェルには何も送らないこと', () => {
    const { handler, send, leave } = setup()
    expect(handler(key({ key: 'x', ctrlKey: true }))).toBe(false)
    expect(handler(key({ key: 'o' }))).toBe(false)
    expect(leave).toHaveBeenCalledOnce()
    expect(send).not.toHaveBeenCalled()
    // 戻ったあとの o は、ふつうのキー
    expect(handler(key({ key: 'o' }))).toBe(true)
  })

  it('C-x のあとに修飾キーだけを押しても、待ち続けること', () => {
    const { handler, leave } = setup()
    handler(key({ key: 'x', ctrlKey: true }))
    expect(handler(key({ key: 'Shift' }))).toBe(true)
    expect(handler(key({ key: 'o' }))).toBe(false)
    expect(leave).toHaveBeenCalledOnce()
  })

  it('C-x のあとに o 以外のキーなら、C-x をシェルへ送ってから、そのキーを任せること', () => {
    const { handler, send, leave } = setup()
    handler(key({ key: 'x', ctrlKey: true }))
    expect(handler(key({ key: 'a' }))).toBe(true)
    expect(send).toHaveBeenCalledWith('\x18')
    expect(leave).not.toHaveBeenCalled()
    // Ctrl を押したままの o (C-x C-o) も、戻らない
    handler(key({ key: 'x', ctrlKey: true }))
    expect(handler(key({ key: 'o', ctrlKey: true }))).toBe(true)
    expect(send).toHaveBeenCalledTimes(2)
    expect(leave).not.toHaveBeenCalled()
  })
})
