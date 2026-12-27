;;; org-lint.scm --- Org の書き方の誤りを調べる (org-lint.el の Scheme 版) -*- scheme -*-

;; Emacs の org-lint (org 9.7.11) を, rs-editor の Scheme で書き直したもの.
;;
;; 使い方: (require 'org-lint) と書く (org.scm を読んでいれば, 読まれている). M-x org-lint で, Org のバッファを調べ,
;; *Org Lint* のバッファに, 行, 信頼度, 警告, チェッカーの名前を並べる (RET で, その行に移る).
;; プログラムからは, (org-lint) が, Emacs と同じ形 ((ID (LINE TRUST DESCRIPTION CHECKER)) の並び) を返す.
;; 引数に, チェッカーの名前の並びを渡すと, それだけを動かす.
;;
;; Emacs と違う所:
;; - Emacs は, 構文木 (org-element) を作って調べる. ここは, 木が無いので, 行を種類 (見出し, ドロワー, ブロック,
;;   キーワード, リスト, 表, 段落など) に分けて, その上で調べる. 入れ子のリストの細かい構造は, 見ない.
;; - 言語の名前, 引数の値, 書き出しのキーワードは, `emacs -Q' から取った表を持つ. 利用者が足した言語や形式は知らない.
;; - "id:" のリンクの行き先は, 今のバッファの ID だけを探す (org-id の場所の一覧は無い).
;; - 信頼度は, Emacs と同じ (low, high, 付いていないものは nil).

(require 'org)

(define (org-lint--affiliated-records ast)
  ;; 親和的なキーワードの行の (記録 孤立か) の並び. 孤立とは, 続く要素が無いこと
  (let loop ((rest (org-lint--records ast)) (out '()))
    (cond ((null? rest) (reverse out))
          ((eq? (org-lint--kind (car rest)) 'affiliated)
           (loop (cdr rest) (cons (list (car rest) (not (org-lint--named-element? (cdr rest)))) out)))
          (else (loop (cdr rest) out)))))

(define (org-lint-orphaned-affiliated-keywords ast)
  "Report orphaned affiliated keywords in AST."
  (org-lint--filter-map
   (lambda (x)
     (let* ((r (car x)) (key (string-upcase (org-lint--keyword-key (org-lint--text r)))))
       (and (cadr x)
            (not (member key '("RESULT" "RESULTS")))
            (list (org-lint--start r) (format "Orphaned affiliated keyword: \"%s\"" key)))))
   (org-lint--affiliated-records ast)))

(define (org-lint-obsolete-affiliated-keywords ast)
  "Report obsolete affiliated keywords in AST."
  (org-lint--filter-map
   (lambda (x)
     (let* ((r (car x))
            (m (regexp-match "(?i)^[ \\t]*#\\+(DATA|LABEL|RESNAME|SOURCE|SRCNAME|TBLNAME|RESULT|HEADERS):" (org-lint--text r))))
       (and m (not (cadr x))
            (let ((key (string-upcase (cadr m))))
              (list (org-lint--start r)
                    (format "Obsolete affiliated keyword: \"%s\".  Use \"%s\" instead" key
                            (cond ((equal? key "HEADERS") "HEADER")
                                  ((equal? key "RESULT") "RESULTS")
                                  (else "NAME"))))))))
   (org-lint--affiliated-records ast)))

(define (org-lint-invalid-keyword-syntax ast)
  "Report keywords with an invalid syntax in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((m (regexp-match "^[ \\t]*#\\+([^ \\t:]*)(?: |$)" (org-lint--text r))))
       (and m
            (not (regexp-match "(?i)^(BEGIN|END)" (cadr m)))
            (not (regexp-match "(?i)^[ \\t]*#\\+(CAPTION|RESULTS)(\\[.*\\])?:(?: |$)" (org-lint--text r)))
            (list (org-lint--start r) (format "Possible missing colon in keyword \"%s\"" (cadr m))))))
   (org-lint--records ast)))

(define (org-lint-invalid-block ast)
  "Report invalid blocks in AST."
  (org-lint--filter-map
   (lambda (r)
     (let* ((text (org-lint--text r))
            (m (regexp-match-positions "(?i)^[ \\t]*#\\+(BEGIN|END)(?::|_[^ \\t]*)?[ \\t]*" text)))
       (and m
            (let ((name (string-trim text)))
              (cond ((and (regexp-match "(?i)^END" (substring text (car (cadr m)) (cadr (cadr m))))
                          (< (cadr (car m)) (string-length text)))
                     (list (org-lint--start r) (format "Invalid block closing line \"%s\"" name)))
                    ((not (member (org-lint--kind r)
                                  '(center-block comment-block dynamic-block example-block export-block
                                                 quote-block special-block src-block verse-block)))
                     (list (org-lint--start r) (format "Possible incomplete block \"%s\"" name)))
                    (else #f))))))
   (org-lint--records ast)))

(define org-lint--raw-kinds '(comment-block example-block export-block src-block verse-block))

(define (org-lint-incomplete-drawer ast)
  "Report incomplete drawers in AST."
  (let loop ((rest (org-lint--records ast)) (inside #f) (out '()))
    (if (null? rest)
        (reverse out)
        (let* ((r (car rest)) (kind (org-lint--kind r)) (text (org-lint--text r))
               (m (regexp-match org-lint--drawer-re text)))
          (cond
           ((member kind '(property-drawer node-property)) (loop (cdr rest) #f out))
           ((eq? kind 'drawer)
            (loop (cdr rest) (not (regexp-match org-lint--drawer-end-re text)) out))
           ((member kind org-lint--raw-kinds) (loop (cdr rest) inside out))
           ((and m inside)
            (loop (cdr rest) inside
                  (cons (list (org-lint--start r) (string-append "Possible misleading drawer entry " (org-lint--quote (string-trim text)))) out)))
           ((and m (not inside))
            (loop (cdr rest) inside
                  (cons (list (org-lint--start r) (string-append "Possible incomplete drawer " (org-lint--quote (string-trim text)))) out)))
           (else (loop (cdr rest) inside out)))))))

(define (org-lint-indented-diary-sexp ast)
  "Report indented diary-sexps in AST."
  (org-lint--filter-map
   (lambda (r)
     (and (regexp-match "^[ \\t]+%%\\(" (org-lint--text r))
          (not (member (org-lint--kind r) (cons 'diary-sexp org-lint--raw-kinds)))
          (list (org-lint--start r) "Possible indented diary-sexp")))
   (org-lint--records ast)))

(define (org-lint-misplaced-planning-info ast)
  "Report misplaced planning info lines in AST."
  (org-lint--filter-map
   (lambda (r)
     (and (regexp-match "(?i)^[ \\t]*(CLOSED|DEADLINE|SCHEDULED):" (org-lint--text r))
          (not (member (org-lint--kind r) (cons 'planning org-lint--raw-kinds)))
          (list (org-lint--start r) "Misplaced planning info line")))
   (org-lint--records ast)))

(define (org-lint-obsolete-properties-drawer ast)
  "Report obsolete properties drawers in AST."
  (org-lint--filter-map
   (lambda (r)
     (and (eq? (org-lint--kind r) 'drawer)
          (regexp-match "^[ \\t]*:PROPERTIES:[ \\t]*$" (org-lint--text r))
          (list (org-lint--start r) "Incorrect contents for PROPERTIES drawer")))
   (org-lint--records ast)))

;;; リンク

;; 角括弧のリンク "[[PATH][DESCRIPTION]]" の記録: (位置 PATH DESCRIPTION か #f 直後が "]" か)
(define (org-lint--links-of record)
  (let loop ((text (org-lint--text record)) (offset 0) (out '()))
    (let ((m (regexp-match-positions "\\[\\[([^\\]\\[]+)\\](?:\\[(.+?)\\])?\\]" text)))
      (if m
          (let* ((whole (car m)) (path (cadr m)) (desc (caddr m))
                 (end (cadr whole)))
            (loop (substring text end) (+ offset end)
                  (cons (list (+ (org-lint--start record) offset (car whole))
                              (substring text (car path) (cadr path))
                              (and desc (substring text (car desc) (cadr desc)))
                              (and (< end (string-length text)) (equal? (substring text end (+ end 1)) "]")))
                        out)))
          (reverse out)))))

(define (org-lint--links ast)
  (apply append (map org-lint--links-of (org-lint--text-records ast))))

(define org-lint--link-types '("file+sys" "file+emacs" "shell" "news" "mailto" "https" "http" "ftp" "help" "elisp" "id"))

;; リンクの種類と, 種類を除いた PATH: (種類 PATH 応用). 種類は custom-id, fuzzy, file, ほか
(define (org-lint--link-type path)
  (let ((m (regexp-match "^([A-Za-z][-A-Za-z0-9+._]*):(.*)$" path)))
    (cond
     ((regexp-match "^#" path) (list "custom-id" (substring path 1) #f))
     ((regexp-match "^\\(.*\\)$" path) (list "coderef" (substring path 1 (- (string-length path) 1)) #f))
     ((and m (equal? (cadr m) "file")) (list "file" (caddr m) #f))
     ((and m (member (cadr m) org-lint--link-types))
      (if (regexp-match "^file\\+" (cadr m))
          (list "file" (caddr m) (substring (cadr m) 5))
          (list (cadr m) (caddr m) #f)))
     ((regexp-match "^(/|\\./|\\.\\./|~)" path) (list "file" path #f))
     (else (list "fuzzy" path #f)))))

(define (org-lint--normalize str)
  (string-downcase
   (string-join (filter (lambda (w) (not (equal? w ""))) (split-string (org-replace-all str "\t" " ") " ")) " ")))

;; 最初に合った RE を TO に置き換える (TO は文字そのもの)
(define (org-lint--replace-first re str to)
  (let ((m (regexp-match-positions re str)))
    (if m
        (string-append (substring str 0 (car (car m))) to (substring str (cadr (car m))))
        str)))

;; STR の中の CH (1 文字の文字列) の数
(define (org-lint--count-char ch str)
  (let loop ((i 0) (n 0))
    (if (>= i (string-length str))
        n
        (loop (+ i 1) (if (equal? (substring str i (+ i 1)) ch) (+ n 1) n)))))

(define (org-lint--headline-title text)
  ;; 見出しの題 (星, TODO のキーワード, 優先度, タグを除く)
  (let* ((t1 (org-lint--strip-stars text))
         (t2 (org-lint--replace-first "^(TODO|DONE)( +|$)" t1 ""))
         (t3 (org-lint--replace-first "^\\[#[A-Z0-9]+\\]( +|$)" t2 "")))
    (org-lint--replace-first "[ \\t]+:[[:alnum:]_@#%:]+:[ \\t]*$" t3 "")))

(define (org-lint--fuzzy-destinations ast)
  ;; (headline の題の並び 対象と NAME の並び)
  (list
   (map (lambda (r) (org-lint--normalize (org-lint--headline-title (org-lint--text r))))
        (org-lint--records-of ast 'headline))
   (append
    (apply append
           (map (lambda (r) (map (lambda (t) (org-lint--normalize (string-join (car t) " ")))
                                 (org-lint--targets (org-lint--text r))))
                (org-lint--text-records ast)))
    (org-lint--filter-map
     (lambda (r)
       (let ((m (regexp-match "(?i)^[ \\t]*#\\+NAME:[ \\t]*(.*?)[ \\t]*$" (org-lint--text r))))
         (and m (org-lint--normalize (cadr m)))))
     (org-lint--records-of ast 'affiliated)))))

(define (org-lint-invalid-custom-id-link ast)
  "Report links to unknown custom IDs in AST."
  (let ((ids (org-lint--filter-map
              (lambda (r) (let ((p (org-lint--node-property r)))
                            (and p (equal? (string-upcase (car p)) "CUSTOM_ID") (cadr p))))
              (org-lint--records-of ast 'node-property))))
    (org-lint--filter-map
     (lambda (l)
       (let ((info (org-lint--link-type (cadr l))))
         (and (equal? (car info) "custom-id") (not (member (cadr info) ids))
              (list (car l) (format "Unknown custom ID \"%s\"" (cadr info))))))
     (org-lint--links ast))))

(define (org-lint-invalid-fuzzy-link ast)
  "Report fuzzy links without a destination in AST."
  (let* ((dest (org-lint--fuzzy-destinations ast)))
    (org-lint--filter-map
     (lambda (l)
       (let ((info (org-lint--link-type (cadr l))))
         (and (equal? (car info) "fuzzy")
              (let* ((path (cadr info))
                     (heading-only (regexp-match "^\\*" path))
                     (name (if heading-only (substring path 1) path))
                     (key (org-lint--normalize name)))
                (and (not (member key (car dest)))
                     (or heading-only (not (member key (cadr dest))))
                     (list (car l) (format "Unknown fuzzy location \"%s\"" name)))))))
     (org-lint--links ast))))

(define (org-lint--buffer-directory)
  (let ((file (buffer-file-name)))
    (if file
        (org-lint--replace-first "[^/]*$" file "")
        "")))

(define (org-lint-link-to-local-file ast)
  "Report links to nonexistent local files in AST."
  (org-lint--filter-map
   (lambda (l)
     (let ((info (org-lint--link-type (cadr l))))
       (and (equal? (car info) "file")
            (let* ((raw (cadr info))
                   (path (org-lint--replace-first "::.*$" raw ""))
                   (full (if (equal? (org-lint--buffer-directory) "") path (expand-file-name path (org-lint--buffer-directory)))))
              (and (not (file-exists? full))
                   (list (car l) (string-append "Link to non-existent local file " (org-lint--quote path))))))))
   (org-lint--links ast)))

(define (org-lint-file-application ast)
  "Report deprecated file+application links in AST."
  (org-lint--filter-map
   (lambda (l)
     (let ((info (org-lint--link-type (cadr l))))
       (and (caddr info)
            (list (car l) (format "Deprecated \"file+%s\" link type" (caddr info))))))
   (org-lint--links ast)))

(define (org-lint--obsolete-percent? uri)
  ;; "%XX" が, 25 5B 5D 20 だけで, 1 つはあるとき #t
  (let loop ((rest uri) (found #f))
    (let ((m (regexp-match-positions "%(..)?" rest)))
      (cond ((not m) found)
            ((and (cadr m) (member (substring rest (car (cadr m)) (cadr (cadr m))) '("25" "5B" "5D" "20")))
             (loop (substring rest (cadr (car m))) #t))
            (else #f)))))

(define (org-lint-percent-encoding-link-escape ast)
  "Report links escaped with obsolete percent-encoding in AST."
  (org-lint--filter-map
   (lambda (l)
     (let ((info (org-lint--link-type (cadr l))))
       (and (org-lint--obsolete-percent? (if (equal? (car info) "fuzzy") (cadr l) (cadr info)))
            (list (car l) "Link escaped with obsolete percent-encoding syntax"))))
   (org-lint--links ast)))

(define (org-lint-confusing-brackets ast)
  "Report brackets after the end of a link in AST."
  (org-lint--filter-map
   (lambda (l) (and (list-ref l 3) (list (car l) "Trailing ']' after link end")))
   (org-lint--links ast)))

(define (org-lint-brackets-inside-description ast)
  "Report unbalanced brackets in link descriptions in AST."
  (org-lint--filter-map
   (lambda (l)
     (let ((desc (caddr l)))
       (and desc
            (> (org-lint--count-char "[" desc) (org-lint--count-char "]" desc))
            (list (car l)
                  (format "No closing ']' matches '[' in link description: %s" desc)))))
   (org-lint--links ast)))

;;; キーワード

;; キーワード KEY の行の (記録 値) の並び
(define (org-lint--keywords-named ast key)
  (org-lint--filter-map
   (lambda (r)
     (let ((m (regexp-match "^[ \\t]*#\\+([^ \\t:]+)(?:\\[.*\\])?:(?: +(.*?))?[ \\t]*$" (org-lint--text r))))
       (and m (equal? (string-upcase (cadr m)) key)
            (list r (if (caddr m) (caddr m) "")))))
   (org-lint--records-of ast 'keyword)))

(define org-lint--babel-header-names
  '("cache" "cmdline" "colnames" "comments" "eval" "exports" "epilogue" "file" "file-desc" "file-ext"
    "file-mode" "hlines" "mkdirp" "no-expand" "noeval" "noweb" "noweb-ref" "noweb-sep" "noweb-prefix"
    "output-dir" "padline" "post" "prologue" "results" "rownames" "sep" "session" "shebang" "tangle"
    "tangle-mode" "var" "wrap"))

(define (org-lint-deprecated-header-syntax ast)
  "Report the deprecated syntax for header arguments in AST."
  (append
   (org-lint--filter-map
    (lambda (k)
      (let ((m (regexp-match (string-append "(?i)^(" (string-join org-lint--babel-header-names "|") ")[ \\t]") (cadr k))))
        (and m (list (org-lint--start (car k))
                     (format "Deprecated syntax for \"%s\".  Use header-args instead" (cadr m))))))
    (org-lint--keywords-named ast "PROPERTY"))
   (org-lint--filter-map
    (lambda (r)
      (let ((p (org-lint--node-property r)))
        (and p (member (string-downcase (car p)) org-lint--babel-header-names)
             (list (org-lint--start r)
                   (format "Deprecated syntax for \"%s\".  Use :header-args: instead" (car p))))))
    (org-lint--records-of ast 'node-property))))

(define (org-lint--url? str) (regexp-match "^[A-Za-z][A-Za-z0-9+.-]*://" str))

(define (org-lint--strip-quotes str)
  (if (regexp-match "^\".*\"$" str) (substring str 1 (- (string-length str) 1)) str))

(define (org-lint--file-missing? file)
  (let ((dir (org-lint--buffer-directory)))
    (not (file-exists? (if (equal? dir "") file (expand-file-name file dir))))))

(define (org-lint-non-existent-setupfile-parameter ast)
  "Report nonexistent setup files in AST."
  (org-lint--filter-map
   (lambda (k)
     (let ((file (org-lint--strip-quotes (cadr k))))
       (and (not (org-lint--url? file)) (org-lint--file-missing? file)
            (list (org-lint--start (car k)) (string-append "Non-existent setup file " (org-lint--quote file))))))
   (org-lint--keywords-named ast "SETUPFILE")))

(define (org-lint-wrong-include-link-parameter ast)
  "Report wrong INCLUDE keyword parameters in AST."
  (org-lint--filter-map
   (lambda (k)
     (let ((m (regexp-match "^(\".+?\"|[^ \\t]+)[ \\t]*" (cadr k))))
       (if (not m)
           (list (org-lint--start (car k)) "Missing location argument in INCLUDE keyword")
           (let* ((path (org-lint--strip-quotes (cadr m)))
                  (file (org-lint--replace-first "::.*$" path "")))
             (and (not (equal? file "")) (not (org-lint--url? file)) (org-lint--file-missing? file)
                  (list (org-lint--start (car k)) "Non-existent file argument in INCLUDE keyword"))))))
   (org-lint--keywords-named ast "INCLUDE")))

(define (org-lint-obsolete-include-markup ast)
  "Report obsolete markup in INCLUDE keywords in AST."
  (org-lint--filter-map
   (lambda (k)
     (let ((m (regexp-match "(?i)^(?:\".+\"|[^ \\t]+)[ \\t]+(ASCII|BEAMER|HTML|LATEX|MAN|MARKDOWN|MD|ODT|ORG|TEXINFO)" (cadr k))))
       (and m (list (org-lint--start (car k))
                    (format "Obsolete markup \"%s\" in INCLUDE keyword.  Use \"export %s\" instead" (cadr m) (cadr m))))))
   (org-lint--keywords-named ast "INCLUDE")))

(define (org-lint-inactive-planning ast)
  "Report inactive timestamps in planning lines in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((scheduled (regexp-match "(?i)SCHEDULED:[ \\t]+\\[" (org-lint--text r)))
           (deadline (regexp-match "(?i)DEADLINE:[ \\t]+\\[" (org-lint--text r))))
       (cond (scheduled (list (org-lint--start r) "Inactive timestamp in SCHEDULED will not appear in agenda."))
             (deadline (list (org-lint--start r) "Inactive timestamp in DEADLINE will not appear in agenda."))
             (else #f))))
   (org-lint--records-of ast 'planning)))

;;; キーワードと要素

(define (org-lint-regular-keyword-before-affiliated ast)
  "Report independent keywords preceding affiliated keywords in AST."
  (let loop ((rest (org-lint--records ast)) (out '()))
    (if (null? rest)
        (reverse out)
        (let ((r (car rest)) (tail (cdr rest)))
          (loop tail
                (if (and (eq? (org-lint--kind r) 'keyword)
                         (pair? tail)
                         (eq? (org-lint--kind (car tail)) 'affiliated)
                         (org-lint--named-element? (cdr tail)))
                    (cons (list (org-lint--start r)
                                (format "Independent keyword %s may be confused with affiliated keywords below"
                                        (string-upcase (org-lint--keyword-key (org-lint--text r)))))
                          out)
                    out))))))

(define (org-lint--skip-paired str open close)
  ;; STR が OPEN で始まれば, 対の CLOSE の後ろを返す. そうでなければ STR
  (if (and (> (string-length str) 0) (equal? (substring str 0 1) open))
      (let loop ((i 0) (depth 0))
        (if (>= i (string-length str))
            str
            (let* ((ch (substring str i (+ i 1)))
                   (next (cond ((equal? ch open) (+ depth 1)) ((equal? ch close) (- depth 1)) (else depth))))
              (if (= next 0) (substring str (+ i 1)) (loop (+ i 1) next)))))
      str))

(define (org-lint-invalid-babel-call-block ast)
  "Report invalid Babel call blocks in AST."
  (org-lint--filter-map
   (lambda (k)
     (let* ((value (cadr k))
            (call (cadr (regexp-match "^([^\\[\\]()]*)" value)))
            (rest (substring value (string-length call)))
            (end-header (string-trim (org-lint--skip-paired (org-lint--skip-paired rest "[" "]") "(" ")"))))
       (cond ((equal? call "") (list (org-lint--start (car k)) "Invalid syntax in babel call block"))
             ((regexp-match "^\\[.*\\]$" end-header)
              (list (org-lint--start (car k)) "Babel call's end header must not be wrapped within brackets"))
             (else #f))))
   (org-lint--keywords-named ast "CALL")))

(define (org-lint--level text)
  ;; 見出し TEXT の星の数
  (string-length (cadr (regexp-match "^(\\*+)" text))))

(define (org-lint--extraneous? records level)
  ;; 脚注の節の中身 RECORDS に, 脚注の定義でないものがあるか. 定義は, 空行が 2 つ続くまで
  (let loop ((rest records) (definition #f) (blanks 0))
    (if (null? rest)
        #f
        (let* ((r (car rest)) (kind (org-lint--kind r)) (text (org-lint--text r)))
          (cond
           ((eq? kind 'headline)
            (cond ((<= (org-lint--level text) level) #f)
                  ((regexp-match "^COMMENT( |$)" (org-lint--headline-title text)) (loop (cdr rest) #f 0))
                  (else #t)))
           ((eq? kind 'blank) (loop (cdr rest) (and definition (< blanks 1)) (+ blanks 1)))
           ((eq? kind 'footnote-definition) (loop (cdr rest) #t 0))
           ((or definition (member kind '(comment comment-block property-drawer node-property drawer-end planning)))
            (loop (cdr rest) definition 0))
           (else #t))))))

(define (org-lint-extraneous-element-in-footnote-section ast)
  "Report non-footnote definitions in the footnote section of AST."
  (let loop ((rest (org-lint--records ast)) (out '()))
    (if (null? rest)
        (reverse out)
        (let ((r (car rest)))
          (loop (cdr rest)
                (if (and (eq? (org-lint--kind r) 'headline)
                         (equal? (org-lint--headline-title (org-lint--text r)) "Footnotes")
                         (org-lint--extraneous? (cdr rest) (org-lint--level (org-lint--text r))))
                    (cons (list (org-lint--start r) "Extraneous elements in footnote section are not exported") out)
                    out))))))

(define (org-lint--alignment-reports start value)
  (let ((center (regexp-match ":center[ \\t]+([^ \\t]+)" value))
        (align (regexp-match ":align[ \\t]+([^ \\t]+)" value))
        (message "\"%s\" not a supported value for #+ATTR_ORG keyword attribute \"%s\"."))
    (append
     (if (and center (not (equal? (cadr center) "t")))
         (list (list start (format message (cadr center) ":center")))
         '())
     (if (and align (not (member (cadr align) '("left" "center" "right"))))
         (list (list start (format message (cadr align) ":align")))
         '()))))

(define (org-lint-invalid-image-alignment ast)
  "Report unsupported alignment attributes of the images in AST."
  ;; START と VALUE は, 続いている親和的なキーワードの始めと, 最初の ATTR_ORG の値
  (let loop ((rest (org-lint--records ast)) (start #f) (value #f) (out '()))
    (if (null? rest)
        out
        (let ((r (car rest)))
          (if (eq? (org-lint--kind r) 'affiliated)
              (let ((m (regexp-match "(?i)^[ \\t]*#\\+ATTR_ORG:[ \\t]*(.*)$" (org-lint--text r))))
                (loop (cdr rest) (or start (org-lint--start r)) (or value (and m (cadr m))) out))
              (loop (cdr rest) #f #f
                    (if (and value (eq? (org-lint--kind r) 'paragraph))
                        (append out (org-lint--alignment-reports start value))
                        out)))))))

(define (org-lint--repeater key text)
  ;; 予定の行 TEXT の KEY の日時の繰り返し (種類 値 単位). 累積 (+, ++) でなければ #f
  (let* ((stamp (regexp-match (string-append key ":[ \\t]*<([^>]*)>") text))
         (m (and stamp (regexp-match "(?:^| )(\\.\\+|\\+\\+|\\+)([0-9]+)([hdwmy])" (cadr stamp)))))
    (and m (not (equal? (cadr m) ".+")) (> (string->number (caddr m)) 0)
         (list (cadr m) (string->number (caddr m)) (list-ref m 3)))))

(define (org-lint-mismatched-planning-repeaters ast)
  "Report mismatched repeaters in the planning lines of AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((scheduled (org-lint--repeater "SCHEDULED" (org-lint--text r)))
           (deadline (org-lint--repeater "DEADLINE" (org-lint--text r))))
       (and scheduled deadline (not (equal? scheduled deadline))
            (list (org-lint--start r) "Different repeaters in SCHEDULED and DEADLINE timestamps."))))
   (org-lint--records-of ast 'planning)))

(define (org-lint-non-existent-bibliography ast)
  "Report nonexistent bibliography files in AST."
  (org-lint--filter-map
   (lambda (k)
     (let ((file (org-lint--strip-quotes (cadr k))))
       (and (not (regexp-match "^/[^/:|]+:" file)) (org-lint--file-missing? file)
            (list (org-lint--start (car k)) (string-append "Non-existent bibliography " (org-lint--quote file))))))
   (org-lint--keywords-named ast "BIBLIOGRAPHY")))

;;; 引用

(define org-lint--citation-prefix "\\[cite(?:/[/_\\-A-Za-z0-9]+)?:[ \\t]*")

(define (org-lint--paragraph-rest records)
  ;; RECORDS の先頭の行と, 続く段落の行をつなげた文字
  (let loop ((rest (cdr records)) (text (org-lint--text (car records))))
    (if (and (pair? rest) (eq? (org-lint--kind (car rest)) 'paragraph))
        (loop (cdr rest) (string-append text "\n" (org-lint--text (car rest))))
        text)))

;; 段落ごとの (始めの位置 完全な引用があるか 不完全な引用があるか)
(define (org-lint--citations ast)
  (let loop ((rest (org-lint--records ast)) (inside #f) (out '()))
    (if (null? rest)
        (reverse out)
        (let* ((r (car rest)) (kind (org-lint--kind r)))
          (cond
           ((and inside (eq? kind 'paragraph)) (loop (cdr rest) #t out))
           ((not (member kind org-lint--text-kinds)) (loop (cdr rest) #f out))
           (else
            (let scan ((text (org-lint--paragraph-rest rest)) (complete #f) (incomplete #f))
              (let ((m (regexp-match-positions org-lint--citation-prefix text)))
                (if m
                    (let* ((after (substring text (cadr (car m))))
                           (whole (regexp-match "^[^\\[\\]]*@[^ \\t\\n;\\]]+[^\\[\\]]*\\]" after)))
                      (scan after (or complete (and whole #t)) (or incomplete (not whole))))
                    (loop (cdr rest) (eq? kind 'paragraph)
                          (cons (list (org-lint--start r) complete incomplete) out)))))))))))

(define (org-lint-missing-print-bibliography ast)
  "Report a missing PRINT_BIBLIOGRAPHY keyword in AST."
  (if (and (pair? (filter cadr (org-lint--citations ast)))
           (null? (org-lint--keywords-named ast "PRINT_BIBLIOGRAPHY")))
      (let ((last (car (reverse (org-lint--records ast)))))
        (list (list (+ (org-lint--start last) (string-length (org-lint--text last)))
                    "Possibly missing \"PRINT_BIBLIOGRAPHY\" keyword")))
      '()))

(define (org-lint-incomplete-citation ast)
  "Report incomplete citation objects in AST."
  (org-lint--filter-map
   (lambda (c) (and (caddr c) (list (car c) "Possibly incomplete citation markup")))
   (org-lint--citations ast)))

;;; リスト

(define (org-lint--indent text)
  (string-length (cadr (regexp-match "^([ \\t]*)" text))))

(define (org-lint--deeper stack indent)
  ;; STACK ((字下げ 番号) の並び. 内側が先) から, 字下げが INDENT より深いものを除く
  (if (and (pair? stack) (> (car (car stack)) indent))
      (org-lint--deeper (cdr stack) indent)
      stack))

(define (org-lint-item-number ast)
  "Report inconsistent item numbers in the lists of AST."
  (let loop ((rest (org-lint--records ast)) (stack '()) (blanks 0) (out '()))
    (if (null? rest)
        (reverse out)
        (let* ((r (car rest)) (kind (org-lint--kind r)) (text (org-lint--text r)))
          (cond
           ((eq? kind 'headline) (loop (cdr rest) '() 0 out))
           ((eq? kind 'blank) (loop (cdr rest) (if (< blanks 1) stack '()) (+ blanks 1) out))
           (else
            (let ((m (regexp-match "^[ \\t]*(([0-9]+)[.)](?:[ \\t]+|$)|[-+*][ \\t]+)(?:\\[@(?:start:)?([0-9]+)\\])?" text))
                  (indent (org-lint--indent text)))
              (if (and m (eq? kind 'item))
                  (let* ((outer (org-lint--deeper stack indent))
                         (sibling (and (pair? outer) (= (car (car outer)) indent)))
                         (counter (and (list-ref m 3) (string->number (list-ref m 3))))
                         (number (cond (counter counter) (sibling (+ (cadr (car outer)) 1)) (else 1)))
                         (bullet (and (caddr m) (string->number (caddr m)))))
                    (loop (cdr rest)
                          (cons (list indent number) (if sibling (cdr outer) outer))
                          0
                          (if (and bullet (not counter) (not (= bullet number)))
                              (cons (list (org-lint--start r)
                                          (format "Bullet counter \"%s\" is not the same with item position %d.  Consider adding manual [@%d] counter."
                                                  (cadr m) number bullet))
                                    out)
                              out)))
                  (loop (cdr rest) (org-lint--deeper stack (- indent 1)) 0 out)))))))))

;;; 書き出し

;; =...= と ~...~ の中身を, 同じ長さの文字にする
(define (org-lint--mask-verbatim text)
  (let ((m (regexp-match-positions "(?:^|[ \\t({'\"])(=[^ \\t](?:[^=]*[^ \\t])?=|~[^ \\t](?:[^~]*[^ \\t])?~)" text)))
    (if m
        (let ((start (car (cadr m))) (end (cadr (cadr m))))
          (string-append (substring text 0 start)
                         (org-repeat "x" (- end start))
                         (org-lint--mask-verbatim (substring text end))))
        text)))

(define (org-lint--ambiguous-dollars text)
  ;; "$." と数字の並びの, 後ろの位置
  (let loop ((rest text) (offset 0) (out '()))
    (let ((m (regexp-match-positions "\\$\\.[0-9]" rest)))
      (if m
          (let ((end (cadr (car m))))
            (loop (substring rest end) (+ offset end) (cons (+ offset end) out)))
          (reverse out)))))

(define (org-lint-LaTeX-$-ambiguous ast)
  "Report the text that looks like a LaTeX fragment boundary in AST."
  (apply append
         (map (lambda (r)
                (map (lambda (i)
                       (list (+ (org-lint--start r) i)
                             "$ symbol potentially matching LaTeX fragment boundary.  Consider using \\dollar entity."))
                     (org-lint--ambiguous-dollars (org-lint--mask-verbatim (org-lint--text r)))))
              (org-lint--text-records ast))))

(define (org-lint-beamer-frame ast)
  "Report the occurrences of the beamer frame environment in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((m (regexp-match-positions "\\\\(begin|end)\\{orgframe\\}" (org-lint--text r))))
       (and m (list (+ (org-lint--start r) (car (car m)))
                    "Beamer frame name may cause error when exporting.  Consider customizing `org-beamer-frame-environment'."))))
   (org-lint--records ast)))

;;; Babel のヘッダーの引数

(define org-lint--header-arg-names
  (cons "dir" org-lint--babel-header-names))

;; I の括弧に対する括弧の次の位置か #f (`org-babel-balanced-split' と同じ数え方)
(define (org-lint--balanced-end str i)
  (let loop ((j (+ i 1)) (openings (list (substring str i (+ i 1)))))
    (cond ((null? openings) j)
          ((>= j (string-length str)) #f)
          (else
           (let ((ch (substring str j (+ j 1))))
             (loop (+ j 1)
                   (cond ((member ch '("(" "[")) (cons ch openings))
                         ((or (and (equal? ch "]") (equal? (car openings) "["))
                              (and (equal? ch ")") (equal? (car openings) "(")))
                          (cdr openings))
                         (else openings))))))))

;; I の引用符を閉じる引用符の次の位置か #f
(define (org-lint--quote-end str i)
  (let ((m (regexp-match-positions "[^\\\\]\"" (substring str i))))
    (and m (+ i (cadr (car m))))))

;; STR を, 空白の後の ":" で分ける. 括弧と引用符の中は分けない
(define (org-lint--split-headers str)
  (let loop ((i 0) (partial "") (out '()))
    (define (flush text) (if (equal? text "") out (append out (list text))))
    (if (>= i (string-length str))
        (flush partial)
        (let* ((ch (substring str i (+ i 1)))
               (prev (if (> i 0) (substring str (- i 1) i) ""))
               (end (cond ((member ch '("(" "[")) (org-lint--balanced-end str i))
                          ((and (equal? ch "\"") (not (equal? prev "\\"))) (org-lint--quote-end str i))
                          (else #f))))
          (cond
           ((and (equal? ch ":") (member prev '(" " "\t")))
            (loop (+ i 1) "" (flush (substring partial 0 (- (string-length partial) 1)))))
           (end (loop end (string-append partial (substring str i end)) out))
           (else (loop (+ i 1) (string-append partial ch) out)))))))

;; STR の引数の (名前 値があるか) の並び
(define (org-lint--parse-headers str)
  (if (not (org-lint--string-nw? str))
      '()
      (let ((pieces (org-lint--split-headers str)))
        (map (lambda (piece)
               (let ((m (regexp-match "([^ \\t\\n]+)[ \\t\\n]+([^ \\t\\n].*)" piece)))
                 (if m (list (cadr m) (string-trim (caddr m))) (list (string-trim piece) #f))))
             (cons (car pieces) (map (lambda (p) (string-append ":" p)) (cdr pieces)))))))

;; STR が OPEN で始まれば (対の中身 残り), そうでなければ ("" STR)
(define (org-lint--paired str open close)
  (let ((rest (org-lint--skip-paired str open close)))
    (if (equal? rest str)
        (list "" str)
        (list (substring str 1 (- (string-length str) (string-length rest) 1)) rest))))

;; インラインの call_name と src_lang の (位置 種類 言語 引数の文字の並び)
(define (org-lint--inline-blocks record)
  (let loop ((text (org-lint--mask-verbatim (org-lint--text record))) (offset 0) (out '()))
    (let ((m (regexp-match-positions "(?:^|[^[:alnum:]])(call|src)_([^ \\t\\[({]+)" text)))
      (if (not m)
          (reverse out)
          (let* ((start (car (cadr m)))
                 (call? (equal? (substring text start (cadr (cadr m))) "call"))
                 (name (substring text (car (caddr m)) (cadr (caddr m))))
                 (end (cadr (car m)))
                 (inside (org-lint--paired (substring text end) "[" "]"))
                 (body (org-lint--paired (cadr inside) (if call? "(" "{") (if call? ")" "}")))
                 (tail (org-lint--paired (cadr body) "[" "]"))
                 (found (not (equal? (cadr body) (cadr inside)))))
            (loop (substring text end) (+ offset end)
                  (if found
                      (cons (list (+ (org-lint--start record) offset start)
                                  (if call? 'call 'src)
                                  (if call? #f name)
                                  (if call? (list (car inside) (car tail)) (list (car inside))))
                            out)
                      out)))))))

;; #+CALL: の行の (中の引数 後ろの引数)
(define (org-lint--call-headers value)
  (let* ((call (cadr (regexp-match "^([^\\[\\]()]*)" value)))
         (inside (org-lint--paired (substring value (string-length call)) "[" "]"))
         (arguments (org-lint--paired (cadr inside) "(" ")")))
    (list (car inside) (string-trim (cadr arguments)))))

;; ソースブロックと呼び出しの (位置 種類 言語 引数の文字の並び), 上から順に
(define (org-lint--babel-data ast)
  (let loop ((rest (org-lint--records ast)) (headers '()) (out '()))
    (if (null? rest)
        (reverse out)
        (let* ((r (car rest)) (kind (org-lint--kind r)) (text (org-lint--text r))
               (begin (and (eq? kind 'src-block)
                           (regexp-match "(?i)^[ \\t]*#\\+BEGIN_SRC(?:[ \\t]+([^ \\t]+))?(?:[ \\t]+(?:-l \"[^\"]*\"|[-+][A-Za-z0-9]+(?: +[0-9]+)?))*(.*)$" text))))
          (cond
           ((eq? kind 'affiliated)
            (let ((m (regexp-match "(?i)^[ \\t]*#\\+HEADERS?:[ \\t]*(.*)$" text)))
              (loop (cdr rest) (if m (append headers (list (cadr m))) headers) out)))
           (begin
             (loop (cdr rest) '()
                   (cons (list (org-lint--start r) 'block (cadr begin)
                               (cons (string-trim (caddr begin)) headers))
                         out)))
           ((and (eq? kind 'keyword) (equal? (string-upcase (org-lint--keyword-key text)) "CALL"))
            (let ((value (cadr (regexp-match "^[^:]*:[ \\t]*(.*?)[ \\t]*$" text))))
              (loop (cdr rest) '() (cons (list (org-lint--start r) 'call #f (org-lint--call-headers value)) out))))
           ((member kind org-lint--text-kinds)
            (loop (cdr rest) '() (append (reverse (org-lint--inline-blocks r)) out)))
           (else (loop (cdr rest) '() out)))))))

;; header-args を決める PROPERTY の行と節の性質の (位置 種類 言語 引数の文字の並び)
(define (org-lint--header-properties ast)
  (define (entry r name value)
    (let ((m (regexp-match "(?i)^header-args(?::([^ \\t+]+))?\\+?$" name)))
      (and m (list (org-lint--start r) 'property (cadr m) (list value)))))
  (append
   (org-lint--filter-map
    (lambda (k)
      (let ((m (regexp-match "^([^ \\t]+) *(.*)$" (cadr k))))
        (and m (entry (car k) (cadr m) (caddr m)))))
    (org-lint--keywords-named ast "PROPERTY"))
   (org-lint--filter-map
    (lambda (r)
      (let ((p (org-lint--node-property r)))
        (and p (entry r (car p) (cadr p)))))
    (org-lint--records-of ast 'node-property))))

;; DATA の引数を順に CHECK (位置 言語 名前 値があるか) へ渡し, 返った報告を, Emacs と同じく後のものから並べる
(define (org-lint--header-reports data check)
  (let loop ((rest (apply append
                          (map (lambda (datum)
                                 (map (lambda (header)
                                        (list (car datum) (caddr datum) (car header) (cadr header)))
                                      (apply append (map org-lint--parse-headers (list-ref datum 3)))))
                               data)))
             (out '()))
    (if (null? rest)
        out
        (let ((report (apply check (car rest))))
          (loop (cdr rest) (if report (cons report out) out))))))

(define (org-lint-wrong-header-argument ast)
  "Report unknown header arguments of Babel in AST."
  (org-lint--header-reports
   (append (org-lint--babel-data ast) (org-lint--header-properties ast))
   (lambda (position language name _value)
     (cond ((not (regexp-match "^:" name))
            (list position (format "Missing colon in header argument \"%s\"" name)))
           ((or (member (substring name 1) org-lint--header-arg-names)
                (and (equal? (substring name 1) "lexical") (or (not language) (equal? language "emacs-lisp"))))
            #f)
           (else (list position (format "Unknown header argument \"%s\"" name)))))))

(define (org-lint-empty-header-argument ast)
  "Report header arguments of Babel without a value in AST."
  (org-lint--header-reports
   (org-lint--babel-data ast)
   (lambda (position _language name value)
     (and (not value) (list position (format "Empty value in header argument \"%s\"" name))))))

;;; コードの参照

(define (org-lint--ends-with? text end)
  (let ((start (- (string-length text) (string-length end))))
    (and (>= start 0) (equal? (substring text start) end))))

;; ソースと例のブロックの行の中に, 参照の名前 LABEL があるか
(define (org-lint--coderef? ast label)
  (let loop ((rest (org-lint--records ast)) (format-string "(ref:%s)"))
    (if (null? rest)
        #f
        (let* ((r (car rest)) (text (org-lint--text r))
               (begin (regexp-match "(?i)^[ \\t]*#\\+BEGIN_(?:SRC|EXAMPLE)(?: |$)" text))
               (custom (and begin (regexp-match " -l \"([^\"]*)\"" text))))
          (cond (begin (loop (cdr rest) (if custom (cadr custom) "(ref:%s)")))
                ((and (member (org-lint--kind r) '(src-block example-block))
                      (org-lint--ends-with? (string-trim text) (org-replace-all format-string "%s" label)))
                 #t)
                (else (loop (cdr rest) format-string)))))))

(define (org-lint-invalid-coderef-link ast)
  "Report \"coderef\" links with unknown destination in AST."
  (org-lint--filter-map
   (lambda (l)
     (let ((info (org-lint--link-type (cadr l))))
       (and (equal? (car info) "coderef")
            (not (org-lint--coderef? ast (cadr info)))
            (list (car l) (format "Unknown coderef \"%s\"" (cadr info))))))
   (org-lint--links ast)))

(define org-lint--languages
  (split-string
   (string-append
    "*table--cell-describe Buffer-menu Buffer-menu-group-by C C++ Info LaTeX TeX abbrev add-minor allout "
    "allout-widgets antlr archive array artist ash asm authinfo auto-composition auto-compression auto-encryption "
    "auto-fill auto-image-file auto-insert auto-lower auto-raise auto-revert auto-revert-tail auto-save "
    "auto-save-visited autoconf awk bash bash-ts bash2 bat beamer bibtex bibtex-style binary-overwrite blink-cursor "
    "bovine-grammar buffer-face bug-reference bug-reference-prog button c c++ c++-ts c-initialize-cc c-or-c++ "
    "c-or-c++-ts c-ts calc calendar capitalized-words cfengine-auto cfengine2 cfengine3 change-log checkdoc-minor "
    "cl-font-lock-built-in cl-old-struct-compat clean cmake-ts column-number comint comint-fontify-input "
    "common-lisp compilation compilation-minor compilation-shell-minor completion-in-region completion-list "
    "completion-preview conf conf-colon conf-desktop conf-javaprop conf-ppd conf-space conf-toml conf-unix "
    "conf-windows conf-xdefaults context-menu cperl cpp csh csharp csharp-ts css css-ts cua cua-rectangle-mark "
    "cua-selection current-input cursor-face-highlight cursor-intangible cursor-sensor custom-group-of "
    "custom-set-minor customize cvs-status cwarn dash dcl decipher define-derived define-generic "
    "define-global-minor define-globalized-minor define-minor delete-selection delphi describe describe-minor "
    "desktop desktop-save diary dictionary dictionary-tooltip diff diff-minor dired dirtrack display-battery "
    "display-fill-column-indicator display-line-numbers display-time ditaa dns doc-view doc-view-minor "
    "dockerfile-ts doctex dot double dsssl dtksh dynamic-completion easy-mmode-define-global "
    "easy-mmode-define-minor ebrowse-member ebrowse-tree edit-abbrevs editorconfig editorconfig-conf eldoc "
    "electric-indent electric-indent-local electric-layout electric-layout-local electric-pair electric-pair-local "
    "electric-quote electric-quote-local elide-head elisp elisp-byte-code elixir-ts emacs-authors emacs-lisp "
    "emacs-lock emacs-news emacs-news-view enriched epa-global-mail epa-mail erts es eshell etags-regen etc-authors "
    "eww f90 fido fido-vertical file-name-shadow flymake flyspell flyspell-prog follow font-lock font-lock-change "
    "font-lock-value-in-major footnote forms fortran frame--current-background frame--current-backround "
    "frame-set-background frame-terminal-default-bg fringe fundamental gdb-script generic get-scroll-bar glasses "
    "global-auto-composition global-auto-revert global-completion-preview global-cwarn global-dictionary-tooltip "
    "global-display-fill-column-indicator global-display-line-numbers global-ede global-eldoc global-font-lock "
    "global-goto-address global-hi-lock global-highlight-changes global-hl-line global-prettify-symbols "
    "global-reveal global-so-long global-subword global-superword global-tab-line global-visual-line "
    "global-visual-wrap-prefix global-whitespace global-whitespace-newline global-window-tool-bar "
    "global-word-wrap-whitespace glyphless-display gnus-mailing-list gnus-score go-mod-ts go-ts goto-address "
    "goto-address-prog gpm-mouse grep gud-tooltip header-line-indent heex-ts help hexl hi-lock hide-ifdef "
    "highlight-changes highlight-changes-visible hl-line horizontal-scroll-bar hs-minor html html-ts icomplete "
    "icomplete-vertical icon idl idlwave ido iimage image image-dired-minor image-minor indent-according-to "
    "indent-tabs indented-text isearch isearch--describe-regexp isearch--describe-word isearch-describe "
    "isearch-fold-quotes ispell-minor iswitchb itcsh java java-ts javascript jcsh jit-lock jit-lock-debug js "
    "js-base js-json js-jsx js-ts jsh json-ts kill-ring-deindent ksh ksh88 latex ld-script less-css line-number "
    "lisp lisp-data lisp-interaction lock-file log-view lost-selection lua-ts m2 m4 mail mail-abbrevs makefile "
    "makefile-automake makefile-bsdmake makefile-gmake makefile-imake makefile-makepp master menu-bar "
    "menu-bar-display-line-numbers mercury message messages-buffer metafont metapost mh-folder mhtml midnight "
    "minibuffer minibuffer-depth-indicate minibuffer-electric-default minibuffer-inactive minibuffer-regexp mixal "
    "mksh modifier-bar modula-2 mouse-avoidance mouse-wheel msb next-error-follow-minor normal "
    "normal-erase-is-backspace nroff nxml oash objc occur occur-edit octave octave-maybe opascal org org-agenda "
    "org-agenda-archives org-agenda-clockreport org-agenda-entry-text org-agenda-follow org-agenda-log "
    "org-babel-interpret-file org-beamer org-cdlatex org-check-for-org org-element--next org-export-stack "
    "org-fontify-like-in-org org-indent org-lint--report org-list-checkbox-radio org-num org-run-like-in-org "
    "org-src org-src-get-lang org-table-follow-field org-table-header-line orgtbl outline outline-minor overwrite "
    "paragraph-indent-minor paragraph-indent-text pascal pdksh pending-delete perl php-ts picture pike pixel-scroll "
    "pixel-scroll-precision plain-TeX plain-tex plstore posix pr-toggle pr-txt prettify-symbols process-menu prog "
    "prolog ps python python-base python-ts rc rcirc-track-minor read-extended-command read-only recentf "
    "rectangle-mark refill reftex reftex-index-phrases reftex-isearch-minor repeat reveal rmail rng-validate rpm "
    "rst rst-minor ruby ruby-base ruby-ts ruler rust-ts save-place save-place-local savehist scheme screen "
    "scroll-all scroll-bar scroll-lock scss semantic server ses set-auto set-binary set-buffer-major set-fringe "
    "set-input set-input-interrupt set-input-meta set-scroll-bar sgml sh sh--redirect-bash-ts sh-base "
    "sh-electric-here-document shell shell-script show-paren show-paren-local sieve simula size-indication slitex "
    "smerge snmp snmpv2 so-long so-long-minor special speedbar-frame sql sqlite srecode-template srt strokes "
    "subword superword tab-bar tab-bar-history tab-line tab-switcher table-fixed-width tabulated-list tags-table "
    "tar tcl tcsh temp-buffer-resize tex texinfo text tildify todo todo-archive todo-filtered-items toggle-rot13 "
    "toggle-viper toml toml-ts tool-bar tooltip tooltip-show-help-non transient-mark treesit--explorer-tree "
    "treesit--read-major treesit-explore treesit-inspect tsx-ts turn-off-follow turn-on-auto-revert "
    "turn-on-auto-revert-tail turn-on-eldoc turn-on-follow turn-on-gnus-dired turn-on-gnus-mailing-list "
    "turn-on-prettify-symbols turn-on-visual-line type-break typescript-ts typescript-ts-base undelete-frame "
    "universal-argument- url-handler variable-pitch vc vera verilog vhdl view viper visible visual-line "
    "visual-wrap-prefix wdired-change-to-wdired which-function which-key which-key-show-full-major "
    "which-key-show-major whitespace whitespace-newline widget-minor windmove window-divider window-tool-bar winner "
    "wisent-grammar with-auto-compression wksh word-wrap-whitespace wsh xml xterm-mouse yaml-ts zone zsh")
   " "))

;; 引数の値の表 (Emacs の org-babel-common-header-args-w-values と, emacs-lisp の lexical).
;; 各々は (名前 組...). 組は, 同時に 1 つだけ選べる値の並びで, ":any" は何でもよい
(define org-lint--header-values
  '(("cache" ("no" "yes")) ("colnames" ("nil" "no" "yes")) ("comments" ("no" "link" "yes" "org" "both" "noweb"))
    ("eval" ("yes" "no" "no-export" "strip-export" "never-export" "eval" "never" "query"))
    ("exports" ("code" "results" "both" "none")) ("file-mode" ("493" "365" "292" ":any")) ("hlines" ("no" "yes"))
    ("mkdirp" ("yes" "no")) ("noweb" ("yes" "no" "tangle" "strip-tangle" "no-export" "strip-export"))
    ("noweb-prefix" ("no" "yes")) ("padline" ("yes" "no"))
    ("results" ("file" "list" "vector" "table" "scalar" "verbatim")
     ("raw" "html" "latex" "org" "code" "pp" "drawer" "link" "graphics")
     ("replace" "silent" "none" "discard" "append" "prepend") ("output" "value"))
    ("rownames" ("no" "yes")) ("tangle" ("tangle" "yes" "no" ":any")) ("tangle-mode" ("493" "365" "292" ":any"))))

;; 値の並び VALUES の報告 (後のものが先)
(define (org-lint--value-reports position name groups values)
  (let loop ((rest values) (used '()) (out '()))
    (if (null? rest)
        out
        (let ((value (car rest)))
          (let scan ((gs groups) (i 0) (used used) (valid #f))
            (if (null? gs)
                (loop (cdr rest) used
                      (if valid out
                          (cons (list position (format "Unknown value \"%s\" for header \"%s\"" value name)) out)))
                (cond ((not (member value (car gs)))
                       (if (member ":any" (car gs))
                           (scan (cdr gs) (+ i 1) (cons (list i value) used) #t)
                           (scan (cdr gs) (+ i 1) used valid)))
                      ((assoc i used)
                       (loop (cdr rest) used
                             (cons (list position (format "Forbidden combination in header \"%s\": %s, %s"
                                                          name (cadr (assoc i used)) value))
                                   out)))
                      (else (scan (cdr gs) (+ i 1) (cons (list i value) used) #t)))))))))

(define (org-lint-wrong-header-value ast)
  "Report invalid values in the header arguments of Babel in AST."
  (let loop ((data (org-lint--babel-data ast)) (out '()))
    (if (null? data)
        out
        (let each ((headers (apply append (map org-lint--parse-headers (list-ref (car data) 3)))) (out out))
          (if (null? headers)
              (loop (cdr data) out)
              (let* ((name (car (car headers))) (value (cadr (car headers)))
                     (entry (and (> (string-length name) 0) (assoc (substring name 1) org-lint--header-values))))
                (each (cdr headers)
                      (if (or (not entry) (and value (regexp-match "^[\\(\\['`]" value)))
                          out
                          (append (org-lint--value-reports
                                   (car (car data)) name (cdr entry)
                                   (if value
                                       (filter org-lint--string-nw?
                                               (split-string (org-replace-all (org-lint--strip-quotes value) "\t" " ") " "))
                                       '("nil")))
                                  out)))))))))

;;; 言語と結果の名前

(define (org-lint-suspicious-language-in-src-block ast)
  "Report suspicious languages in source blocks in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((m (and (eq? (org-lint--kind r) 'src-block)
                   (regexp-match "(?i)^[ \\t]*#\\+BEGIN_SRC[ \\t]+([^ \\t]+)" (org-lint--text r)))))
       (and m (not (member (cadr m) org-lint--languages))
            (list (org-lint--start r) (format "Unknown source block language: '%s'" (cadr m))))))
   (org-lint--records ast)))

;; RECORDS の先頭から続く親和的なキーワードの行の, 正規表現 RE に合う最初の値と, 残りの行
(define (org-lint--affiliated-run records)
  (let loop ((rest records) (run '()))
    (if (and (pair? rest) (eq? (org-lint--kind (car rest)) 'affiliated))
        (loop (cdr rest) (append run (list (org-lint--text (car rest)))))
        (list run rest))))

(define (org-lint--run-value run re)
  (let loop ((rest run))
    (cond ((null? rest) #f)
          ((regexp-match re (car rest)) (cadr (regexp-match re (car rest))))
          (else (loop (cdr rest))))))

(define org-lint--name-re "(?i)^[ \\t]*#\\+NAME:[ \\t]*(.*?)[ \\t]*$")

(define (org-lint--src-begin? r)
  (and (eq? (org-lint--kind r) 'src-block) (regexp-match "(?i)^[ \\t]*#\\+BEGIN_SRC" (org-lint--text r))))

;; NAME の付いたソースブロックがあるか
(define (org-lint--named-source? records name)
  (let loop ((rest records))
    (if (null? rest)
        #f
        (let* ((run (org-lint--affiliated-run rest)) (after (cadr run)))
          (cond ((null? (car run)) (loop (cdr rest)))
                ((and (equal? (org-lint--run-value (car run) org-lint--name-re) name)
                      (pair? after) (org-lint--src-begin? (car after)))
                 #t)
                ((null? after) #f)
                (else (loop after)))))))

(define (org-lint-named-result ast)
  "Report results of evaluation with a NAME keyword in AST."
  ;; PREVIOUS は, 空行でない直前の行
  (let loop ((rest (org-lint--records ast)) (previous #f) (out '()))
    (if (null? rest)
        (reverse out)
        (let* ((r (car rest))
               (run (org-lint--affiliated-run rest))
               (name (org-lint--run-value (car run) org-lint--name-re))
               (result (org-lint--run-value (car run) "(?i)^[ \\t]*#\\+RESULTS(?:\\[.*?\\])?:[ \\t]*(.*?)[ \\t]*$"))
               (found (and name result (pair? (cadr run))
                           (not (eq? (org-lint--kind (car (cadr run))) 'blank))
                           (if (equal? result "")
                               (and previous (eq? (org-lint--kind previous) 'src-block))
                               (org-lint--named-source? (org-lint--records ast) result)))))
          (cond ((pair? (car run))
                 (loop (cadr run) previous
                       (if found
                           (cons (list (org-lint--start r)
                                       (format "Links to \"%s\" will not be valid during export unless the parent source block has :exports results or both" name))
                                 out)
                           out)))
                (else (loop (cdr rest) (if (eq? (org-lint--kind r) 'blank) previous r) out)))))))

;;; ID のリンク

(define (org-lint-invalid-id-link ast)
  "Report \"id\" links with unknown destination in AST."
  ;; Emacs (org-id-find-id-file) は, ID が見つからなければ今のファイルを返すので, ファイルのあるバッファでは何も出ない
  (let ((ids (org-lint--filter-map
              (lambda (r) (let ((p (org-lint--node-property r)))
                            (and p (equal? (string-upcase (car p)) "ID") (cadr p))))
              (org-lint--records-of ast 'node-property))))
    (org-lint--filter-map
     (lambda (l)
       (let ((info (org-lint--link-type (cadr l))))
         (and (not (buffer-file-name)) (equal? (car info) "id") (not (member (cadr info) ids))
              (list (car l) (format "Unknown ID \"%s\"" (cadr info))))))
     (org-lint--links ast))))

;;; 書き出しの設定

(define org-lint--options-items
  '("H" "\\n" "num" "timestamp" "arch" "author" "expand-links" "broken-links" "c" "creator" "date" "d" "email" "*"
    "e" ":" "f" "inline" "tex" "p" "pri" "prop" "'" "-" "stat" "^" "toc" "|" "tags" "tasks" "<" "title" "todo"
    "html5-fancy" "html-link-use-abs-url" "html-postamble" "html-preamble" "html-style" "html-scripts"))

(define (org-lint-unknown-options-item ast)
  "Report unknown items in the OPTIONS keywords in AST."
  (let loop ((keywords (org-lint--keywords-named ast "OPTIONS")) (out '()))
    (if (null? keywords)
        out
        (let ((position (org-lint--start (car (car keywords)))))
          (let each ((value (cadr (car keywords))) (out out))
            (let ((m (regexp-match-positions "(.+?):(\\(.*?\\)|[^ \\t]+)?[ \\t]*" value)))
              (if (not m)
                  (loop (cdr keywords) out)
                  (let* ((item (substring value (car (cadr m)) (cadr (cadr m))))
                         (out (if (member item org-lint--options-items)
                                  out
                                  (cons (list position (format "Unknown OPTIONS item \"%s\"" item)) out)))
                         (out (if (caddr m)
                                  out
                                  (cons (list position (string-append "Missing value for option item " (org-lint--quote item))) out))))
                    (each (substring value (cadr (car m))) out)))))))))

(define org-lint--common-options
  '("TITLE" "DATE" "AUTHOR" "EMAIL" "LANGUAGE" "SELECT_TAGS" "EXCLUDE_TAGS" "CREATOR" "CITE_EXPORT"))

;; 書き出しの形式ごとのキーワード (Emacs の登録の順)
(define org-lint--backend-options
  '(("beamer" "LATEX_CLASS" "COLUMNS" "BEAMER_THEME" "BEAMER_COLOR_THEME" "BEAMER_FONT_THEME" "BEAMER_INNER_THEME"
     "BEAMER_OUTER_THEME" "BEAMER_HEADER")
    ("odt" "ODT_STYLES_FILE" "DESCRIPTION" "KEYWORDS" "SUBTITLE" "LATEX_HEADER")
    ("latex" "LATEX_CLASS" "LATEX_CLASS_OPTIONS" "LATEX_HEADER" "LATEX_HEADER_EXTRA" "DESCRIPTION" "KEYWORDS" "SUBTITLE"
     "LATEX_FOOTNOTE_COMMAND" "LATEX_ENGRAVED_THEME" "LATEX_COMPILER" "DATE")
    ("icalendar" "ICALENDAR_EXCLUDE_TAGS" "ICAL-TTL")
    ("html" "HTML_DOCTYPE" "HTML_CONTAINER" "HTML_CONTENT_CLASS" "DESCRIPTION" "KEYWORDS" "HTML_LINK_HOME" "HTML_LINK_UP"
     "HTML_MATHJAX" "HTML_EQUATION_REFERENCE_FORMAT" "HTML_HEAD" "HTML_HEAD_EXTRA" "SUBTITLE" "INFOJS_OPT" "CREATOR"
     "LATEX_HEADER")
    ("ascii" "SUBTITLE")))

;; 節の性質として使う名前 (Emacs の org-default-properties)
(define org-lint--default-properties
  '("ARCHIVE" "CATEGORY" "SUMMARY" "DESCRIPTION" "CUSTOM_ID" "LOCATION" "LOGGING" "COLUMNS" "VISIBILITY"
    "TABLE_EXPORT_FORMAT" "TABLE_EXPORT_FILE" "EXPORT_OPTIONS" "EXPORT_TEXT" "EXPORT_FILE_NAME" "EXPORT_TITLE"
    "EXPORT_AUTHOR" "EXPORT_DATE" "UNNUMBERED" "ORDERED" "NOBLOCKING" "COOKIE_DATA" "LOG_INTO_DRAWER"
    "REPEAT_TO_STATE" "CLOCK_MODELINE_TOTAL" "STYLE" "HTML_CONTAINER_CLASS" "ORG-IMAGE-ACTUAL-WIDTH"))

(define (org-lint-export-option-keywords ast)
  "Report potentially misspelled export options in the properties in AST."
  (org-lint--filter-map
   (lambda (r)
     (let* ((p (org-lint--node-property r))
            (name (and p (car p)))
            (common (and p (member name org-lint--common-options)))
            (backends (if p
                          (reverse (map car (filter (lambda (b) (member name (cdr b))) org-lint--backend-options)))
                          '())))
       (and p (or common (pair? backends))
            (not (member name org-lint--default-properties))
            (list (org-lint--start r)
                  ;; Emacs は, 全体の設定でなければ "nil" を入れて出す
                  (format "Potentially misspelled %sexport option \"%s\"%s.  Consider \"EXPORT_%s\"."
                          (if common "global " "nil")
                          name
                          (cond (common "")
                                ((null? (cdr backends)) (string-append " in " (car backends) " export backend"))
                                (else (string-append " in (" (string-join backends " ") ") export backends")))
                          name)))))
   (org-lint--records-of ast 'node-property)))

;;; マクロ

;; TEMPLATE の中の "$N" の N の並び (重なりは無し)
(define (org-lint--placeholders template)
  (let loop ((rest template) (out '()))
    (let ((m (regexp-match-positions "\\$([1-9][0-9]*)" rest)))
      (if (not m)
          out
          (let ((n (string->number (substring rest (car (cadr m)) (cadr (cadr m))))))
            (loop (substring rest (cadr (car m))) (if (member n out) out (cons n out))))))))

;; #+MACRO: の定義の (行の記録 名前 本体)
(define (org-lint--macro-definitions ast)
  (map (lambda (k)
         (let ((m (regexp-match "^([^ \\t]*)[ \\t]*(.*)$" (cadr k))))
           (list (car k) (cadr m) (string-trim (caddr m)))))
       (org-lint--keywords-named ast "MACRO")))

(define (org-lint--definition-reports ast)
  (org-lint--filter-map
   (lambda (d)
     (let* ((position (org-lint--start (car d))) (name (cadr d)) (template (caddr d))
            (numbers (org-lint--placeholders template)))
       (cond ((equal? name "") (list position "Missing name in MACRO keyword"))
             ;; Emacs は, 名前を入れずにこの文を出す
             ((equal? template "") (list position "Missing template in macro \"%s\""))
             ((< (length numbers) (if (null? numbers) 0 (apply max numbers)))
              (list position (format "Unused placeholders in macro \"%s\"" name)))
             (else #f))))
   (org-lint--macro-definitions ast)))

;; 引数の文字を, "\," でない "," で分ける
(define (org-lint--macro-arguments text)
  (let loop ((i 0) (current "") (out '()))
    (cond ((>= i (string-length text)) (append out (list current)))
          ((and (equal? (substring text i (+ i 1)) "\\") (< (+ i 1) (string-length text))
                (equal? (substring text (+ i 1) (+ i 2)) ","))
           (loop (+ i 2) (string-append current ",") out))
          ((equal? (substring text i (+ i 1)) ",") (loop (+ i 1) "" (append out (list current))))
          (else (loop (+ i 1) (string-append current (substring text i (+ i 1))) out)))))

(define (org-lint--drop items count)
  (if (> count 0) (org-lint--drop (cdr items) (- count 1)) items))

;; 引数の数の範囲 (LOW HIGH) と, ARGS を比べた報告か #f
(define (org-lint--check-arity position name args low high)
  (let ((count (length args))
        (quoted (org-lint--quote name)))
    (cond ((< count (- low 1)) (list position (string-append "Missing arguments in macro " quoted)))
          ((< count low) (list position (string-append "Missing argument in macro " quoted)))
          ((> count (+ high 1))
           (list position (format "Spurious arguments in macro %s: %s" quoted
                                  (string-join (map string-trim (org-lint--drop args high)) ", "))))
          ((> count high) (list position (format "Spurious argument in macro %s: %s" quoted (car (reverse args)))))
          (else #f))))

(define (org-lint--macro-call position name args definitions)
  ;; 呼び出し {{{NAME(ARGS)}}} の報告か #f
  (define (arity low high) (org-lint--check-arity position name args low high))
  (define (from-template template)
    (cond ((regexp-match "^\\(eval" template) #f)
          (else (let ((n (let ((numbers (org-lint--placeholders template))) (if (null? numbers) 0 (apply max numbers)))))
                  (arity n n)))))
  (let ((definition (let loop ((rest definitions))
                      (cond ((null? rest) #f)
                            ((equal? (string-downcase (cadr (car rest))) name) (car rest))
                            (else (loop (cdr rest)))))))
    (cond ((member name '("author" "date" "email" "title" "results")) (arity 1 1))
          ((equal? name "keyword") (arity 1 1))
          ((equal? name "modification-time") (arity 1 2))
          ((equal? name "n") (arity 0 2))
          ((equal? name "property") (arity 1 2))
          ((equal? name "time") (arity 1 1))
          (definition (from-template (caddr definition)))
          ((equal? name "input-file") (arity 0 0))
          (else (list position (string-append "Undefined macro " (org-lint--quote name)))))))

(define (org-lint-invalid-macro-argument-and-template ast)
  "Report spurious macro arguments or invalid macro templates in AST."
  (let ((definitions (org-lint--macro-definitions ast)))
    (append
     (org-lint--definition-reports ast)
     (apply append
            (map (lambda (r)
                   (let loop ((text (org-lint--text r)) (offset 0) (out '()))
                     (let ((m (regexp-match-positions "\\{\\{\\{([a-zA-Z][-a-zA-Z0-9_]*)(\\((.*?)\\))?\\}\\}\\}" text)))
                       (if (not m)
                           (reverse out)
                           (let* ((name (string-downcase (substring text (car (cadr m)) (cadr (cadr m)))))
                                  (inner (list-ref m 3))
                                  (args (if (caddr m) (org-lint--macro-arguments (substring text (car inner) (cadr inner))) '()))
                                  (report (org-lint--macro-call (+ (org-lint--start r) offset (car (car m))) name args definitions))
                                  (end (cadr (car m))))
                             (loop (substring text end) (+ offset end) (if report (cons report out) out)))))))
                 (org-lint--text-records ast))))))

;;; 引用の書き出し

(define (org-lint--cite-export value)
  ;; #+CITE_EXPORT: の値 VALUE の誤りの文か #f
  (let ((m (regexp-match "^([^ \\t\"'()]+)(?:[ \\t]*(?:\"[^\"]*\"|[^ \\t\"][^ \\t]*))?(?:[ \\t]*(?:\"[^\"]*\"|[^ \\t\"][^ \\t]*))?[ \\t]*$" value)))
    (cond ((equal? value "") "Missing export processor name")
          ((or (not m) (regexp-match "^[-+]?[0-9.]+$" (cadr m))) "Invalid cite export processor declaration")
          ((member (cadr m) '("basic" "csl" "natbib" "biblatex" "bibtex")) #f)
          (else (string-append "Unknown cite export processor " (cadr m))))))

(define (org-lint-invalid-cite-export-declaration ast)
  "Report invalid values of the CITE_EXPORT keywords in AST."
  (org-lint--filter-map
   (lambda (k)
     (let ((message (org-lint--cite-export (cadr k))))
       (and message (list (org-lint--start (car k)) message))))
   (org-lint--keywords-named ast "CITE_EXPORT")))

;;; 日時

;; 曜日の名前 (グレゴリオ暦. 0 が日曜日)
(define (org-lint--day-name year month day)
  (let* ((y (if (< month 3) (- year 1) year))
         (offsets '(0 3 2 5 0 3 5 1 4 6 2 4))
         (n (modulo (+ y (quotient y 4) (- (quotient y 100)) (quotient y 400) (list-ref offsets (- month 1)) day) 7)))
    (list-ref '("Sun" "Mon" "Tue" "Wed" "Thu" "Fri" "Sat") n)))

(define (org-lint--two-digits n)
  (if (< n 10) (string-append "0" (number->string n)) (number->string n)))

(define (org-lint--clock hour minute)
  (string-append (org-lint--two-digits (string->number hour)) ":" (org-lint--two-digits (string->number minute))))

;; 月の日数を越える日は, 次の月に繰り上げる (Emacs の encode-time と同じ). (年 月 日) を返す
(define (org-lint--normal-date year month day)
  (let* ((leap (and (= (modulo year 4) 0) (or (not (= (modulo year 100) 0)) (= (modulo year 400) 0))))
         (length (list-ref (list 31 (if leap 29 28) 31 30 31 30 31 31 30 31 30 31) (- month 1))))
    (cond ((<= day length) (list year month day))
          ((= month 12) (org-lint--normal-date (+ year 1) 1 (- day length)))
          (else (org-lint--normal-date year (+ month 1) (- day length))))))

;; 括弧 OPEN CLOSE の間の INNER を読み直して, Emacs の書く形にする
(define (org-lint--canonical-stamp open inner)
  (let* ((close (if (equal? open "<") ">" "]"))
         (date (regexp-match "^([0-9]{4})-([0-9]{2})-([0-9]{2})" inner))
         (normal (org-lint--normal-date (string->number (cadr date)) (string->number (caddr date))
                                        (string->number (list-ref date 3))))
         (year (car normal)) (month (cadr normal)) (day (caddr normal))
         (time (regexp-match "([0-9]{1,2}):([0-9]{2})(?:-([0-9]{1,2}):([0-9]{2}))?" inner))
         (repeater (regexp-match " ((?:\\+\\+|\\.\\+|\\+)[0-9]+[hdwmy](?:/[0-9]+[hdwmy])?)" inner))
         (warning (regexp-match " (--?[0-9]+[hdwmy])" inner)))
    (string-append
     open (number->string year) "-" (org-lint--two-digits month) "-" (org-lint--two-digits day) " " (org-lint--day-name year month day)
     (if time (string-append " " (org-lint--clock (cadr time) (caddr time))) "")
     (if (and time (list-ref time 3)) (string-append "-" (org-lint--clock (list-ref time 3) (list-ref time 4))) "")
     (if repeater (string-append " " (cadr repeater)) "")
     (if warning (string-append " " (cadr warning)) "")
     close)))

(define (org-lint--timestamp-reports r)
  (let loop ((text (org-lint--text r)) (offset 0) (out '()))
    (let ((m (regexp-match-positions "([<\\[])([0-9]{4}-(?:0[1-9]|1[0-2])-[0-9]{2}(?: [^\\]>]*)?)[\\]>](?:--([<\\[])([0-9]{4}-(?:0[1-9]|1[0-2])-[0-9]{2}(?: [^\\]>]*)?)[\\]>])?([ \\t]*)" text)))
      (if (not m)
          (reverse out)
          (let* ((part (lambda (i) (let ((p (list-ref m i))) (and p (substring text (car p) (cadr p))))))
                 (start (car (car m))) (end (cadr (car m)))
                 (actual (substring text start end))
                 (first (org-lint--canonical-stamp (part 1) (part 2)))
                 (expected (string-append
                            first
                            (if (part 3) (string-append "--" (org-lint--canonical-stamp (part 1) (part 4))) "")
                            (org-repeat " " (string-length (part 5))))))
            (loop (substring text end) (+ offset end)
                  (if (equal? actual expected)
                      out
                      (cons (list (+ (org-lint--start r) offset start)
                                  (format "Potentially malformed timestamp %s.  Parsed as: %s" actual expected))
                            out))))))))

(define (org-lint-timestamp-syntax ast)
  "Report malformed timestamps in AST."
  (apply append
         (map org-lint--timestamp-reports
              ;; 予定の行の日時は, Emacs も調べない
              (org-lint--text-records ast))))

;;; チェッカーの登録

;; 登録されたチェッカーの並び (新しいものが先). 各々は (NAME SUMMARY FUNCTION TRUST CATEGORIES).
(define org-lint--checkers '())

(define (org-lint-add-checker name summary fun . props)
  "Add a new checker for the linter.
NAME is a unique symbol, SUMMARY is a short description, and FUN is called with the scanned buffer
and returns a list of (POSITION MESSAGE).  The optional PROPS are the trust level (low or high, or #f)
and the list of categories."
  (let ((trust (if (pair? props) (car props) #f))
        (categories (if (and (pair? props) (pair? (cdr props))) (cadr props) '())))
    (set! org-lint--checkers
          (cons (list name summary fun trust categories)
                (filter (lambda (c) (not (eq? (car c) name))) org-lint--checkers)))
    name))

(define (org-lint--checker-name c) (car c))
(define (org-lint--checker-fun c) (caddr c))
(define (org-lint--checker-trust c) (list-ref c 3))

;;; 行の種類

;; 行の記録: (N START TEXT KIND BLOCK) の並び.
;; N は行の番号 (1 から), START は行の始めの位置, TEXT は行の文字.
;; KIND は, その行を含む要素 (Emacs の org-element-at-point が返すもの) の種類:
;;   headline planning property-drawer node-property drawer drawer-end
;;   src-block example-block export-block comment-block verse-block (中身と, 始めと終わりの行)
;;   center-block quote-block special-block dynamic-block (始めと終わりの行)
;;   keyword affiliated comment fixed-width table item footnote-definition diary-sexp horizontal-rule
;;   latex-environment paragraph blank
;; BLOCK は, ブロックの種類の名前 (大文字) か #f.

(define (org-lint--n r) (car r))
(define (org-lint--start r) (cadr r))
(define (org-lint--text r) (caddr r))
(define (org-lint--kind r) (list-ref r 3))
(define (org-lint--block r) (list-ref r 4))

;; 要素に付く (親和的な) キーワード (ATTR_* を除く).
(define org-lint--affiliated-keywords
  '("CAPTION" "DATA" "HEADER" "HEADERS" "LABEL" "NAME" "PLOT" "RESNAME" "RESULT" "RESULTS" "SOURCE"
    "SRCNAME" "TBLNAME"))

(define (org-lint--affiliated-key? key)
  (let ((up (string-upcase key)))
    (or (member up org-lint--affiliated-keywords)
        (regexp-match "^ATTR_[-_A-Za-z0-9]+$" up))))

(define (org-lint--keyword-key text)
  ;; "#+KEY: value" の KEY (キーワードの行でなければ #f)
  (let ((m (regexp-match "^[ \\t]*#\\+([^ \\t:]+)(\\[.*\\])?:( |$)" text)))
    (and m (cadr m))))

(define (org-lint--raw-block-type name)
  (let ((up (string-upcase name)))
    (cond ((equal? up "SRC") 'src-block)
          ((equal? up "EXAMPLE") 'example-block)
          ((equal? up "EXPORT") 'export-block)
          ((equal? up "COMMENT") 'comment-block)
          ((equal? up "VERSE") 'verse-block)
          ((equal? up "CENTER") 'center-block)
          ((equal? up "QUOTE") 'quote-block)
          (else 'special-block))))

(define (org-lint--raw-block? type)
  (and (member type '(src-block example-block export-block comment-block verse-block)) #t))

(define (org-lint--headline? text) (regexp-match "^\\*+ " text))

;; text-list の先頭から, 次の見出しの前までに, PRED に合う行があるか
(define (org-lint--has-before-headline texts pred)
  (let loop ((rest texts))
    (cond ((null? rest) #f)
          ((org-lint--headline? (car rest)) #f)
          ((pred (car rest)) #t)
          (else (loop (cdr rest))))))

(define (org-lint--pop-container name container)
  ;; CONTAINER から, 最初の NAME までを取り除く
  (cond ((null? container) '())
        ((equal? (car container) name) (cdr container))
        (else (org-lint--pop-container name (cdr container)))))

(define org-lint--drawer-re "^[ \\t]*:([-_\\w]+):[ \\t]*$")
(define org-lint--node-property-re "^[ \\t]*:[^ \\t]+:(?:[ \\t]+.*?)?[ \\t]*$")
(define org-lint--drawer-end-re "(?i)^[ \\t]*:END:[ \\t]*$")

(define (org-lint--properties-valid? tail)
  ;; :END: までの行が, 全て節の性質の行か
  (let loop ((rest tail))
    (cond ((null? rest) #f)
          ((regexp-match org-lint--drawer-end-re (car rest)) #t)
          ((regexp-match org-lint--node-property-re (car rest)) (loop (cdr rest)))
          (else #f))))

;; TEXTS (バッファの行) を, 行の記録の並びに分ける.
(define (org-lint--scan texts)
  (let loop ((rest texts) (n 1) (start 1) (out '())
             ;; 開いている生のブロック: (種類 名前) か #f. ドロワーを開いているか. 前の行の種類. 開いているブロックの名前
             (block #f) (drawer #f) (prev 'start) (container '()))
    (if (null? rest)
        (reverse out)
        (let* ((text (car rest))
               (tail (cdr rest))
               (next-start (+ start (string-length text) 1))
               (emit (lambda (kind blk) (list n start text kind blk))))
          (cond
           ;; 生のブロックの中
           ((and block (org-lint--raw-block? (car block)))
            (if (regexp-match (string-append "(?i)^[ \\t]*#\\+END_" (rust-regexp-quote (cadr block)) "[ \\t]*$") text)
                (loop tail (+ n 1) next-start (cons (emit (car block) (string-upcase (cadr block))) out) #f drawer 'block-end container)
                (loop tail (+ n 1) next-start (cons (emit (car block) (string-upcase (cadr block))) out) block drawer 'raw container)))
           ;; 見出し (ドロワーとブロックの外)
           ((org-lint--headline? text)
            (loop tail (+ n 1) next-start (cons (emit 'headline #f) out) #f #f 'headline '()))
           (else
            (let ((begin (regexp-match "(?i)^[ \\t]*#\\+BEGIN_([^ \\t]+)(.*)$" text))
                  (dynamic (regexp-match "(?i)^[ \\t]*#\\+BEGIN:[ \\t]+[^ \\t]" text))
                  (end (regexp-match "(?i)^[ \\t]*#\\+END_([^ \\t]+)[ \\t]*$" text))
                  (dynamic-end (regexp-match "(?i)^[ \\t]*#\\+END:?[ \\t]*$" text)))
              (cond
               ;; ブロックの始め (終わりが, 次の見出しまでにある)
               ((and begin
                     (org-lint--has-before-headline
                      tail
                      (lambda (l) (regexp-match (string-append "(?i)^[ \\t]*#\\+END_" (rust-regexp-quote (cadr begin)) "[ \\t]*$") l))))
                (let ((type (org-lint--raw-block-type (cadr begin))))
                  (loop tail (+ n 1) next-start (cons (emit type (string-upcase (cadr begin))) out)
                        (if (org-lint--raw-block? type) (list type (cadr begin)) #f)
                        drawer 'block-begin
                        (if (org-lint--raw-block? type) container (cons (string-upcase (cadr begin)) container)))))
               ;; 動的ブロックの始め
               ((and dynamic (org-lint--has-before-headline tail (lambda (l) (regexp-match "(?i)^[ \\t]*#\\+END:?[ \\t]*$" l))))
                (loop tail (+ n 1) next-start (cons (emit 'dynamic-block ":") out) #f drawer 'block-begin (cons ":" container)))
               ;; ブロックの終わり (中身が container のブロック)
               ((and end (member (string-upcase (cadr end)) container))
                (loop tail (+ n 1) next-start
                      (cons (emit (org-lint--raw-block-type (cadr end)) (string-upcase (cadr end))) out)
                      #f drawer 'block-end (org-lint--pop-container (string-upcase (cadr end)) container)))
               ((and dynamic-end (member ":" container))
                (loop tail (+ n 1) next-start (cons (emit 'dynamic-block ":") out) #f drawer 'block-end
                      (org-lint--pop-container ":" container)))
               ;; ドロワー
               ((and drawer (regexp-match org-lint--drawer-end-re text))
                (loop tail (+ n 1) next-start (cons (emit (if (eq? drawer 'properties) 'property-drawer 'drawer) #f) out)
                      #f #f 'drawer-end container))
               (drawer
                (loop tail (+ n 1) next-start
                      (cons (if (eq? drawer 'properties)
                                (emit 'node-property #f)
                                (emit (org-lint--plain-kind text prev) #f))
                            out)
                      #f drawer 'drawer-body container))
               ((and (regexp-match "(?i)^[ \\t]*:PROPERTIES:[ \\t]*$" text)
                     (member prev '(headline planning start))
                     (org-lint--properties-valid? tail))
                (loop tail (+ n 1) next-start (cons (emit 'property-drawer #f) out) #f 'properties 'drawer-begin container))
               ((and (regexp-match org-lint--drawer-re text)
                     (not (regexp-match org-lint--drawer-end-re text))
                     (org-lint--has-before-headline tail (lambda (l) (regexp-match org-lint--drawer-end-re l))))
                (loop tail (+ n 1) next-start (cons (emit 'drawer #f) out) #f 'drawer 'drawer-begin container))
               (else
                (let ((kind (org-lint--plain-kind text prev)))
                  (loop tail (+ n 1) next-start (cons (emit kind #f) out) #f #f
                        (if (and (eq? prev 'start) (eq? kind 'comment)) 'start kind)
                        container)))))))))))

;; ブロックとドロワーの外の行 TEXT の種類. PREV は前の行の種類.
(define (org-lint--plain-kind text prev)
  (cond
   ((regexp-match "^[ \\t]*$" text) 'blank)
   ((and (eq? prev 'headline)
         (regexp-match "(?i)^[ \\t]*(SCHEDULED|DEADLINE|CLOSED):" text))
    'planning)
   ((and (eq? prev 'planning)
         (regexp-match "(?i)^[ \\t]*(SCHEDULED|DEADLINE|CLOSED):" text))
    'planning)
   ((org-lint--keyword-key text)
    (if (org-lint--affiliated-key? (org-lint--keyword-key text)) 'affiliated 'keyword))
   ((regexp-match "^[ \\t]*#( |$)" text) 'comment)
   ((regexp-match "^[ \\t]*:( |$)" text) 'fixed-width)
   ((regexp-match "^[ \\t]*\\|" text) 'table)
   ((regexp-match "^[ \\t]*-{5,}[ \\t]*$" text) 'horizontal-rule)
   ((regexp-match "^%%\\(" text) 'diary-sexp)
   ((regexp-match "^\\[fn:[-_A-Za-z0-9]+\\]" text) 'footnote-definition)
   ((regexp-match "^[ \\t]*([-+]|[0-9]+[.)]|[A-Za-z][.)]|\\*)[ \\t]" text) 'item)
   (else 'paragraph)))

;;; 部品

(define (org-lint--records ast) (cadr ast))

(define (org-lint--filter-map f items)
  (let loop ((rest items) (out '()))
    (if (null? rest)
        (reverse out)
        (let ((v (f (car rest))))
          (loop (cdr rest) (if v (cons v out) out))))))

;; STR を, `%S' のように, 文字列の書き方にする.
(define (org-lint--quote str)
  (string-append "\"" (org-replace-all (org-replace-all str "\\" "\\\\") "\"" "\\\"") "\""))

(define (org-lint--strip-stars text)
  (let ((m (regexp-match-positions "^\\*+[ \\t]+" text)))
    (if m (substring text (cadr (car m))) text)))

(define (org-lint--string-nw? str) (regexp-match "[^ \\t\\n]" str))

(define (org-lint--node-property r)
  ;; 節の性質の行 ":KEY: VALUE" の (KEY VALUE) か #f
  (let ((m (regexp-match "^[ \\t]*:([^ \\t]+):(?:[ \\t]+(.*?))?[ \\t]*$" (org-lint--text r))))
    (and m (list (cadr m) (if (caddr m) (caddr m) "")))))

(define (org-lint--records-of ast kind)
  (filter (lambda (r) (eq? (org-lint--kind r) kind)) (org-lint--records ast)))

;; ITEMS は (KEY POSITION) の並び (バッファの順). 重なった KEY の報告を返す. 後の重なりは全て, 最初のものは 1 回報告する.
(define (org-lint--collect-duplicates items message)
  (let loop ((rest items) (seen '()) (originals '()) (out '()))
    (if (null? rest)
        (append out (map (lambda (k) (list (cadr k) (message (car k)))) originals))
        (let* ((item (car rest))
               (prior (assoc (car item) seen)))
          (cond ((not (car item)) (loop (cdr rest) seen originals out))
                (prior
                 (loop (cdr rest) seen
                       (if (member prior originals) originals (append originals (list prior)))
                       (append out (list (list (cadr item) (message (car item)))))))
                (else (loop (cdr rest) (append seen (list item)) originals out)))))))

(define (org-lint--duration? str)
  (or (regexp-match "^([ \\t]*[0-9]+(\\.[0-9]*)?[ \\t]*(min|h|d|w|m|y))+[ \\t]*$" str)
      (regexp-match "^[ \\t]*[0-9]+:[0-9]{2}(:[0-9]{2})?[ \\t]*$" str)
      (regexp-match "^([ \\t]*[0-9]+[ \\t]*(h|d|w|m|y)[ \\t]+)+[0-9]+:[0-9]{2}(:[0-9]{2})?[ \\t]*$" str)))

(define org-lint--special-properties
  '("ALLTAGS" "BLOCKED" "CLOCKSUM" "CLOCKSUM_T" "CLOSED" "DEADLINE" "FILE" "ITEM" "PRIORITY"
    "SCHEDULED" "TAGS" "TIMESTAMP" "TIMESTAMP_IA" "TODO"))

(define org-lint--text-kinds '(headline paragraph item table footnote-definition))

(define (org-lint--text-records ast)
  (filter (lambda (r) (member (org-lint--kind r) org-lint--text-kinds)) (org-lint--records ast)))

;;; チェッカー

(define (org-lint--paragraph-end rest r)
  ;; REST は R の次からの行の記録. 段落 (R を含む, 続く paragraph の行) の次の行の始めの位置.
  ;; 段落が, バッファの終わりまでなら, R の始め.
  (let loop ((rest rest))
    (cond ((null? rest) (org-lint--start r))
          ((eq? (org-lint--kind (car rest)) 'paragraph) (loop (cdr rest)))
          (else (org-lint--start (car rest))))))

(define (org-lint-misplaced-heading ast)
  "Report misplaced headings in AST."
  ;; Emacs は, 見出し以外の位置に, 段落の次の行の始め (org-element-at-point が, 照合の結果を書き換えるため) を報告する.
  (let loop ((rest (org-lint--records ast)) (out '()))
    (if (null? rest)
        (reverse out)
        (let* ((r (car rest))
               (kind (org-lint--kind r))
               (matches
                (if (member kind '(paragraph headline item))
                    (let scan ((text (org-lint--text r)) (n 0))
                      (let ((m (regexp-match-positions "[^*\\n\\r ,]\\*+\\* " text)))
                        (if m (scan (substring text (cadr (car m))) (+ n 1)) n)))
                    0))
               (pos (if (eq? kind 'headline) (org-lint--start r) (org-lint--paragraph-end (cdr rest) r))))
          (loop (cdr rest)
                (let add ((k matches) (out out))
                  (if (= k 0) out (add (- k 1) (cons (list pos "Possibly misplaced heading line") out)))))))))

(define (org-lint-duplicate-custom-id ast)
  "Report duplicate custom IDs in AST."
  (org-lint--collect-duplicates
   (org-lint--filter-map
    (lambda (r)
      (let ((p (org-lint--node-property r)))
        (and p (equal? (string-upcase (car p)) "CUSTOM_ID") (list (cadr p) (org-lint--start r)))))
    (org-lint--records-of ast 'node-property))
   (lambda (key) (format "Duplicate CUSTOM_ID property \"%s\"" key))))

(define (org-lint-duplicate-name ast)
  "Report duplicate NAME values in AST."
  (let loop ((rest (org-lint--records ast)) (items '()))
    (if (null? rest)
        (org-lint--collect-duplicates
         (reverse items)
         (lambda (key) (format "Duplicate NAME \"%s\"" key)))
        (let* ((r (car rest))
               (m (and (eq? (org-lint--kind r) 'affiliated)
                       (regexp-match "(?i)^[ \\t]*#\\+NAME:[ \\t]*(.*?)[ \\t]*$" (org-lint--text r))))
               (named (and m (org-lint--named-element? (cdr rest)))))
          (loop (cdr rest) (if named (cons (list (cadr m) (org-lint--start r)) items) items))))))

(define (org-lint--named-element? rest)
  ;; 親和的なキーワードの次に, 要素が続くか
  (cond ((null? rest) #f)
        ((eq? (org-lint--kind (car rest)) 'affiliated) (org-lint--named-element? (cdr rest)))
        ((member (org-lint--kind (car rest)) '(blank headline)) #f)
        (else #t)))

(define (org-lint--targets text)
  ;; TEXT の中の対象 "<<...>>" の (内容 位置) の並び
  (let loop ((rest text) (offset 0) (out '()))
    (let ((m (regexp-match-positions "(^|[^<])<<([^<>\\n \\t]([^<>\\n]*[^<>\\n \\t])?)>>([^>]|$)" rest)))
      (if m
          (let* ((whole (car m)) (inner (caddr m))
                 (value (substring rest (car inner) (cadr inner))))
            (loop (substring rest (- (cadr whole) 1)) (+ offset (- (cadr whole) 1))
                  (cons (list (split-string value " ") (+ offset (car inner) -2)) out)))
          (reverse out)))))

(define (org-lint-duplicate-target ast)
  "Report duplicate targets in AST."
  (org-lint--collect-duplicates
   (apply append
          (map (lambda (r)
                 (map (lambda (t) (list (car t) (+ (org-lint--start r) (cadr t))))
                      (org-lint--targets (org-lint--text r))))
               (org-lint--text-records ast)))
   (lambda (key) (format "Duplicate target <<%s>>" (string-join key " ")))))

(define (org-lint--footnote-label r)
  (let ((m (regexp-match "^\\[fn:([-_A-Za-z0-9]+)\\]" (org-lint--text r))))
    (and m (cadr m))))

(define (org-lint-duplicate-footnote-definition ast)
  "Report duplicate footnote definitions in AST."
  (org-lint--collect-duplicates
   (org-lint--filter-map (lambda (r) (let ((l (org-lint--footnote-label r))) (and l (list l (org-lint--start r)))))
                         (org-lint--records-of ast 'footnote-definition))
   (lambda (key) (format "Duplicate footnote definition \"%s\"" key))))

(define (org-lint--footnote-references ast)
  ;; 脚注の参照の (種類 ラベル 位置) の並び. 種類は standard か inline
  (apply append
         (map (lambda (r)
                (let* ((text (org-lint--text r))
                       (skip (if (eq? (org-lint--kind r) 'footnote-definition)
                                 (string-length (car (regexp-match "^\\[fn:[-_A-Za-z0-9]+\\]" text)))
                                 0)))
                  (let loop ((rest (substring text skip)) (offset skip) (out '()))
                    (let ((m (regexp-match-positions "\\[fn:([-_A-Za-z0-9]*)(:[^\\]]*)?\\]" rest)))
                      (if m
                          (let* ((whole (car m)) (label (cadr m)) (def (caddr m))
                                 (l (substring rest (car label) (cadr label))))
                            (loop (substring rest (cadr whole)) (+ offset (cadr whole))
                                  (if (or (equal? l "") (not (or def (> (string-length l) 0))))
                                      out
                                      (cons (list (if def 'inline 'standard) l (+ (org-lint--start r) offset (car whole))) out))))
                          (reverse out))))))
              (filter (lambda (r) (not (eq? (org-lint--kind r) 'headline))) (org-lint--text-records ast)))))

(define (org-lint-undefined-footnote-reference ast)
  "Report references to undefined footnotes in AST."
  (let* ((refs (org-lint--footnote-references ast))
         (defs (append (org-lint--filter-map org-lint--footnote-label (org-lint--records-of ast 'footnote-definition))
                       (org-lint--filter-map (lambda (x) (and (eq? (car x) 'inline) (cadr x))) refs))))
    (org-lint--filter-map (lambda (x)
                            (and (eq? (car x) 'standard) (not (member (cadr x) defs))
                                 (list (caddr x) (format "Missing definition for footnote [%s]" (cadr x)))))
                          refs)))

(define (org-lint-unreferenced-footnote-definition ast)
  "Report footnote definitions without a reference in AST."
  (let ((labels (map cadr (org-lint--footnote-references ast))))
    (org-lint--filter-map (lambda (r)
                            (let ((l (org-lint--footnote-label r)))
                              (and l (not (member l labels))
                                   (list (org-lint--start r) (format "No reference for footnote definition [%s]" l)))))
                          (org-lint--records-of ast 'footnote-definition))))

(define (org-lint-deprecated-export-blocks ast)
  "Report deprecated export blocks in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((m (and (eq? (org-lint--kind r) 'special-block)
                   (regexp-match "(?i)^[ \\t]*#\\+BEGIN_([^ \\t]+)" (org-lint--text r)))))
       (and m (member (string-upcase (cadr m)) '("ASCII" "BEAMER" "HTML" "LATEX" "MAN" "MARKDOWN" "MD" "ODT" "ORG" "TEXINFO"))
            (list (org-lint--start r)
                  (format "Deprecated syntax for export block.  Use \"BEGIN_EXPORT %s\" instead" (cadr m))))))
   (org-lint--records ast)))

(define (org-lint-missing-language-in-src-block ast)
  "Report source blocks without a language in AST."
  (org-lint--filter-map
   (lambda (r)
     (and (eq? (org-lint--kind r) 'src-block)
          (regexp-match "(?i)^[ \\t]*#\\+BEGIN_SRC[ \\t]*$" (org-lint--text r))
          (list (org-lint--start r) "Missing language in source block")))
   (org-lint--records ast)))

(define (org-lint-missing-backend-in-export-block ast)
  "Report export blocks without a backend in AST."
  (org-lint--filter-map
   (lambda (r)
     (and (eq? (org-lint--kind r) 'export-block)
          (regexp-match "(?i)^[ \\t]*#\\+BEGIN_EXPORT[ \\t]*$" (org-lint--text r))
          (list (org-lint--start r) "Missing backend in export block")))
   (org-lint--records ast)))

(define (org-lint-deprecated-category-setup ast)
  "Report repeated CATEGORY keywords in AST."
  (let loop ((rest (org-lint--records-of ast 'keyword)) (seen #f) (out '()))
    (cond ((null? rest) (reverse out))
          ((not (equal? (string-upcase (or (org-lint--keyword-key (org-lint--text (car rest))) "")) "CATEGORY"))
           (loop (cdr rest) seen out))
          (seen (loop (cdr rest) seen
                      (cons (list (org-lint--start (car rest))
                                  "Spurious CATEGORY keyword.  Set :CATEGORY: property instead")
                            out)))
          (else (loop (cdr rest) #t out)))))

(define (org-lint-special-property-in-properties-drawer ast)
  "Report special properties in properties drawers in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((p (org-lint--node-property r)))
       (and p (member (string-upcase (car p)) org-lint--special-properties)
            (list (org-lint--start r)
                  (format "Special property \"%s\" found in a properties drawer" (car p))))))
   (org-lint--records-of ast 'node-property)))

(define (org-lint-invalid-effort-property ast)
  "Report invalid EFFORT properties in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((p (org-lint--node-property r)))
       (and p (equal? (car p) "EFFORT") (org-lint--string-nw? (cadr p))
            (not (org-lint--duration? (cadr p)))
            (list (org-lint--start r)
                  (string-append "Invalid effort duration format: " (org-lint--quote (cadr p)))))))
   (org-lint--records-of ast 'node-property)))

(define (org-lint-invalid-id-property ast)
  "Report IDs that contain two colons in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((p (org-lint--node-property r)))
       (and p (equal? (car p) "ID") (org-lint--string-nw? (cadr p)) (regexp-match "::" (cadr p))
            (list (org-lint--start r)
                  (string-append "IDs should not include \"::\": " (org-lint--quote (cadr p)))))))
   (org-lint--records-of ast 'node-property)))

(define (org-lint-quote-section ast)
  "Report deprecated QUOTE sections in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((title (org-lint--strip-stars (org-lint--text r))))
       (and (or (regexp-match "^QUOTE " title) (regexp-match "^COMMENT QUOTE " title))
            (list (org-lint--start r) "Deprecated QUOTE section"))))
   (org-lint--records-of ast 'headline)))

(define (org-lint-spurious-colons ast)
  "Report tags with a spurious colon in AST."
  (org-lint--filter-map
   (lambda (r)
     (let ((m (regexp-match "[ \\t]+(:[[:alnum:]_@#%:]+:)[ \\t]*$" (org-lint--text r))))
       (and m (regexp-match "::" (cadr m))
            (list (org-lint--start r) "Tags contain a spurious colon"))))
   (org-lint--records-of ast 'headline)))

;;; チェッカーの登録

(org-lint-add-checker 'misplaced-heading "Report accidentally misplaced heading lines."
                      org-lint-misplaced-heading 'low '())
(org-lint-add-checker 'duplicate-custom-id "Report duplicates CUSTOM_ID properties"
                      org-lint-duplicate-custom-id #f '(link))
(org-lint-add-checker 'duplicate-name "Report duplicate NAME values"
                      org-lint-duplicate-name #f '(babel link))
(org-lint-add-checker 'duplicate-target "Report duplicate targets"
                      org-lint-duplicate-target #f '(link))
(org-lint-add-checker 'duplicate-footnote-definition "Report duplicate footnote definitions"
                      org-lint-duplicate-footnote-definition #f '(footnote))
(org-lint-add-checker 'deprecated-export-blocks "Report deprecated export block syntax"
                      org-lint-deprecated-export-blocks 'low '(obsolete export))
(org-lint-add-checker 'missing-language-in-src-block "Report missing language in source blocks"
                      org-lint-missing-language-in-src-block #f '(babel))
(org-lint-add-checker 'suspicious-language-in-src-block "Report suspicious language in source blocks"
                      org-lint-suspicious-language-in-src-block 'low '(babel))
(org-lint-add-checker 'missing-backend-in-export-block "Report missing backend in export blocks"
                      org-lint-missing-backend-in-export-block #f '(export))
(org-lint-add-checker 'invalid-babel-call-block "Report invalid Babel call blocks"
                      org-lint-invalid-babel-call-block #f '(babel))
(org-lint-add-checker 'wrong-header-argument "Report wrong babel headers"
                      org-lint-wrong-header-argument #f '(babel))
(org-lint-add-checker 'wrong-header-value "Report invalid value in babel headers"
                      org-lint-wrong-header-value 'low '(babel))
(org-lint-add-checker 'named-result "Report results evaluation with #+name keyword."
                      org-lint-named-result 'high '(babel))
(org-lint-add-checker 'empty-header-argument "Report empty values in babel headers"
                      org-lint-empty-header-argument 'low '(babel))
(org-lint-add-checker 'deprecated-category-setup "Report misuse of CATEGORY keyword"
                      org-lint-deprecated-category-setup #f '(obsolete))
(org-lint-add-checker 'unknown-options-item "Report unknown items in OPTIONS keyword"
                      org-lint-unknown-options-item 'low '(export))
(org-lint-add-checker 'misspelled-export-option "Report potentially misspelled export options in properties."
                      org-lint-export-option-keywords 'low '(export))
(org-lint-add-checker 'invalid-macro-argument-and-template "Report spurious macro arguments or invalid macro templates"
                      org-lint-invalid-macro-argument-and-template 'low '(export))
(org-lint-add-checker 'special-property-in-properties-drawer "Report special properties in properties drawers"
                      org-lint-special-property-in-properties-drawer #f '(properties))
(org-lint-add-checker 'invalid-effort-property "Report invalid duration in EFFORT property"
                      org-lint-invalid-effort-property #f '(properties))
(org-lint-add-checker 'invalid-id-property "Report invalid ID property"
                      org-lint-invalid-id-property #f '(properties))
(org-lint-add-checker 'undefined-footnote-reference "Report footnote references without definition"
                      org-lint-undefined-footnote-reference #f '(footnote))
(org-lint-add-checker 'unreferenced-footnote-definition "Report footnotes definitions without reference"
                      org-lint-unreferenced-footnote-definition #f '(footnote))
(org-lint-add-checker 'quote-section "Report obsolete QUOTE section"
                      org-lint-quote-section 'low '(obsolete))
(org-lint-add-checker 'spurious-colons "Report spurious colons in tags"
                      org-lint-spurious-colons #f '(tags))
(org-lint-add-checker 'orphaned-affiliated-keywords "Report orphaned affiliated keywords"
                      org-lint-orphaned-affiliated-keywords 'low '())
(org-lint-add-checker 'combining-keywords-with-affiliated "Report independent keywords preceding affiliated keywords."
                      org-lint-regular-keyword-before-affiliated 'low '())
(org-lint-add-checker 'obsolete-affiliated-keywords "Report obsolete affiliated keywords"
                      org-lint-obsolete-affiliated-keywords #f '(obsolete))
(org-lint-add-checker 'extraneous-element-in-footnote-section "Report non-footnote definitions in footnote section"
                      org-lint-extraneous-element-in-footnote-section #f '(footnote))
(org-lint-add-checker 'invalid-keyword-syntax "Report mistakes in keyword syntax"
                      org-lint-invalid-keyword-syntax 'low '())
(org-lint-add-checker 'invalid-image-alignment "Report unsupported align attribute for keyword"
                      org-lint-invalid-image-alignment 'high '())
(org-lint-add-checker 'invalid-block "Report invalid blocks"
                      org-lint-invalid-block 'low '())
(org-lint-add-checker 'mismatched-planning-repeaters "Report mismatched repeaters in planning info line"
                      org-lint-mismatched-planning-repeaters 'low '())
(org-lint-add-checker 'misplaced-planning-info "Report misplaced planning info line"
                      org-lint-misplaced-planning-info 'low '())
(org-lint-add-checker 'incomplete-drawer "Report forbidden or incomplete drawers"
                      org-lint-incomplete-drawer 'low '())
(org-lint-add-checker 'indented-diary-sexp "Report indented diary sexps"
                      org-lint-indented-diary-sexp 'low '())
(org-lint-add-checker 'obsolete-properties-drawer "Report obsolete syntax for properties drawers"
                      org-lint-obsolete-properties-drawer #f '(obsolete properties))
(org-lint-add-checker 'invalid-coderef-link "Report \"coderef\" links with unknown destination"
                      org-lint-invalid-coderef-link #f '(link))
(org-lint-add-checker 'invalid-custom-id-link "Report \"custom-id\" links with unknown destination"
                      org-lint-invalid-custom-id-link #f '(link))
(org-lint-add-checker 'invalid-fuzzy-link "Report \"fuzzy\" links with unknown destination"
                      org-lint-invalid-fuzzy-link #f '(link))
(org-lint-add-checker 'invalid-id-link "Report \"id\" links with unknown destination"
                      org-lint-invalid-id-link #f '(link))
(org-lint-add-checker 'trailing-bracket-after-link "Report potentially confused trailing ']' after link."
                      org-lint-confusing-brackets 'low '(link))
(org-lint-add-checker 'unclosed-brackets-in-link-description "Report potentially confused trailing ']' after link."
                      org-lint-brackets-inside-description 'low '(link))
(org-lint-add-checker 'link-to-local-file "Report links to non-existent local files"
                      org-lint-link-to-local-file 'low '(link))
(org-lint-add-checker 'file-application "Report obsolete \"file+application\" link"
                      org-lint-file-application #f '(link obsolete))
(org-lint-add-checker 'percent-encoding-link-escape "Report obsolete escape syntax in links"
                      org-lint-percent-encoding-link-escape 'low '(link obsolete))
(org-lint-add-checker 'deprecated-header-syntax "Report deprecated Babel header syntax"
                      org-lint-deprecated-header-syntax 'low '(obsolete babel))
(org-lint-add-checker 'non-existent-setupfile-parameter "Report SETUPFILE keywords with non-existent file parameter"
                      org-lint-non-existent-setupfile-parameter 'low '())
(org-lint-add-checker 'wrong-include-link-parameter "Report INCLUDE keywords with misleading link parameter"
                      org-lint-wrong-include-link-parameter 'low '())
(org-lint-add-checker 'obsolete-include-markup "Report obsolete markup in INCLUDE keyword"
                      org-lint-obsolete-include-markup 'low '(obsolete export))
(org-lint-add-checker 'non-existent-bibliography "Report invalid bibliography file"
                      org-lint-non-existent-bibliography #f '(cite))
(org-lint-add-checker 'missing-print-bibliography "Report missing \"print_bibliography\" keyword"
                      org-lint-missing-print-bibliography #f '(cite))
(org-lint-add-checker 'invalid-cite-export-declaration "Report invalid value for \"cite_export\" keyword"
                      org-lint-invalid-cite-export-declaration #f '(cite))
(org-lint-add-checker 'incomplete-citation "Report incomplete citation object"
                      org-lint-incomplete-citation 'low '(cite))
(org-lint-add-checker 'item-number "Report inconsistent item numbers in lists"
                      org-lint-item-number #f '(plain-list))
(org-lint-add-checker 'LaTeX-$ "Report $ that might be treated as LaTeX fragment boundary."
                      org-lint-LaTeX-$-ambiguous 'low '(markup))
(org-lint-add-checker 'beamer-frame "Report that frame text contains beamer frame environment."
                      org-lint-beamer-frame 'low '(export))
(org-lint-add-checker 'timestamp-syntax "Report malformed timestamps."
                      org-lint-timestamp-syntax 'low '(timestamp))
(org-lint-add-checker 'planning-inactive "Report inactive timestamps in SCHEDULED/DEADLINE."
                      org-lint-inactive-planning 'high '(timestamp))

;;; レポートの組み立て

;; バッファの行 TEXTS に対する CHECKERS の報告. (ID (LINE TRUST DESCRIPTION CHECKER)) の並びで, 位置の順.
(define (org-lint--generate-reports texts checkers)
  (let* ((records (org-lint--scan texts))
         (ast (list texts records))
         (raw (apply append
                     (map (lambda (c)
                            (let ((trust (org-lint--checker-trust c)))
                              (map (lambda (report)
                                     (list (car report) (if trust (symbol->string trust) "nil")
                                           (cadr report) (org-lint--checker-name c)))
                                   ((org-lint--checker-fun c) ast))))
                          checkers)))
         (sorted (sort raw (lambda (a b) (< (car a) (car b))))))
    (let loop ((rest sorted) (id 1) (out '()))
      (if (null? rest)
          (reverse out)
          (let ((report (car rest)))
            (loop (cdr rest) (+ id 1)
                  (cons (list id (list (number->string (car (org-pos-line texts (car report))))
                                       (cadr report) (caddr report) (list-ref report 3)))
                        out)))))))

(define (org-lint--select arg)
  (cond ((not arg) org-lint--checkers)
        ((pair? arg) (filter (lambda (c) (member (org-lint--checker-name c) arg)) org-lint--checkers))
        (else (user-error "Invalid argument `%S' for `org-lint'" arg))))

(define org-lint-buffer-name "*Org Lint*" "Name of the buffer that shows the reports of `org-lint'.")

(define org-lint--source #f)
(define org-lint--rows '())

(define (org-lint-reports . args)
  "Check the current Org buffer for syntax mistakes, and return the reports.
With a list of checker names (symbols) as the argument, run only those checkers.
Each report is (ID (LINE TRUST DESCRIPTION CHECKER)), sorted by line.
ARGS is optionally the buffer to check."
  (let ((arg (if (pair? args) (car args) #f)))
    (org-lint--generate-reports (org-lines) (org-lint--select arg))))

(define (org-lint--pad str width)
  (if (< (string-length str) width)
      (string-append str (org-repeat " " (- width (string-length str))))
      str))

;; REPORTS を *Org Lint* のバッファに出す.
(define (org-lint--display reports)
  (let ((source (buffer-name)))
    (switch-to-buffer org-lint-buffer-name)
    (delete-region (point-min) (point-max))
    (insert "Line  Trust  Warning  Checker\n")
    (for-each
     (lambda (report)
       (let ((v (cadr report)))
         (insert (org-lint--pad (list-ref v 0) 6) (org-lint--pad (list-ref v 1) 7)
                 (list-ref v 2) "  " (symbol->string (list-ref v 3)) "\n")))
     reports)
    (set-buffer-modified-p #f)
    (set! org-lint--source source)
    (set! org-lint--rows (map (lambda (report) (string->number (car (cadr report)))) reports))
    (local-set-key "RET" 'org-lint-goto)
    (goto-char (org-line-start (org-lines) 2))))

(define-command (org-lint . args)
  "Check the current Org buffer for syntax mistakes.
Show the reports in the *Org Lint* buffer; RET there moves to the line of the report.
With a list of checker names (symbols) as the argument, run only those checkers and return the reports.
ARGS is optionally the buffer name."
  (cond ((pair? args) (org-lint-reports (car args)))
        (else
         (message "Org linting process starting...")
         (org-lint--display (org-lint-reports))
         (message "Org linting process completed"))))

(define-command (org-lint-goto)
  "Move to the line of the report at point."
  (let* ((row (- (org-current-line (org-lines)) 1))
         (line (and (>= row 1) (<= row (length org-lint--rows)) (list-ref org-lint--rows (- row 1)))))
    (unless line (user-error "No report on this line"))
    (switch-to-buffer org-lint--source)
    (goto-char (org-line-start (org-lines) line))))

(define org-lint-unsupported-checkers '()
  "Checkers of Emacs's org-lint that are not ported.  All of them are ported.")

(provide 'org-lint)
