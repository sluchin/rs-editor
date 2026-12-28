/**
 * 新しいリリースを, アプリの中でダウンロードして入れ替える (Tauri の updater).
 *
 * ダウンロードと署名の確認, 入れ替えは, バックエンド (`src-tauri/src/updater.rs`) が行う.
 */
import { invoke } from '@tauri-apps/api/core'
import { getBundleType } from '@tauri-apps/api/app'

/**
 * アプリの中で入れ替えられるかを調べます.
 *
 * @returns インストーラーやパッケージから入れたアプリなら `true`. 自分でビルドした実行ファイルなら `false`.
 */
export async function canInstall(): Promise<boolean> {
  return Boolean(await getBundleType())
}

/**
 * 新しいリリースをダウンロードして, 署名を確かめます. 入れ替えは, アプリが終わるときにバックエンドが行います.
 *
 * @throws 更新が見つからないとき, ダウンロードできないとき, 署名が合わないとき.
 */
export async function downloadUpdate(): Promise<void> {
  await invoke('download_update')
}
