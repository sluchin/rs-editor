import { useEffect, useState, type ReactElement } from 'react'
import { getVersion } from '@tauri-apps/api/app'
import { openUrl } from '@tauri-apps/plugin-opener'
import log from 'loglevel'
import { t } from '../lib/i18n'
import { dismissUpdate, findUpdate, type Update } from '../lib/updateCheck'
import { canInstall, downloadUpdate } from '../lib/updater'

/** ダウンロードの状態. */
type Phase = 'idle' | 'downloading' | 'ready' | 'failed'

/** {@link UpdateNotice} の引数. */
export interface UpdateNoticeProps {
  /** 新しいリリースを調べるか (「≡」のメニューの「更新の通知」). */
  enabled: boolean
}

/**
 * 新しいリリースがあるときに, 知らせを表示するコンポーネント.
 *
 * @param props - {@link UpdateNoticeProps}.
 * @returns 知らせ. 新しいリリースが無ければ `null`.
 */
export default function UpdateNotice({ enabled }: UpdateNoticeProps): ReactElement | null {
  const [update, setUpdate] = useState<Update | null>(null)
  const [installable, setInstallable] = useState(false)
  const [phase, setPhase] = useState<Phase>('idle')

  useEffect(() => {
    if (!enabled) return
    getVersion()
      .then((version) => findUpdate(version))
      .then(setUpdate)
      // 通信できないときは, 知らせない
      .catch((e) => log.debug('update check failed', e))
    canInstall()
      .then(setInstallable)
      .catch((e) => log.debug('bundle type failed', e))
  }, [enabled])

  const download = () => {
    setPhase('downloading')
    downloadUpdate()
      .then(() => setPhase('ready'))
      .catch((e) => {
        log.error('update download failed', e)
        setPhase('failed')
      })
  }

  if (!enabled || update === null) return null
  return (
    <div role="status" className="update-notice">
      <span>
        {phase === 'ready'
          ? t('Version {version} will be installed when you quit', { version: update.tag })
          : phase === 'failed'
            ? t('Could not download version {version}', { version: update.tag })
            : t('Version {version} is available', { version: update.tag })}
      </span>
      {installable && phase !== 'ready' && (
        <button type="button" disabled={phase === 'downloading'} onClick={download}>
          {phase === 'downloading' ? t('Downloading...') : t('Update')}
        </button>
      )}
      <button
        type="button"
        onClick={() => void openUrl(update.url).catch((e) => log.error('open_url failed', e))}
      >
        {t('Open the release page')}
      </button>
      <button
        type="button"
        onClick={() => {
          // ダウンロードした後は, 知らせだけを消す (入れ替えは, 終わるときに行う)
          if (phase !== 'ready') dismissUpdate(update.tag)
          setUpdate(null)
        }}
      >
        {t('Close')}
      </button>
    </div>
  )
}
