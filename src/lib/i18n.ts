/**
 * 画面の文字列の多言語化. 元の文字列は英語で、キーも英語の文字列にする.
 * 言語は、バックエンドが環境変数 (`LC_ALL`、`LC_MESSAGES`、`LANG`)、無ければ OS の表示言語から決める. 取れなければ、`navigator.language` を使う.
 * 翻訳が無い言語と、翻訳が無い文字列は、英語のまま出す.
 * (Lisp の docstring の翻訳は、`po/*.po`.)
 */

import { invoke } from '@tauri-apps/api/core'

/** 翻訳の表 (英語の文字列から、その言語の文字列へ). */
type Catalog = Record<string, string>

/** 日本語. */
const JA: Catalog = {
  'New tab': '新しいタブ',
  'Show project tree': 'プロジェクトツリー表示',
  'Show tab bar': 'タブ表示',
  'Show terminal': 'ターミナル表示',
  'About {name}': '{name} について',
  Close: '閉じる',
  'Version {version} is available': '新しい版 {version} があります',
  'Version {version} will be installed when you quit': '{version} は、終了するときに入れ替えます',
  'Could not download version {version}': '{version} をダウンロードできませんでした',
  Update: '更新する',
  'Downloading...': 'ダウンロード中...',
  'Open the release page': 'リリースページを開く',
  'Notify about updates': '更新の通知',
  'Check for updates': '更新を確認',
  'No updates found': '新しい版はありません',
  'Could not check for updates': '更新を確認できませんでした',
  'Set as project root': 'プロジェクトルートに設定',
  'Parent directory': '1 つ上のディレクトリ',
  'No terminal: open it and start the agent first':
    'ターミナルがありません。開いて、エージェントを起動してください',
  'Open file': 'ファイルを開く',
  'Open new tab': 'タブを開く',
  'Start logging': 'ログを開始',
  'Stop logging': 'ログを停止',
  'Copy file name': 'ファイル名をコピー',
  'Copy full path': 'フルパスをコピー',
  Terminal: 'ターミナル',
  'Set title': 'タイトルを設定',
  Title: 'タイトル',
  'New terminal': '新しいターミナル',
  'Close terminal': 'ターミナルを閉じる',
  'Close tab': 'タブを閉じる',
  'Open viewer': 'ビューアを開く',
  'Close viewer': 'ビューアを閉じる',
  'Document viewer': '文書のビューア',
  Menu: 'メニュー',
  Project: 'プロジェクト',
  'New file': '新しいファイル',
  Refresh: '再読み込み',
  'Could not start the shell: {error}': '起動に失敗しました: {error}',
  'Could not open a pseudo terminal: {error}': '疑似端末を作れません: {error}',
  'Could not start the program ({program}): {error}':
    'プログラムを起動できません ({program}): {error}',
  'Could not read the output: {error}': '出力を読めません: {error}',
  'Could not write the input: {error}': '入力を書けません: {error}',
  'Could not resize the terminal: {error}': '大きさを変えられません: {error}',
  'The pseudo terminal is not running: {id}': '疑似端末が起動していません: {id}',
  'The shell {name} was not found': 'シェル {name} が見つかりません',
  'The shell {name} was not found (found: {found})':
    'シェル {name} が見つかりません (見つかったもの: {found})',
  'No such file or directory': 'ファイルかディレクトリがありません',
  'Permission denied': '権限がありません',
  'File exists': 'すでにあります',
  'Is a directory': 'ディレクトリです',
  'Not a directory': 'ディレクトリではありません',
  'Directory not empty': 'ディレクトリが空ではありません',
  'Read-only file system': '読み取り専用のファイルシステムです',
  'No space left on device': '空き容量がありません',
  'Invalid argument': '引数が正しくありません',
  'File name too long': 'ファイルの名前が長すぎます',
}

/** 言語ごとの翻訳の表. */
const CATALOGS: Record<string, Catalog> = { ja: JA }

/**
 * ロケール (`ja-JP` など) から、言語 (`ja`) を取り出します.
 *
 * @param locale - ロケール. 無ければ英語.
 * @returns 言語の符号 (小文字).
 */
export function languageOf(locale: string | undefined): string {
  return (locale ?? 'en').split(/[-_]/)[0].toLowerCase()
}

let current = languageOf(navigator.language)

/**
 * 使う言語を決めます.
 *
 * @param language - 言語の符号 (`ja`, `en` など).
 */
export function setLanguage(language: string): void {
  current = language
}

/**
 * 使っている言語を返します.
 *
 * @returns 言語の符号.
 */
export function getLanguage(): string {
  return current
}

/**
 * 文字列を、使っている言語にします. 翻訳が無ければ、元の (英語の) 文字列です.
 * 文字列の中の `{名前}` は、`values` の値に替えます.
 *
 * @param text - 英語の文字列.
 * @param values - `{名前}` に入れる値.
 * @returns 翻訳した文字列.
 */
export function t(text: string, values: Record<string, string> = {}): string {
  const translated = CATALOGS[current]?.[text] ?? text
  return translated.replace(/\{(\w+)\}/g, (match, name: string) => values[name] ?? match)
}

/**
 * ファイル操作の失敗の文 (`パス: 理由 (os error 番号)`) の、理由を訳します.
 * 理由は OS が返す英語の文で、翻訳の表に無い理由は、そのまま返します. `: ` の無い文は、全体を理由として扱います.
 *
 * @param message - 失敗の文.
 * @returns 訳した文.
 */
export function translateError(message: string): string {
  const at = message.lastIndexOf(': ')
  const head = at < 0 ? '' : message.slice(0, at + 2)
  const tail = message.slice(head.length)
  const suffix = / \(os error \d+\)$/.exec(tail)?.[0] ?? ''
  const reason = tail.slice(0, tail.length - suffix.length)
  return `${head}${t(reason)}${suffix}`
}

/**
 * 値を含む英語の文 (バックエンドの失敗の文) を、使っている言語にします.
 * 翻訳の表の `{名前}` を含む文字列を型として照合して、値を入れ替えます. 合う型が無ければ、ファイル操作の失敗の文として扱います.
 *
 * @param message - バックエンドの失敗の文 (英語).
 * @returns 翻訳した文字列.
 */
export function translateMessage(message: string): string {
  const catalog = CATALOGS[current]
  if (catalog === undefined) return message
  for (const source of Object.keys(catalog)) {
    if (!source.includes('{')) continue
    const names: string[] = []
    const pattern = source
      .split(/\{(\w+)\}/)
      .map((part, index) => {
        if (index % 2 === 0) return part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
        names.push(part)
        return '([\\s\\S]*)'
      })
      .join('')
    const found = new RegExp(`^${pattern}$`).exec(message)
    if (found === null) continue
    const values = Object.fromEntries(
      names.map((name, index) => [name, translateError(found[index + 1])]),
    )
    return t(source, values)
  }
  return translateError(message)
}

/**
 * バックエンドから、環境変数か OS の設定で決めた言語を取って、使う言語にします. 取れなければ、`navigator.language` のままです.
 */
export async function initLanguage(): Promise<void> {
  try {
    const language = await invoke<string | null>('ui_language')
    if (language !== null) setLanguage(language)
  } catch {
    // 言語が取れなければ、ブラウザーの言語のまま使う
  }
}
