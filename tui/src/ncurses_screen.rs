//! ncurses の画面. 端末を相手にするので, 自動のテストはしない (カバレッジから除く).

use ncurses::*;

use rseditor_core::highlight::TokenKind;

use crate::screen::{token_pair, token_style, Frame, Screen};

/// ncurses の画面.
pub struct NcursesScreen {
    /// 色を使えるか (端末が色に対応していて, 色の対を作れたか).
    colors: bool,
    /// 端末が使える色の数.
    palette: i32,
    /// `M-x term` の飾りの色の対の番号 (前景と背景の色ごと. 出てきたときに作る).
    term_pairs: std::collections::HashMap<(i16, i16), i16>,
}

impl NcursesScreen {
    /// ncurses を始めます.
    ///
    /// # Arguments
    ///
    /// * `device` - 使う端末の装置 (`--terminal`). 無ければ, 標準入力と標準出力の端末.
    ///
    /// # Errors
    ///
    /// 端末でないとき, 装置を開けないとき.
    pub fn start(device: Option<&str>) -> Result<Self, String> {
        // UTF-8 の文字を使うために, 端末の文字の設定を使う
        let _ = setlocale(LcCategory::all, "");
        Self::open(device)?;
        raw();
        // RET (CR) を改行 (LF) に変えない (`C-j` と区別する)
        nonl();
        noecho();
        keypad(stdscr(), true);
        set_escdelay(25);
        let colors = Self::start_colors();
        Ok(NcursesScreen {
            colors,
            palette: if colors { COLORS() } else { 0 },
            term_pairs: Default::default(),
        })
    }

    /// 端末を開きます.
    #[cfg(unix)]
    fn open(device: Option<&str>) -> Result<(), String> {
        let Some(device) = device else {
            // SAFETY: ファイル記述子の種類を見るだけで, メモリは触らない
            if unsafe { libc::isatty(libc::STDIN_FILENO) } == 0 {
                return Err("standard input is not a tty".to_string());
            }
            initscr();
            return Ok(());
        };
        let failed = |error: std::io::Error| format!("{device}: {error}");
        let path = std::ffi::CString::new(device).map_err(|error| failed(error.into()))?;
        // 端末でないファイルを書き換えないよう, 開いてから種類を見る. 自分の制御端末にはしない
        // SAFETY: `path` は NUL で終わる文字列. 開いた記述子は, ncurses が終わりまで使うので閉じない
        let (input, output) = unsafe {
            let fd = libc::open(path.as_ptr(), libc::O_RDWR | libc::O_NOCTTY);
            if fd < 0 {
                return Err(failed(std::io::Error::last_os_error()));
            }
            if libc::isatty(fd) == 0 {
                libc::close(fd);
                return Err(format!("{device}: not a tty"));
            }
            let input = libc::fdopen(fd, c"r".as_ptr());
            let output = libc::fdopen(libc::dup(fd), c"w".as_ptr());
            (input, output)
        };
        if input.is_null() || output.is_null() {
            return Err(failed(std::io::Error::last_os_error()));
        }
        // 端末の種類は, 環境変数 `TERM` から決まる
        match newterm(None, output.cast(), input.cast()) {
            Ok(screen) if !screen.is_null() => Ok(()),
            _ => Err(format!("{device}: could not initialize the terminal")),
        }
    }

    /// 起動した端末だけを使えます.
    #[cfg(not(unix))]
    fn open(device: Option<&str>) -> Result<(), String> {
        if device.is_some() {
            return Err("--terminal is not supported on this system".to_string());
        }
        initscr();
        Ok(())
    }

    /// 字句の種類ごとの色の対を作ります (対の番号は, `token_pair`).
    ///
    /// # Returns
    ///
    /// 色を使えるか (端末が色に対応していなければ, 偽).
    fn start_colors() -> bool {
        if !has_colors() {
            return false;
        }
        start_color();
        // 端末の背景の色を, そのまま使う
        use_default_colors();
        let palette = COLORS();
        for kind in TokenKind::ALL {
            if let Some(style) = token_style(kind, palette) {
                init_pair(token_pair(kind), style.color, -1);
            }
        }
        true
    }

    /// 前景と背景の色の対の番号を返します (無ければ作る). 対を使い切ったら, 色を付けない.
    fn term_pair(&mut self, color: i16, background: i16) -> i16 {
        // `COLOR_PAIR` が表せる対の番号は, 255 まで
        let next = TokenKind::ALL.len() as i16 + 1 + self.term_pairs.len() as i16;
        if let Some(&pair) = self.term_pairs.get(&(color, background)) {
            return pair;
        }
        if next > 255 || i32::from(next) >= COLOR_PAIRS() {
            return 0;
        }
        init_pair(next, color, background);
        self.term_pairs.insert((color, background), next);
        next
    }

    /// ncurses を終えます.
    pub fn stop() {
        endwin();
    }
}

impl Screen for NcursesScreen {
    fn size(&self) -> (usize, usize) {
        let (mut rows, mut cols) = (0, 0);
        getmaxyx(stdscr(), &mut rows, &mut cols);
        (rows as usize, cols as usize)
    }

    fn draw(&mut self, frame: &Frame) {
        erase();
        for (y, row) in frame.cells.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                if cell.ch == '\0' {
                    continue;
                }
                if cell.reverse {
                    attron(A_REVERSE);
                }
                if cell.underline {
                    attron(A_UNDERLINE);
                }
                let style = cell.token.filter(|_| self.colors).and_then(|kind| {
                    let style = token_style(kind, self.palette)?;
                    let pair = match kind {
                        TokenKind::Term(_) => self.term_pair(style.color, style.background),
                        _ => token_pair(kind),
                    };
                    Some((pair, style))
                });
                if let Some((pair, style)) = style {
                    attron(COLOR_PAIR(pair));
                    if style.bold {
                        attron(A_BOLD);
                    }
                }
                let _ = mvaddstr(y as i32, x as i32, &cell.ch.to_string());
                if let Some((pair, style)) = style {
                    if style.bold {
                        attroff(A_BOLD);
                    }
                    attroff(COLOR_PAIR(pair));
                }
                if cell.underline {
                    attroff(A_UNDERLINE);
                }
                if cell.reverse {
                    attroff(A_REVERSE);
                }
            }
        }
        mv(frame.cursor.0 as i32, frame.cursor.1 as i32);
        refresh();
    }

    fn wait_key(&mut self, wait: std::time::Duration) -> bool {
        timeout(i32::try_from(wait.as_millis()).unwrap_or(i32::MAX));
        let code = get_wch();
        timeout(-1);
        match code {
            Some(WchResult::Char(code)) => {
                unget_wch(code);
                true
            }
            Some(WchResult::KeyCode(code)) => {
                ungetch(code);
                true
            }
            None => false,
        }
    }

    #[cfg(unix)]
    fn suspend(&mut self) {
        // 端末を元の状態に戻してから, ジョブを止める. `fg` で続きから動く
        def_prog_mode();
        endwin();
        // ncurses の SIGTSTP の処理は, スレッドが 1 つのときしか確かに止まらない (評価は別のスレッドで動く).
        // 自分は無視して同じグループのほかのプロセスを止めてから, 既定の動きに戻して, このスレッドに送る
        // SAFETY: `old` は `sigaction` が書いてから読む. ほかはシグナルを送るだけで, メモリは触らない
        unsafe {
            let mut old = std::mem::zeroed::<libc::sigaction>();
            libc::sigaction(libc::SIGTSTP, std::ptr::null(), &mut old);
            libc::signal(libc::SIGTSTP, libc::SIG_IGN);
            libc::kill(0, libc::SIGTSTP);
            libc::signal(libc::SIGTSTP, libc::SIG_DFL);
            libc::raise(libc::SIGTSTP);
            libc::sigaction(libc::SIGTSTP, &old, std::ptr::null_mut());
        }
        reset_prog_mode();
        refresh();
    }

    /// Windows には, ジョブの停止が無い.
    #[cfg(not(unix))]
    fn suspend(&mut self) {}

    fn interrupted(&mut self) -> bool {
        timeout(0);
        let code = get_wch();
        timeout(-1);
        match code {
            Some(WchResult::Char(7)) => true,
            // ほかのキーは, 次に読めるように戻す
            Some(WchResult::Char(code)) => {
                unget_wch(code);
                false
            }
            Some(WchResult::KeyCode(code)) => {
                ungetch(code);
                false
            }
            None => false,
        }
    }

    fn read_key(&mut self) -> Option<String> {
        loop {
            let code = get_wch()?;
            let key = describe(code)?;
            if key.is_empty() {
                continue;
            }
            // ESC に続く文字は, Meta を付けたキー
            if key == "ESC" {
                timeout(25);
                let next = get_wch();
                timeout(-1);
                // terminfo に無い修飾キー (tmux の中の `C-<right>` など) は, 列を自分で読む
                if let Some(WchResult::Char(intro @ (0x4f | 0x5b))) = next {
                    let mut sequence = String::new();
                    timeout(25);
                    while let Some(WchResult::Char(c)) = get_wch() {
                        sequence.extend(char::from_u32(c));
                        if !matches!(c, 0x30..=0x39 | 0x3b) {
                            break;
                        }
                    }
                    timeout(-1);
                    if sequence.is_empty() {
                        return Some(format!("M-{}", intro as u8 as char));
                    }
                    match decode_sequence(&sequence) {
                        Some(key) => return Some(key),
                        None => continue,
                    }
                }
                return match next.and_then(describe) {
                    // Meta と Control を重ねたキーは, Emacs の書き方 (`C-M-x`) にする
                    Some(next) if !next.is_empty() => Some(match next.strip_prefix("C-") {
                        Some(rest) => format!("C-M-{rest}"),
                        None => format!("M-{next}"),
                    }),
                    _ => Some("ESC".to_string()),
                };
            }
            return Some(key);
        }
    }
}

/// 1 つのキーを, Emacs の書き方にします.
///
/// # Arguments
///
/// * `code` - ncurses が読んだキー.
///
/// # Returns
///
/// キー. 使わないキーなら空の文字列, 文字でない番号なら `None`.
pub fn describe(code: WchResult) -> Option<String> {
    if let WchResult::KeyCode(code) = code {
        // ファンクションキー. 修飾キーは, 12 ごとに番号が進む (xterm の terminfo)
        // (`KEY_F` は 16 以上を受けると落ちるので, 番号を差で求める)
        if let Some(n) = (1..=63).find(|&n| code == KEY_F0 + n) {
            let modifiers = ["", "S-", "C-", "C-S-", "M-", "M-S-"];
            let index = (n - 1) as usize;
            return Some(format!("{}<f{}>", modifiers[index / 12], index % 12 + 1));
        }
    }
    match code {
        WchResult::KeyCode(code) => Some(
            match code {
                KEY_UP => "<up>",
                KEY_DOWN => "<down>",
                KEY_LEFT => "<left>",
                KEY_RIGHT => "<right>",
                KEY_HOME => "<home>",
                KEY_END => "<end>",
                KEY_NPAGE => "<next>",
                KEY_PPAGE => "<prior>",
                KEY_DC => "<delete>",
                KEY_BACKSPACE => "DEL",
                KEY_ENTER => "RET",
                _ => return Some(String::new()),
            }
            .to_string(),
        ),
        WchResult::Char(code) => Some(match code {
            0 => "C-SPC".to_string(),
            9 => "TAB".to_string(),
            13 => "RET".to_string(),
            27 => "ESC".to_string(),
            32 => "SPC".to_string(),
            127 => "DEL".to_string(),
            // Emacs の端末と同じく, `^H` は `C-h` (ヘルプ)
            8 => "C-h".to_string(),
            1..=26 => format!("C-{}", (code as u8 + 96) as char),
            28 => "C-\\".to_string(),
            29 => "C-]".to_string(),
            30 => "C-^".to_string(),
            31 => "C-_".to_string(),
            _ => char::from_u32(code)?.to_string(),
        }),
    }
}

/// `ESC [` か `ESC O` に続く文字の列 (xterm の機能キー. `1;5C` など) を, Emacs の書き方にします.
///
/// # Returns
///
/// キー. 知らない列なら `None`.
pub fn decode_sequence(sequence: &str) -> Option<String> {
    let mut chars = sequence.chars();
    let last = chars.next_back()?;
    let mut numbers = chars.as_str().split(';').map(|n| n.parse::<u32>().ok());
    let number = numbers.next().flatten();
    // 修飾キーは, 1 に Shift (1), Meta (2), Control (4) を足した数
    let modifiers = numbers.next().flatten().unwrap_or(1).checked_sub(1)?;
    let name = match (last, number) {
        ('A', _) => "up",
        ('B', _) => "down",
        ('C', _) => "right",
        ('D', _) => "left",
        ('H', _) | ('~', Some(1 | 7)) => "home",
        ('F', _) | ('~', Some(4 | 8)) => "end",
        ('~', Some(3)) => "delete",
        ('~', Some(5)) => "prior",
        ('~', Some(6)) => "next",
        ('P', _) | ('~', Some(11)) => "f1",
        ('Q', _) | ('~', Some(12)) => "f2",
        ('R', _) | ('~', Some(13)) => "f3",
        ('S', _) | ('~', Some(14)) => "f4",
        ('~', Some(15)) => "f5",
        ('~', Some(17)) => "f6",
        ('~', Some(18)) => "f7",
        ('~', Some(19)) => "f8",
        ('~', Some(20)) => "f9",
        ('~', Some(21)) => "f10",
        ('~', Some(23)) => "f11",
        ('~', Some(24)) => "f12",
        _ => return None,
    };
    let prefix: String = [(4, "C-"), (2, "M-"), (1, "S-")]
        .iter()
        .filter(|(bit, _)| modifiers & bit != 0)
        .map(|(_, text)| *text)
        .collect();
    Some(format!("{prefix}<{name}>"))
}
