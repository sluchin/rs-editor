/**
 * ファイルとディレクトリ (ホームディレクトリ, ディレクトリの中, プロジェクトの根). バックエンド (Tauri のコマンド) に頼みます.
 */

import { invoke } from '@tauri-apps/api/core'

/**
 * ホームディレクトリを返します.
 *
 * @returns ホームディレクトリのパス.
 */
export async function getHomeDir(): Promise<string> {
  return await invoke<string>('home_dir')
}

/**
 * ディレクトリの中の名前を返します (ディレクトリには, 後ろに `/` が付く).
 *
 * @param path - ディレクトリのパス.
 * @returns 名前の順の, 名前.
 */
export async function listDirectory(path: string): Promise<string[]> {
  return await invoke<string[]>('list_directory', { path })
}

/** コードの一片 (色の付く所と, 付かない所). */
export interface CodeSegment {
  /** 文字. */
  text: string
  /** 種類の名前 (CSS のクラスは `cm-tok-<名前>`). 色が付かなければ null. */
  kind: string | null
}

/**
 * コードを, 言語に合わせた色付けで, 一片ずつに分けます.
 *
 * @param language - コードブロックの言語の名前 (` ```rust ` の `rust`).
 * @param text - コード.
 * @returns 続けて並べると `text` になる一片の並び. 知らない言語なら空.
 */
export async function highlightCode(language: string, text: string): Promise<CodeSegment[]> {
  return await invoke<CodeSegment[]>('highlight_code', { language, text })
}

/**
 * 画像のファイルを, `data:` の URL にして返します.
 *
 * @param path - 画像のファイルのパス.
 * @returns `data:image/...;base64,...`. 画像でないか, 読めなければ失敗する.
 */
export async function readImage(path: string): Promise<string> {
  return await invoke<string>('read_image', { path })
}

/**
 * プロジェクトの根 (`.git` のある, 上のディレクトリ. 無ければそのディレクトリ) を返します.
 *
 * @param directory - ディレクトリ.
 * @returns プロジェクトの根.
 */
export async function projectRoot(directory: string): Promise<string> {
  return await invoke<string>('project_root', { directory })
}

/** git の状態 (ツリーの色). */
export type GitState = 'modified' | 'added' | 'untracked' | 'deleted' | 'conflict'

/**
 * プロジェクトの根の下の, git の状態を返します.
 *
 * @param root - プロジェクトの根.
 * @returns 絶対パスと状態. git のリポジトリでなければ空.
 */
export async function gitStatus(root: string): Promise<Record<string, GitState>> {
  return await invoke<Record<string, GitState>>('git_status', { root })
}

/**
 * ファイルかディレクトリを作ります (同じ名前があれば失敗する).
 *
 * @param path - 作るパス.
 * @param directory - ディレクトリを作るなら真, 空のファイルを作るなら偽.
 */
export async function createPath(path: string, directory: boolean): Promise<void> {
  await invoke('create_path', { path, directory })
}

/**
 * ファイルかディレクトリの名前を変えます (変え先に同じ名前があれば失敗する).
 *
 * @param from - 今のパス.
 * @param to - 変えたあとのパス.
 */
export async function renamePath(from: string, to: string): Promise<void> {
  await invoke('rename_path', { from, to })
}

/**
 * ファイルか, ディレクトリ (中身ごと) を消します.
 *
 * @param path - 消すパス.
 */
export async function deletePath(path: string): Promise<void> {
  await invoke('delete_path', { path })
}
