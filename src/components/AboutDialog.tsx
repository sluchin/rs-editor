/**
 * 「〜について」のダイアログ. 名前, バージョン, ライセンス, リポジトリを出します.
 */

import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'
import { t } from '../lib/i18n'
import { LICENSE, REPOSITORY } from '../lib/appInfo'
import type { AppInfo } from '../lib/appInfo'

/** ダイアログの引数. */
interface AboutDialogProps {
  /** 名前とバージョン. */
  info: AppInfo
  /** 閉じるときに呼びます. */
  onClose: () => void
}

/**
 * 「〜について」のダイアログ. 「閉じる」, Esc, Enter, ダイアログの外を押すと閉じます.
 * 開いている間は、キーをエディタに送りません (ダイアログにフォーカスを置くため).
 *
 * @param props - 引数.
 * @returns ダイアログ.
 */
export default function AboutDialog({ info, onClose }: AboutDialogProps): ReactElement {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => ref.current?.focus(), [])
  return (
    <div className="about-backdrop" onMouseDown={onClose}>
      <div
        ref={ref}
        role="dialog"
        aria-label={t('About {name}', { name: info.name })}
        className="about-dialog"
        tabIndex={-1}
        onMouseDown={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          if (event.key === 'Escape' || event.key === 'Enter') onClose()
        }}
      >
        <h2>{info.name}</h2>
        <dl>
          <dt>Version</dt>
          <dd>{info.version}</dd>
          <dt>License</dt>
          <dd>{LICENSE}</dd>
          <dt>Repository</dt>
          <dd>{REPOSITORY}</dd>
        </dl>
        <button onClick={onClose}>{t('Close')}</button>
      </div>
    </div>
  )
}
