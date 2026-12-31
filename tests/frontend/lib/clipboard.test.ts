import { describe, it, expect, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { readClipboard } from '@/lib/clipboard'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

describe('readClipboard', () => {
  it('アプリで読み, 読めなければ WebView で読み, それも失敗なら null にすること', async () => {
    const readText = vi.fn().mockResolvedValue('web')
    Object.defineProperty(navigator, 'clipboard', { value: { readText }, configurable: true })
    vi.mocked(invoke).mockResolvedValueOnce('app').mockResolvedValue(null)
    expect(await readClipboard()).toBe('app')
    expect(await readClipboard()).toBe('web')
    readText.mockRejectedValue(new Error('denied'))
    expect(await readClipboard()).toBeNull()
  })
})
