/**
 * フロントエンドの入口. ログを設定して, アプリの画面 ({@link App}) を描きます.
 */

import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import './index.css'
import { initLanguage } from './lib/i18n'
import { setupLogging } from './lib/logForwarder'

// バックエンドのログファイルにも残すため, 転送を設定して, レベルを決める (開発版はデバッグ, リリース版は情報).
setupLogging()

// WebView の標準の右クリックメニュー (再読み込みなど) は出さない. アプリのメニューは, それぞれの画面が出す.
document.addEventListener('contextmenu', (event) => event.preventDefault())

// 画面の文字列は、環境変数 (LC_ALL, LC_MESSAGES, LANG) の言語で出す. 決めてから描く
void initLanguage().then(() => {
  ReactDOM.createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  )
})
