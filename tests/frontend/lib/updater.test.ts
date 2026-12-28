import { beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  getBundleType: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('@tauri-apps/api/app', () => ({ getBundleType: mocks.getBundleType }))

import { canInstall, downloadUpdate } from '../../../src/lib/updater'

describe('updater', () => {
  beforeEach(() => {
    vi.resetAllMocks()
  })

  it('パッケージから入れたアプリだけ, 入れ替えられる', async () => {
    mocks.getBundleType.mockResolvedValue('deb')
    expect(await canInstall()).toBe(true)
    mocks.getBundleType.mockResolvedValue(null)
    expect(await canInstall()).toBe(false)
  })

  it('ダウンロードをバックエンドに頼み, 失敗を伝える', async () => {
    mocks.invoke.mockResolvedValue(null)
    await downloadUpdate()
    expect(mocks.invoke).toHaveBeenCalledWith('download_update')
    mocks.invoke.mockRejectedValue('bad signature')
    await expect(downloadUpdate()).rejects.toBe('bad signature')
  })
})
