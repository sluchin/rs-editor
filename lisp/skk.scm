;;; skk.scm --- SKK, a Japanese input method -*- scheme -*-

;; ddskk の, 基本の部分. 起動のときに読む (core/src/scheme/loadup.rs).
;; `C-\` (`M-x skk-mode`) で入れる. ひらがな, カタカナ, 英数 (latin) の 3 つの状態を持つ.
;; 打った文字は, 打ったあとに (post-self-insert-hook) ローマ字からかなに直す.
;; 大文字で始めると, ▽ から読みを入れる. SPC で辞書を引いて, ▼ に候補を出す (SPC で次の候補, x で前の候補).
;; ほかの文字で確定する. 辞書は, `skk-jisyo` (利用者の辞書. 登録した語と, 確定した候補を先頭に書く) と, `skk-large-jisyo` (SKK-JISYO.L).
;; 読みの途中の大文字は送り仮名の始め, `L` は全角英数, `/` は略語, `TAB` は利用者の辞書の読みの補完.
;; 5 つ目の候補からは, エコー領域に 7 つずつ並べて `a` `s` `d` `f` `j` `k` `l` で選ぶ. `>` は接頭辞と接尾辞,
;; `X` は利用者の辞書からの削除, `C-q` は半角カナ, `C-g` は取り消し.

(define skk-jisyo "~/.skk-jisyo"
  "File of the dictionary of the user.  A word that is registered is added to it.")

(define skk-large-jisyo #f
  "File of the large dictionary (SKK-JISYO.L), or #f.
If #f, use the first one that exists of /usr/share/skk/SKK-JISYO.L, ~/.skk/SKK-JISYO.L and ~/SKK-JISYO.L.")

(define skk--mode 'hiragana
  "The state of the input: hiragana, katakana, latin or zenkaku (full-width latin).")

(define skk--pending 0
  "The number of letters before point that are typed romaji not yet turned into kana.")

(define skk--phase 'none
  "none, preedit (after ▽: the reading is being typed) or convert (after ▼: a candidate is shown).")

(define skk--start #f
  "The position after ▽ or ▼, where the reading or the candidate starts.")

(define skk--reading "" "The reading that is being converted.")
(define skk--candidates '() "The candidates of the reading.")
(define skk--index 0 "The position in `skk--candidates' of the candidate that is shown.")
(define skk--dictionary #f "The text of the large dictionary, or #f before it is read.")

(define skk--okuri-head #f
  "The consonant (or vowel) that starts the okurigana of the reading, or #f.")

(define skk--okuri "" "The okurigana of the reading that is being converted.")

(define skk--abbrev #f
  "True while the reading is an abbreviation typed in latin letters (after `/').")

(define skk--completions '()
  "The readings that `skk-tab' has not shown yet.")

(define skk--rows
  '(("" "あ" "い" "う" "え" "お") ("k" "か" "き" "く" "け" "こ") ("s" "さ" "し" "す" "せ" "そ")
    ("t" "た" "ち" "つ" "て" "と") ("n" "な" "に" "ぬ" "ね" "の") ("h" "は" "ひ" "ふ" "へ" "ほ")
    ("m" "ま" "み" "む" "め" "も") ("y" "や" #f "ゆ" #f "よ") ("r" "ら" "り" "る" "れ" "ろ")
    ("w" "わ" "うぃ" "う" "うぇ" "を") ("g" "が" "ぎ" "ぐ" "げ" "ご") ("z" "ざ" "じ" "ず" "ぜ" "ぞ")
    ("d" "だ" "ぢ" "づ" "で" "ど") ("b" "ば" "び" "ぶ" "べ" "ぼ") ("p" "ぱ" "ぴ" "ぷ" "ぺ" "ぽ")
    ("f" "ふぁ" "ふぃ" "ふ" "ふぇ" "ふぉ") ("j" "じゃ" "じ" "じゅ" "じぇ" "じょ")
    ("v" "ゔぁ" "ゔぃ" "ゔ" "ゔぇ" "ゔぉ") ("x" "ぁ" "ぃ" "ぅ" "ぇ" "ぉ"))
  "Rows of the romaji table: (CONSONANT A I U E O).")

(define skk--youon
  '(("ky" "き") ("gy" "ぎ") ("sy" "し") ("sh" "し") ("zy" "じ") ("jy" "じ") ("ty" "ち") ("ch" "ち")
    ("cy" "ち") ("dy" "ぢ") ("ny" "に") ("hy" "ひ") ("by" "び") ("py" "ぴ") ("my" "み") ("ry" "り")
    ("fy" "ふ") ("xy" "") ("th" "て") ("dh" "で"))
  "Romaji that make a small ya, yu, yo and e with a vowel: (PREFIX KANA).")

(define skk--table
  (let ((table '()))
    ;; the rows with the vowels
    (for-each
     (lambda (row)
       (let loop ((vowels '("a" "i" "u" "e" "o")) (kana (cdr row)))
         (unless (null? vowels)
           (if (car kana)
               (set! table (cons (list (string-append (car row) (car vowels)) (car kana)) table)))
           (loop (cdr vowels) (cdr kana)))))
     skk--rows)
    ;; the small ya, yu, yo and e
    (for-each
     (lambda (youon)
       (for-each
        (lambda (suffix)
          (set! table (cons (list (string-append (car youon) (car suffix))
                                  (string-append (cadr youon) (cadr suffix)))
                            table)))
        '(("a" "ゃ") ("u" "ゅ") ("o" "ょ") ("e" "ぇ"))))
     skk--youon)
    (append table
            '(("shi" "し") ("chi" "ち") ("tsu" "つ") ("si" "し") ("ti" "ち") ("tu" "つ") ("hu" "ふ")
              ("zi" "じ") ("ji" "じ") ("nn" "ん") ("n'" "ん") ("xtu" "っ") ("xtsu" "っ") ("xwa" "ゎ")
              ("xka" "ゕ") ("xke" "ゖ") ("-" "ー") ("," "、") ("." "。") ("[" "「") ("]" "」")
              ("z." "…") ("z-" "〜") ("z," "‥") ("zh" "←") ("zj" "↓") ("zk" "↑") ("zl" "→")
              ("tha" "てゃ") ("thi" "てぃ") ("thu" "てゅ") ("tho" "てょ")
              ("dha" "でゃ") ("dhi" "でぃ") ("dhu" "でゅ") ("dho" "でょ"))))
  "The romaji table: a list of (ROMAJI KANA).")

(define skk--hiragana-chars "ぁあぃいぅうぇえぉおかがきぎくぐけげこごさざしじすずせぜそぞただちぢっつづてでとどなにぬねのはばぱひびぴふぶぷへべぺほぼぽまみむめもゃやゅゆょよらりるれろゎわゐゑをんゔ")
(define skk--katakana-chars "ァアィイゥウェエォオカガキギクグケゲコゴサザシジスズセゼソゾタダチヂッツヅテデトドナニヌネノハバパヒビピフブプヘベペホボポマミムメモャヤュユョヨラリルレロヮワヰヱヲンヴ")

(define (skk--katakana text)
  "Return TEXT with the hiragana turned into katakana."
  (let loop ((i 0) (result ""))
    (if (>= i (string-length text))
        result
        (let* ((c (substring text i (+ i 1)))
               (found (string-search c skk--hiragana-chars)))
          (loop (+ i 1)
                (string-append result (if found (substring skk--katakana-chars found (+ found 1)) c)))))))

(define skk--hankaku-table
  '("ｧ" "ｱ" "ｨ" "ｲ" "ｩ" "ｳ" "ｪ" "ｴ" "ｫ" "ｵ" "ｶ" "ｶﾞ" "ｷ" "ｷﾞ" "ｸ" "ｸﾞ" "ｹ" "ｹﾞ" "ｺ" "ｺﾞ" "ｻ" "ｻﾞ" "ｼ" "ｼﾞ" "ｽ" "ｽﾞ" "ｾ" "ｾﾞ" "ｿ" "ｿﾞ"
    "ﾀ" "ﾀﾞ" "ﾁ" "ﾁﾞ" "ｯ" "ﾂ" "ﾂﾞ" "ﾃ" "ﾃﾞ" "ﾄ" "ﾄﾞ" "ﾅ" "ﾆ" "ﾇ" "ﾈ" "ﾉ" "ﾊ" "ﾊﾞ" "ﾊﾟ" "ﾋ" "ﾋﾞ" "ﾋﾟ" "ﾌ" "ﾌﾞ" "ﾌﾟ" "ﾍ" "ﾍﾞ" "ﾍﾟ"
    "ﾎ" "ﾎﾞ" "ﾎﾟ" "ﾏ" "ﾐ" "ﾑ" "ﾒ" "ﾓ" "ｬ" "ﾔ" "ｭ" "ﾕ" "ｮ" "ﾖ" "ﾗ" "ﾘ" "ﾙ" "ﾚ" "ﾛ" "ﾜ" "ﾜ" "ｲ" "ｴ" "ｦ" "ﾝ" "ｳﾞ")
  "The half-width katakana of each character of `skk--hiragana-chars'.")

(define (skk--hankaku text)
  "Return TEXT with the hiragana turned into half-width katakana."
  (let loop ((i 0) (result ""))
    (if (>= i (string-length text))
        result
        (let* ((c (substring text i (+ i 1)))
               (found (string-search c skk--hiragana-chars)))
          (loop (+ i 1)
                (string-append result (cond (found (list-ref skk--hankaku-table found))
                                            ((equal? c "ー") "ｰ")
                                            (else c))))))))

(define (skk--on) (buffer-minor-mode-p 'skk))

(define (skk--romaji-prefix? key)
  "Return true if some romaji of the table starts with the string KEY."
  (let loop ((entries skk--table))
    (cond ((null? entries) #f)
          ((string-prefix? key (car (car entries))) #t)
          (else (loop (cdr entries))))))

(define (skk--output kana)
  "Return KANA as it is typed in the present state: as katakana or hiragana.
It is katakana in the katakana state, except in a reading after ▽, which is always hiragana (the dictionaries hold hiragana readings)."
  (if (and (eq? skk--mode 'katakana) (eq? skk--phase 'none)) (skk--katakana kana) kana))

(define (skk--replace from to text)
  "Replace the text from FROM to TO with TEXT, leaving point after it."
  (delete-region from to)
  (goto-char from)
  (insert text))

(define (skk--convert ch)
  "Turn the romaji before point into kana.
CH is the letter just typed; it is before point, and the `skk--pending' letters before it are typed romaji."
  (let* ((end (point))
         (typed (- end 1))
         (start (- typed skk--pending))
         (pending (buffer-substring start typed))
         (key (string-append pending ch))
         (found (assoc key skk--table)))
    (cond
     (found
      (skk--replace start end (skk--output (cadr found)))
      (set! skk--pending 0))
     ;; n before a consonant makes ん
     ((and (equal? pending "n") (not (member ch '("a" "i" "u" "e" "o" "n" "y"))) (not (equal? ch "'")))
      (skk--replace start end (string-append (skk--output "ん")))
      (insert ch)
      (set! skk--pending 0)
      (skk--convert ch))
     ;; a doubled consonant makes っ
     ((and (= skk--pending 1) (equal? pending ch) (not (member ch '("a" "i" "u" "e" "o" "n"))))
      (skk--replace start (+ start 1) (skk--output "っ"))
      (goto-char end))
     ((skk--romaji-prefix? key)
      (set! skk--pending (string-length pending))
      (set! skk--pending (+ skk--pending 1)))
     ((> skk--pending 0)
      ;; the romaji so far is no kana: drop it, and try the letter again
      (delete-region start typed)
      (set! skk--pending 0)
      (skk--convert ch))
     (else (set! skk--pending 0)))))

(define (skk--utf-8 path)
  "Return the contents of the file PATH, or #f if it is not in UTF-8."
  (condition-case nil (read-file-string path)
    (error #f)))

(define (skk--read-file file)
  "Return the contents of FILE (with `~'), or \"\" if there is none.
A file that is not in UTF-8 is read as EUC-JP, the coding of the dictionaries of SKK, with iconv."
  (let ((path (expand-file-name file)))
    (cond ((not (file-exists? path)) "")
          ((skk--utf-8 path))
          (else (cadr (call-shell-command (string-append "iconv -c -f EUC-JP -t UTF-8 "
                                                         (shell-quote-argument path) " 2>/dev/null")
                                          #f #f))))))

(define (skk--read-dictionary)
  "Read the large dictionary into `skk--dictionary' (one string, with a newline before each line)."
  (let ((large (or skk-large-jisyo
                   (let loop ((files '("/usr/share/skk/SKK-JISYO.L" "~/.skk/SKK-JISYO.L" "~/SKK-JISYO.L")))
                     (cond ((null? files) #f)
                           ((file-exists? (expand-file-name (car files))) (car files))
                           (else (loop (cdr files))))))))
    (set! skk--dictionary (string-append "\n" (if large (skk--read-file large) "")))))

(define (skk--line-of reading text)
  "Return the candidates part (after the first slash) of the line of READING in TEXT, or #f.
TEXT has a newline before each line."
  (let ((found (string-search (string-append "\n" reading " /") text)))
    (and found
         (let* ((from (+ found (string-length reading) 3))
                (to (string-search "\n" text from)))
           (substring text from (or to (string-length text)))))))

(define (skk--words line)
  "Return the candidates of LINE, without annotations, expressions and okurigana blocks."
  (let loop ((words (split-string line "/")) (block #f) (candidates '()))
    (if (null? words)
        (reverse candidates)
        (let* ((word (car words))
               (semi (string-search ";" word))
               (text (if semi (substring word 0 semi) word)))
          (cond (block (loop (cdr words) (not (equal? word "]")) candidates))
                ((string-prefix? "[" word) (loop (cdr words) #t candidates))
                ((or (equal? text "") (string-prefix? "(" text) (member text candidates))
                 (loop (cdr words) #f candidates))
                (else (loop (cdr words) #f (cons text candidates))))))))

(define (skk--lookup reading)
  "Return the candidates of READING, those of the dictionary of the user first."
  (unless skk--dictionary (skk--read-dictionary))
  (let* ((user (skk--line-of reading (string-append "\n" (skk--read-file skk-jisyo))))
         (large (skk--line-of reading skk--dictionary))
         (first (if user (skk--words user) '())))
    (append first
            (filter (lambda (word) (not (member word first)))
                    (if large (skk--words large) '())))))

;;; 数値変換

(define skk--digits "0123456789")

(define (skk--digit-p char)
  "Return true if the one-character string CHAR is an ASCII digit."
  (and (string-search char skk--digits) #t))

(define (skk--split-numbers reading)
  "Return (KEY NUMBERS): READING with each run of digits turned into #, and the runs."
  (let loop ((i 0) (key "") (number "") (numbers '()))
    (let ((char (and (< i (string-length reading)) (substring reading i (+ i 1)))))
      (cond ((and char (skk--digit-p char)) (loop (+ i 1) key (string-append number char) numbers))
            ((not (equal? number ""))
             (loop i (string-append key "#") "" (cons number numbers)))
            (char (loop (+ i 1) (string-append key char) "" numbers))
            (else (list key (reverse numbers)))))))

(define (skk--map-chars function text)
  "Return TEXT with each character replaced by what FUNCTION returns for it."
  (let loop ((i 0) (result ""))
    (if (= i (string-length text))
        result
        (loop (+ i 1) (string-append result (function (substring text i (+ i 1))))))))

(define (skk--kanji-number digits)
  "Return the number written in DIGITS in kanji, like 百二十三 for 123."
  (let ((numerals "〇一二三四五六七八九"))
    (let loop ((number (string->number digits)) (groups '("" "万" "億" "兆")) (result ""))
      (cond ((= number 0) (if (equal? result "") "〇" result))
            ((null? groups) digits)
            (else
             (let ((part (let inner ((n (modulo number 10000)) (units '("" "十" "百" "千")) (text ""))
                           (if (= n 0)
                               text
                               (let ((digit (modulo n 10)))
                                 (inner (quotient n 10) (cdr units)
                                        (if (= digit 0)
                                            text
                                            (string-append
                                             (if (and (= digit 1) (not (equal? (car units) "")))
                                                 ""
                                                 (substring numerals digit (+ digit 1)))
                                             (car units) text))))))))
               (loop (quotient number 10000) (cdr groups)
                     (if (equal? part "") result (string-append part (car groups) result)))))))))

(define (skk--number style digits)
  "Return DIGITS in the STYLE of a candidate (\"0\" to \"3\"), or #f if the style is not supported."
  (cond ((equal? style "0") digits)
        ((equal? style "1") (skk--map-chars skk--zenkaku-char digits))
        ((equal? style "2")
         (skk--map-chars (lambda (char) (skk--kanji-number char)) digits))
        ((equal? style "3") (skk--kanji-number digits))
        (else #f)))

(define (skk--fill-numbers candidate numbers)
  "Return CANDIDATE with each #0 to #3 replaced by the next of NUMBERS in that style.
Return #f if it has another style."
  (let loop ((text candidate) (numbers numbers) (result ""))
    (let ((found (string-match "#[0-9]" text)))
      (if (not found)
          (string-append result text)
          (let ((number (and (pair? numbers)
                             (skk--number (substring text (+ found 1) (+ found 2)) (car numbers)))))
            (and number
                 (loop (substring text (+ found 2) (string-length text))
                       (cdr numbers)
                       (string-append result (substring text 0 found) number))))))))

(define (skk--candidates-of reading)
  "Return the candidates of READING in the dictionaries, in order.  Digits in READING match #."
  (let ((found (skk--lookup reading)))
    (if (pair? found)
        found
        (let* ((parts (skk--split-numbers reading))
               (numbers (cadr parts)))
          (if (null? numbers)
              '()
              (filter (lambda (candidate) candidate)
                      (map (lambda (candidate) (skk--fill-numbers candidate numbers))
                           (skk--lookup (car parts)))))))))

(define (skk--lines text)
  "Return the non-empty lines of TEXT."
  (filter (lambda (line) (not (equal? line ""))) (split-string text "\n")))

(define (skk--move-first word line)
  "Return LINE, the candidates of a reading, with WORD first.
The annotations and the okurigana blocks are kept."
  (let loop ((tokens (split-string line "/")) (block #f) (first #f) (others '()))
    (if (null? tokens)
        (string-append (string-join (cons (or first word) (reverse others)) "/") "/")
        (let* ((token (car tokens))
               (rest (cdr tokens))
               (semi (string-search ";" token)))
          (cond (block (loop rest (not (equal? token "]")) first (cons token others)))
                ((equal? token "") (loop rest #f first others))
                ((string-prefix? "[" token) (loop rest #t first (cons token others)))
                ((equal? (if semi (substring token 0 semi) token) word)
                 (loop rest #f (or first token) others))
                (else (loop rest #f first (cons token others))))))))

(define (skk--learn reading word)
  "Make WORD the first candidate of READING in the dictionary of the user.
A dictionary that is not in UTF-8 is left as it is, and so is a word that the dictionary cannot hold."
  (let* ((path (expand-file-name skk-jisyo))
         (text (if (file-exists? path) (skk--utf-8 path) "")))
    (cond
     ((not text) (message "%s is not in UTF-8, so nothing is added to it" skk-jisyo))
     ((string-match-p "[/;\n]" word) #f)
     (else
      (let* ((lines (skk--lines text))
             (prefix (string-append reading " /"))
             (old (let loop ((rest lines))
                    (cond ((null? rest) #f)
                          ((string-prefix? prefix (car rest)) (car rest))
                          (else (loop (cdr rest))))))
             (new (string-append prefix
                                 (skk--move-first word
                                                  (if old
                                                      (substring old (string-length prefix) (string-length old))
                                                      "")))))
        (unless (equal? old new)
          (write-file-string path
                             (string-append
                              (string-join (if old
                                               (map (lambda (line) (if (equal? line old) new line)) lines)
                                               (append lines (list new)))
                                           "\n")
                              "\n"))))))))

(define (skk--valid-p)
  "Return true if the state of the conversion still agrees with the buffer."
  (and skk--start
       (> skk--start 1)
       (<= skk--start (point))
       (equal? (buffer-substring (- skk--start 1) skk--start) (if (eq? skk--phase 'convert) "▼" "▽"))))

(define (skk--reset)
  "Forget the conversion that was going on."
  (set! skk--phase 'none)
  (set! skk--start #f)
  (set! skk--pending 0)
  (set! skk--okuri-head #f)
  (set! skk--okuri "")
  (set! skk--abbrev #f)
  (set! skk--completions '()))

(define (skk--star)
  "Return the position of the * before the okurigana that is being typed, or #f."
  (and skk--okuri-head
       (eq? skk--phase 'preedit)
       (let ((found (string-search "*" (buffer-substring skk--start (point)))))
         (and found (+ skk--start found)))))

(define (skk--commit)
  "Accept the text of the conversion: remove the mark ▽ or ▼, and remember the chosen candidate."
  (if (not (skk--valid-p))
      (skk--reset)
      (let ((star (skk--star))
            (reading skk--reading)
            ;; a number is not remembered with its digits
            (word (and (eq? skk--phase 'convert)
                       (null? (cadr (skk--split-numbers skk--reading)))
                       (list-ref skk--candidates skk--index))))
        (when star (delete-region star (+ star 1)))
        (delete-region (- skk--start 1) skk--start)
        (skk--reset)
        (when word (skk--learn reading word)))))

(define skk-show-candidates-count 4
  "The number of candidates shown one by one in the buffer; the next ones are listed in the echo area.")

(define skk--menu-keys '("a" "s" "d" "f" "j" "k" "l")
  "The keys that choose a candidate of the list in the echo area.")

(define (skk--listing?)
  "Return true while the candidates are listed in the echo area."
  (>= skk--index skk-show-candidates-count))

(define (skk--show-candidate)
  "Show the candidate `skk--index' after ▼, or list the candidates from there."
  (if (not (skk--listing?))
      (begin
        (skk--replace skk--start (point) (string-append (list-ref skk--candidates skk--index) skk--okuri))
        (message "%s (%s/%s)" skk--reading (+ skk--index 1) (length skk--candidates)))
      (let loop ((keys skk--menu-keys) (i skk--index) (shown '()))
        (if (and (pair? keys) (< i (length skk--candidates)))
            (loop (cdr keys) (+ i 1)
                  (cons (string-append (string-upcase (car keys)) ":" (list-ref skk--candidates i)) shown))
            (message "%s  [残り %s]" (string-join (reverse shown) "  ")
                     (max 0 (- (length skk--candidates) i)))))))

(define (skk--register)
  "Read a new word for the reading, put it in the buffer and remember it."
  (let ((word (read-string (format "%s " skk--reading))))
    (cond ((not (equal? word ""))
           (skk--replace skk--start (point) (string-append word skk--okuri))
           (skk--learn skk--reading word)
           (skk--delete-mark))
          ((eq? skk--phase 'convert) (skk--back-to-reading))
          (else
           (skk--replace (point) (point) skk--okuri)
           (skk--commit)))))

(define (skk--delete-mark)
  "Remove ▽ or ▼ and forget the conversion, without remembering a word."
  (delete-region (- skk--start 1) skk--start)
  (skk--reset))

(define (skk--next-candidate)
  "Show the next candidate or the next list; after the last one, register a word."
  (let ((next (+ skk--index (if (skk--listing?) (length skk--menu-keys) 1))))
    (if (>= next (length skk--candidates))
        (skk--register)
        (begin (set! skk--index next)
               (skk--show-candidate)))))

(define (skk--back-to-reading)
  "Go back from ▼ to ▽ with the reading; the okurigana follows it as plain kana."
  (let ((reading (if skk--okuri-head
                     (substring skk--reading 0 (- (string-length skk--reading) 1))
                     skk--reading))
        (okuri skk--okuri))
    (skk--replace skk--start (point) (string-append reading okuri))
    (let ((end (point)))
      (skk--replace (- skk--start 1) skk--start "▽")
      (goto-char end))
    (set! skk--phase 'preedit)
    (set! skk--okuri-head #f)
    (set! skk--okuri "")
    (message "")))

(define (skk--previous-candidate)
  "Show the previous candidate or list; before the first one, go back to the reading."
  (cond ((= skk--index 0) (skk--back-to-reading))
        (else
         (set! skk--index
               (cond ((> skk--index skk-show-candidates-count)
                      (- skk--index (length skk--menu-keys)))
                     (else (- skk--index 1))))
         (skk--show-candidate))))

(define (skk--choose key)
  "Accept the candidate that KEY chooses in the list.  Return #f if KEY chooses none."
  (let loop ((keys skk--menu-keys) (i skk--index))
    (cond ((or (null? keys) (>= i (length skk--candidates))) #f)
          ((equal? (car keys) key)
           (set! skk--index i)
           (skk--replace skk--start (point) (string-append (list-ref skk--candidates i) skk--okuri))
           (skk--commit)
           #t)
          (else (loop (cdr keys) (+ i 1))))))

(define (skk--purge)
  "Delete the candidate that is shown from the dictionary of the user, after asking."
  (let ((word (list-ref skk--candidates skk--index)))
    (when (y-or-n-p (format "Really purge \"%s /%s/\"? " skk--reading word))
      (skk--forget skk--reading word)
      (skk--replace skk--start (point) "")
      (skk--delete-mark))))

(define (skk--forget reading word)
  "Remove WORD from the candidates of READING in the dictionary of the user."
  (let* ((path (expand-file-name skk-jisyo))
         (text (and (file-exists? path) (skk--utf-8 path)))
         (prefix (string-append reading " /")))
    (when text
      (write-file-string
       path
       (string-append
        (string-join
         (filter
          (lambda (line) line)
          (map (lambda (line)
                 (if (not (string-prefix? prefix line))
                     line
                     (let ((left (filter (lambda (token)
                                           (not (or (equal? token "") (equal? token word)
                                                    (string-prefix? (string-append word ";") token))))
                                         (split-string (substring line (string-length prefix)
                                                                  (string-length line))
                                                       "/"))))
                       (and (pair? left) (string-append prefix (string-join left "/") "/")))))
               (skk--lines text)))
         "\n")
        "\n")))))

(define (skk--okuri-letter head)
  "Return the letter of the dictionaries for an okurigana typed with the letter HEAD (chi is under t)."
  (cond ((equal? head "c") "t")
        ((equal? head "f") "h")
        (else head)))

(define (skk--start-conversion)
  "Look up the reading between ▽ and point, and show the first candidate after ▼."
  (when (= skk--pending 1)
    (when (equal? (buffer-substring (- (point) 1) (point)) "n")
      (skk--replace (- (point) 1) (point) (skk--output "ん")))
    (set! skk--pending 0))
  (let ((star (skk--star)))
    (if star
        ;; "▽か*く": the reading is "か" and the consonant, the okurigana is "く"
        (let ((stem (buffer-substring skk--start star)))
          (set! skk--okuri (buffer-substring (+ star 1) (point)))
          (skk--replace star (point) "")
          (set! skk--reading (string-append stem (skk--okuri-letter skk--okuri-head))))
        (set! skk--reading (buffer-substring skk--start (point)))))
  (set! skk--candidates (skk--candidates-of skk--reading))
  (if (null? skk--candidates)
      (skk--register)
      (begin
        (let ((end (point)))
          (skk--replace (- skk--start 1) skk--start "▼")
          (goto-char end))
        (set! skk--phase 'convert)
        (set! skk--index 0)
        (skk--show-candidate))))

(define (skk--set-mode mode label)
  "Change the state of the input to MODE, and show LABEL."
  (set! skk--mode mode)
  (message label))

(define skk--zenkaku-table
  "　！＂＃＄％＆＇（）＊＋，－．／０１２３４５６７８９：；＜＝＞？＠ＡＢＣＤＥＦＧＨＩＪＫＬＭＮＯＰＱＲＳＴＵＶＷＸＹＺ［＼］＾＿｀ａｂｃｄｅｆｇｈｉｊｋｌｍｎｏｐｑｒｓｔｕｖｗｘｙｚ｛｜｝～")

(define skk--ascii-table
  " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~")

(define (skk--zenkaku-char char)
  "Return the full-width form of the one-character string CHAR."
  (let ((found (string-search char skk--ascii-table)))
    (if found (substring skk--zenkaku-table found (+ found 1)) char)))

(define (skk--start-preedit)
  "Put ▽ at point and start a reading."
  (insert "▽")
  (set! skk--phase 'preedit)
  (set! skk--start (point)))

(define (skk--start-okurigana ch)
  "Start the okurigana with the capital letter CH, just typed."
  (delete-char -1)
  (let ((letter (string-downcase ch)))
    (when (and (= skk--pending 1) (equal? (buffer-substring (- (point) 1) (point)) "n") (not (member letter '("a" "i" "u" "e" "o" "y"))))
      (skk--replace (- (point) 1) (point) "ん")
      (set! skk--pending 0))
    ;; the letters that are typed already begin the okurigana
    (let* ((start (- (point) skk--pending))
           (typed (buffer-substring start (point))))
      (goto-char start)
      (insert "*")
      (goto-char (+ (point) skk--pending))
      (set! skk--okuri-head (if (equal? typed "") letter (substring typed 0 1))))
    (insert letter)
    (skk--convert letter)
    (skk--finish-okurigana)))

(define (skk--finish-okurigana)
  "Convert the reading when the kana of the okurigana is complete."
  (when (and (skk--star) (= skk--pending 0)
             (not (string-suffix? "*" (buffer-substring skk--start (point))))
             (not (string-suffix? "っ" (buffer-substring skk--start (point)))))
    (skk--start-conversion)))

(define (skk--after-insert)
  "Turn the typed letter into kana, and handle ▽ and ▼, for `skk-mode'."
  (when (and (skk--on) (= (string-length self-insert-text) 1))
    (let ((ch self-insert-text))
      (when (and (not (eq? skk--phase 'none)) (not (skk--valid-p)))
        (skk--reset))
      ;; the * was deleted: the reading has no okurigana any more
      (when (and (eq? skk--phase 'preedit) (not (skk--star)))
        (set! skk--okuri-head #f))
      (cond
       ((eq? skk--mode 'latin) #f)
       ((eq? skk--mode 'zenkaku) (skk--replace (- (point) 1) (point) (skk--zenkaku-char ch)))
       ;; ▼: SPC and x choose a candidate, any other character accepts the candidate
       ((eq? skk--phase 'convert)
        (cond ((equal? ch " ") (delete-char -1) (skk--next-candidate))
              ((equal? ch "x") (delete-char -1) (skk--previous-candidate))
              ((equal? ch "X") (delete-char -1) (skk--purge))
              ((and (skk--listing?) (member ch skk--menu-keys))
               (delete-char -1)
               (skk--choose ch))
              ;; > accepts the candidate and starts a suffix
              ((equal? ch ">")
               (delete-char -1)
               (skk--commit)
               (skk--start-preedit)
               (insert ">"))
              (else
               (skk--commit)
               (skk--after-insert))))
       ;; ▽: SPC converts, q makes katakana
       ((and (eq? skk--phase 'preedit) (equal? ch " "))
        (delete-char -1)
        (skk--start-conversion))
       ;; > after a reading looks up a prefix
       ((and (eq? skk--phase 'preedit) (equal? ch ">") (not skk--abbrev)
             (> (- (point) 1) skk--start))
        (skk--start-conversion))
       ;; an abbreviation is kept as it is typed
       ((and (eq? skk--phase 'preedit) skk--abbrev) #f)
       ((and (eq? skk--phase 'preedit) (equal? ch "q") (= skk--pending 0))
        (delete-char -1)
        (let ((reading (buffer-substring skk--start (point))))
          (skk--replace skk--start (point) (skk--katakana reading))
          (skk--commit)))
       ;; a capital letter in the middle of a reading starts the okurigana
       ((and (eq? skk--phase 'preedit) (not skk--okuri-head) (> (- (point) 1 skk--pending) skk--start)
             (regexp-match "^[A-Z]$" ch))
        (skk--start-okurigana ch))
       ((and (eq? skk--phase 'none) (= skk--pending 0) (equal? ch "L"))
        (delete-char -1)
        (skk--set-mode 'zenkaku "SKK: zenkaku"))
       ((and (eq? skk--phase 'none) (= skk--pending 0) (equal? ch "/"))
        (delete-char -1)
        (skk--start-preedit)
        (set! skk--abbrev #t))
       ;; a capital letter starts the reading
       ((and (eq? skk--phase 'none) (regexp-match "^[A-Z]$" ch))
        (delete-char -1)
        (set! skk--pending 0)
        (skk--start-preedit)
        ;; Q starts an empty reading, for one that begins with a number
        (unless (equal? ch "Q")
          (insert (string-downcase ch))
          (skk--convert (string-downcase ch))))
       ((and (eq? skk--phase 'none) (= skk--pending 0) (equal? ch "l"))
        (delete-char -1)
        (skk--set-mode 'latin "SKK: latin"))
       ((and (eq? skk--phase 'none) (= skk--pending 0) (equal? ch "q"))
        (delete-char -1)
        (if (eq? skk--mode 'katakana)
            (skk--set-mode 'hiragana "SKK: hiragana")
            (skk--set-mode 'katakana "SKK: katakana")))
       ((regexp-match "^[a-zA-Z.,'\\[\\]-]$" ch)
        ;; a capital letter right after ▽ is taken as a small one
        (when (regexp-match "^[A-Z]$" ch)
          (delete-char -1)
          (insert (string-downcase ch)))
        (skk--convert (string-downcase ch))
        (skk--finish-okurigana))
       (else #f)))))

(add-hook 'post-self-insert-hook 'skk--after-insert)

(define-command (skk-kakutei . args)
  "Accept the conversion that is going on; or insert a newline.
In the latin and zenkaku states, go to the hiragana state; otherwise insert a newline.
ARGS is ignored."
  (cond ((not (skk--on)) (newline))
        ((and (not (eq? skk--phase 'none)) (skk--valid-p)) (skk--commit))
        ((member skk--mode '(latin zenkaku)) (skk--set-mode 'hiragana "SKK: hiragana"))
        (else (newline)))
  #f)

(define-command (skk-return . args)
  "Accept the conversion that is going on, and insert a newline.
ARGS is ignored."
  (when (and (skk--on) (not (eq? skk--phase 'none)) (skk--valid-p))
    (skk--commit))
  (newline)
  #f)

(define (skk--call-old key fallback)
  "Run the command that KEY had before SKK, or else the command FALLBACK."
  (call-interactively (string->symbol (or (skk--old-key key) fallback))))

(define-command (skk-keyboard-quit . args)
  "Cancel the conversion: from ▼ go back to the reading, from ▽ erase the reading.
Without a conversion, run the command that C-g had before `skk-mode'.
ARGS is ignored."
  (cond ((and (skk--on) (eq? skk--phase 'convert) (skk--valid-p)) (skk--back-to-reading))
        ((and (skk--on) (eq? skk--phase 'preedit) (skk--valid-p))
         (delete-region skk--start (point))
         (skk--delete-mark))
        ((and (skk--on) (> skk--pending 0))
         (delete-region (- (point) skk--pending) (point))
         (set! skk--pending 0))
        (else (skk--call-old "C-g" "keyboard-quit")))
  #f)

(define-command (skk-toggle-hankaku . args)
  "Turn the reading after ▽ into half-width katakana and accept it.
Without a reading, run the command that C-q had before `skk-mode'.
ARGS is ignored."
  (if (not (and (skk--on) (eq? skk--phase 'preedit) (skk--valid-p)))
      (skk--call-old "C-q" "quoted-insert")
      (begin
        (skk--replace skk--start (point) (skk--hankaku (buffer-substring skk--start (point))))
        (skk--delete-mark)))
  #f)

(define (skk--readings prefix)
  "Return the readings of the dictionary of the user that start with PREFIX.
Comments, and readings with okurigana or numbers, are left out."
  (let loop ((lines (skk--lines (skk--read-file skk-jisyo))) (found '()))
    (if (null? lines)
        (reverse found)
        (let* ((line (car lines))
               (space (string-search " " line))
               (reading (if space (substring line 0 space) "")))
          (loop (cdr lines)
                (if (and (string-prefix? prefix reading)
                         (not (equal? prefix reading))
                         (not (string-match-p "\\`;\\|#\\|[^ -~][a-z]\\'" reading)))
                    (cons reading found)
                    found))))))

(define skk--old-keys '()
  "The commands that the keys of SKK had before: a list of (BUFFER-NAME KEY COMMAND).")

(define (skk--old-key key)
  "Return the name of the command that KEY had before SKK in the current buffer, or #f."
  (let loop ((entries skk--old-keys))
    (cond ((null? entries) #f)
          ((and (equal? (car (car entries)) (buffer-name)) (equal? (cadr (car entries)) key))
           (caddr (car entries)))
          (else (loop (cdr entries))))))

(define (skk--bind-keys on)
  "Bind the keys of SKK in the current buffer if ON is true, else give them their commands back."
  (for-each
   (lambda (binding)
     (let* ((key (car binding))
            (command (cadr binding))
            (now (key-binding key))
            (bound (equal? now command)))
       (cond ((and on (not bound))
              (set! skk--old-keys
                    (cons (list (buffer-name) key (and (string? now) now))
                          (filter (lambda (entry)
                                    (not (and (equal? (car entry) (buffer-name)) (equal? (cadr entry) key))))
                                  skk--old-keys)))
              (local-set-key key command))
             ((and (not on) bound) (local-set-key key (skk--old-key key))))))
   '(("C-j" "skk-kakutei") ("RET" "skk-return") ("TAB" "skk-tab")
     ("C-g" "skk-keyboard-quit") ("C-q" "skk-toggle-hankaku"))))

(define-command (skk-tab)
  "Complete the reading after ▽ from the dictionary of the user; again, show the next one.
Without a reading, run the command that TAB had before `skk-mode'."
  (if (not (and (skk--on) (eq? skk--phase 'preedit) (skk--valid-p)))
      (call-interactively (string->symbol (or (skk--old-key "TAB") "indent-for-tab-command")))
      (begin
        (unless (and (eq? last-command 'skk-tab) (pair? skk--completions))
          (set! skk--completions (skk--readings (buffer-substring skk--start (point)))))
        (if (null? skk--completions)
            (message "No completions")
            (begin
              (skk--replace skk--start (point) (car skk--completions))
              (set! skk--pending 0)
              (set! skk--completions (cdr skk--completions))))))
  #f)

(define-command (skk-mode . args)
  "Toggle SKK, a Japanese input method, in the current buffer.
Type romaji for hiragana (a capital letter starts a reading, SPC converts it, x goes back to the previous candidate),
l for the latin state, L for the full-width one, q to switch between hiragana and katakana, and C-j to accept
a conversion (in the latin states, to go to the hiragana state).  From the fifth candidate on, they are
listed in the echo area and a, s, d, f, j, k and l choose one.  X purges a word from the dictionary of the
user, > makes a prefix or a suffix, C-q makes half-width katakana and C-g cancels.  A capital letter in a reading starts the
okurigana, / starts an abbreviation, and TAB completes a reading.  The dictionaries are `skk-jisyo' and `skk-large-jisyo'.
With a positive argument, turn it on; with zero or a negative one, turn it off.
ARGS is optionally the argument that turns the mode on or off."
  (let ((on (modes--command args 'skk #f "SKK mode")))
    (skk--reset)
    (set! skk--mode 'hiragana)
    (skk--bind-keys on)
    on))

(global-set-key "C-\\" 'skk-mode)
