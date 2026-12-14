import { describe, it, expect, vi } from 'vitest'

vi.mock('@tauri-apps/api/app', () => ({
  getName: vi.fn(async () => 'rseditor'),
  getVersion: vi.fn(async () => '0.1.0'),
}))

import { getAppInfo, LICENSE, REPOSITORY } from '@/lib/appInfo'

describe('appInfo', () => {
  it('名前とバージョンを読み、ライセンスとリポジトリの定数を持つこと', async () => {
    expect(await getAppInfo()).toEqual({ name: 'rseditor', version: '0.1.0' })
    expect(LICENSE).toBe('GPL-3.0-or-later')
    expect(REPOSITORY).toBe('https://github.com/sluchin/rs-editor')
  })
})
