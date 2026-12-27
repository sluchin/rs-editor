/**
 * 新しいリリースを, アプリの中でダウンロードして入れ替える (Tauri の updater).
 *
 * 署名は, ダウンロードのときに `tauri.conf.json` の公開鍵で確かめる. 入れ替えは, エディタを
 * 終えるときに行う (Windows では, 入れ替えがアプリを終わらせるので, 編集中の本文を失わないため).
 */
import { invoke } from '@tauri-apps/api/core'
import { getBundleType } from '@tauri-apps/api/app'
import { check, type Update } from '@tauri-apps/plugin-updater'
import log from 'loglevel'

/** ダウンロードを終えて, 入れ替えを待っている更新. */
let pending: Update | null = null

/**
 * アプリの中で入れ替えられるかを調べます.
 *
 * @returns インストーラーやパッケージから入れたアプリなら `true`. 自分でビルドした実行ファイルなら `false`.
 */
export async function canInstall(): Promise<boolean> {
  return Boolean(await getBundleType())
}

/**
 * 新しいリリースをダウンロードして, 署名を確かめます. 入れ替えは, エディタを終えるときに行います.
 *
 * @throws 更新が見つからないとき, ダウンロードできないとき, 署名が合わないとき.
 */
export async function downloadUpdate(): Promise<void> {
  const update = await check()
  if (update === null) throw new Error('No update is available')
  await update.download()
  pending = update
}

/** ダウンロードした更新があれば, 入れ替えます. 失敗しても, 終了は止めません. */
export async function installPending(): Promise<void> {
  if (pending === null) return
  const update = pending
  pending = null
  try {
    // Windows では, install がアプリを終わらせるので, 終了のときの後始末を先に行う
    await invoke('prepare_exit')
    await update.install({ restartAfterInstall: false })
  } catch (e) {
    log.error('update install failed', e)
  }
}
