import { beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  getBundleType: vi.fn(),
  check: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('@tauri-apps/api/app', () => ({ getBundleType: mocks.getBundleType }))
vi.mock('@tauri-apps/plugin-updater', () => ({ check: mocks.check }))

import { canInstall, downloadUpdate, installPending } from '../../../src/lib/updater'

describe('updater', () => {
  const update = { download: vi.fn(), install: vi.fn() }

  beforeEach(() => {
    vi.resetAllMocks()
    mocks.check.mockResolvedValue(update)
  })

  it('パッケージから入れたアプリだけ, 入れ替えられる', async () => {
    mocks.getBundleType.mockResolvedValue('deb')
    expect(await canInstall()).toBe(true)
    mocks.getBundleType.mockResolvedValue(null)
    expect(await canInstall()).toBe(false)
  })

  it('ダウンロードした更新を, 後始末の後に 1 回だけ入れ替える', async () => {
    const order: string[] = []
    mocks.invoke.mockImplementation(async (name: string) => void order.push(name))
    update.install.mockImplementation(async () => void order.push('install'))
    await downloadUpdate()
    expect(update.download).toHaveBeenCalled()
    expect(order).toEqual([])

    await installPending()
    await installPending()
    expect(order).toEqual(['prepare_exit', 'install'])
    expect(update.install).toHaveBeenCalledWith({ restartAfterInstall: false })
  })

  it('更新が無いときと, ダウンロードの失敗では, 入れ替えない', async () => {
    mocks.check.mockResolvedValue(null)
    await expect(downloadUpdate()).rejects.toThrow('No update')
    mocks.check.mockResolvedValue(update)
    update.download.mockRejectedValue(new Error('bad signature'))
    await expect(downloadUpdate()).rejects.toThrow('bad signature')
    await installPending()
    expect(update.install).not.toHaveBeenCalled()
  })

  it('入れ替えの失敗は, 終了を止めない', async () => {
    await downloadUpdate()
    update.install.mockRejectedValue(new Error('denied'))
    await expect(installPending()).resolves.toBeUndefined()
  })
})
