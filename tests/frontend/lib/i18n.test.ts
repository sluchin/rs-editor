import { describe, it, expect, afterEach } from 'vitest'
import { getLanguage, languageOf, setLanguage, t } from '@/lib/i18n'

describe('i18n', () => {
  afterEach(() => setLanguage('ja'))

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
})
