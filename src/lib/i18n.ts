/**
 * 画面の文字列の多言語化. 元の文字列は英語で、キーも英語の文字列にする. 言語は、ブラウザーの言語
 * (`navigator.language`) から決め、翻訳が無い言語と、翻訳が無い文字列は、英語のまま出す.
 * (Lisp の docstring の翻訳は、`po/*.po`.)
 */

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
  'Set as project root': 'プロジェクトルートに設定',
  'Open file': 'ファイルを開く',
  'Open new tab': 'タブを開く',
  'Copy file name': 'ファイル名をコピー',
  'Copy full path': 'フルパスをコピー',
  'Terminal {n}': 'ターミナル {n}',
  'New terminal': '新しいターミナル',
  'Close terminal': 'ターミナルを閉じる',
  'Close tab': 'タブを閉じる',
  Menu: 'メニュー',
  Project: 'プロジェクト',
  'New file': '新しいファイル',
  Refresh: '再読み込み',
  'Could not start the shell: {error}': '起動に失敗しました: {error}',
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
