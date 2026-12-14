import { getName, getVersion } from '@tauri-apps/api/app'

/** アプリの名前とバージョン. */
export interface AppInfo {
  /** アプリの名前. */
  name: string
  /** バージョン. */
  version: string
}

/** ライセンスの名前. */
export const LICENSE = 'GPL-3.0-or-later'

/** リポジトリの URL. */
export const REPOSITORY = 'https://github.com/sluchin/rs-editor'

/**
 * アプリの名前とバージョンを読みます.
 *
 * @returns 名前とバージョン (`tauri.conf.json` の値).
 */
export async function getAppInfo(): Promise<AppInfo> {
  const [name, version] = await Promise.all([getName(), getVersion()])
  return { name, version }
}
