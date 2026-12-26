import { describe, it, expect, afterEach, vi } from 'vitest'
import {
  getLanguage,
  languageOf,
  setLanguage,
  t,
  translateError,
  translateMessage,
} from '@/lib/i18n'

vi.mock('@tauri-apps/api/core')

describe('i18n', () => {
  afterEach(() => setLanguage('ja'))

  it('値を含むバックエンドの文を、型として照合して訳すこと', () => {
    setLanguage('ja')
    expect(
      translateMessage('Could not start the program (/no/sh): Permission denied (os error 13)'),
    ).toBe('プログラムを起動できません (/no/sh): 権限がありません (os error 13)')
    expect(translateMessage('The shell ucrt64 was not found (found: msys2)')).toBe(
      'シェル ucrt64 が見つかりません (見つかったもの: msys2)',
    )
    // 合う型が無ければ、ファイル操作の失敗の文として訳す
    expect(translateMessage('/a: File exists')).toBe('/a: すでにあります')
    setLanguage('en')
    expect(translateMessage('The shell ucrt64 was not found')).toBe(
      'The shell ucrt64 was not found',
    )
  })

  it('ロケールから、言語を取り出すこと (無ければ英語)', () => {
    expect(languageOf('ja-JP')).toBe('ja')
    expect(languageOf('en_US')).toBe('en')
    expect(languageOf('FR')).toBe('fr')
    expect(languageOf(undefined)).toBe('en')
  })

  it('日本語なら翻訳し、{名前} に値を入れること', () => {
    setLanguage('ja')
    expect(getLanguage()).toBe('ja')
    expect(t('New tab')).toBe('新しいタブ')
    expect(t('About {name}', { name: 'rseditor' })).toBe('rseditor について')
  })

  it('翻訳が無い言語と、翻訳が無い文字列は、英語のまま出すこと', () => {
    setLanguage('en')
    expect(t('New tab')).toBe('New tab')
    expect(t('About {name}', { name: 'rseditor' })).toBe('About rseditor')
    setLanguage('ja')
    expect(t('No such text')).toBe('No such text')
    // 値が足りない {名前} は、そのまま残す
    expect(t('Hello {who}')).toBe('Hello {who}')
  })

  it('失敗の文の理由を訳すこと (os error の番号は残す)', () => {
    setLanguage('ja')
    expect(translateError('/a/b: File exists')).toBe('/a/b: すでにあります')
    expect(translateError('/a: b/c: Permission denied (os error 13)')).toBe(
      '/a: b/c: 権限がありません (os error 13)',
    )
    // 知らない理由と, 理由の無い文は, そのまま
    expect(translateError('/a: Something else')).toBe('/a: Something else')
    expect(translateError('boom')).toBe('boom')
    // パスの無い文は, 全体が理由
    expect(translateError('No such file or directory (os error 2)')).toBe(
      'ファイルかディレクトリがありません (os error 2)',
    )
    setLanguage('en')
    expect(translateError('/a: File exists')).toBe('/a: File exists')
  })

  it('バックエンドの言語を使うこと (取れなければ、そのまま)', async () => {
    // 試験の準備 (setup.ts) が先に読んだ i18n は、本物の invoke を持つので、読み直す
    vi.resetModules()
    const core = await import('@tauri-apps/api/core')
    const fresh = await import('@/lib/i18n')
    vi.mocked(core.invoke).mockResolvedValueOnce('en')
    await fresh.initLanguage()
    expect(fresh.getLanguage()).toBe('en')
    expect(core.invoke).toHaveBeenCalledWith('ui_language')
    fresh.setLanguage('ja')
    // 環境変数が無ければ (Windows など), 今の言語のまま
    vi.mocked(core.invoke).mockResolvedValueOnce(null)
    await fresh.initLanguage()
    expect(fresh.getLanguage()).toBe('ja')
    vi.mocked(core.invoke).mockRejectedValueOnce(new Error('no backend'))
    await fresh.initLanguage()
    expect(fresh.getLanguage()).toBe('ja')
  })
})
