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
  'Open the release page': 'リリースページを開く',
  'Notify about updates': '更新の通知',
  'Set as project root': 'プロジェクトルートに設定',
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
