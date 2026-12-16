/**
 * タブの行を出しているかを、次の起動まで覚えます.
 * 保存先 (localStorage) が使えないときは、覚えないだけで、失敗しません.
 */

const KEY = 'rseditor.tabBar.visible'

/**
 * 保存した、タブの行の表示を返します.
 *
 * @returns 出していたとき (または、保存が無いとき) は true.
 */
export function loadTabBarVisible(): boolean {
  try {
    return localStorage.getItem(KEY) !== 'false'
  } catch {
    return true
  }
}

/**
 * タブの行の表示を保存します.
 *
 * @param visible - 出しているとき true.
 */
export function saveTabBarVisible(visible: boolean): void {
  try {
    localStorage.setItem(KEY, String(visible))
  } catch {
    // 保存できなくても、動きは変わらない
  }
}
