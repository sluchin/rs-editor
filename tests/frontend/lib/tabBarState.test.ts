import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { loadTabBarVisible, saveTabBarVisible } from '@/lib/tabBarState'

describe('tabBarState', () => {
  beforeEach(() => localStorage.clear())
  afterEach(() => vi.restoreAllMocks())

  it('保存が無ければ隠し、保存した状態を読むこと', () => {
    expect(loadTabBarVisible()).toBe(false)
    saveTabBarVisible(true)
    expect(loadTabBarVisible()).toBe(true)
    saveTabBarVisible(false)
    expect(loadTabBarVisible()).toBe(false)
  })

  it('保存先が使えなくても失敗しないこと', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('denied')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('denied')
    })
    expect(loadTabBarVisible()).toBe(false)
    expect(() => saveTabBarVisible(false)).not.toThrow()
  })
})
