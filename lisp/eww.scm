;;; eww.scm --- the Emacs web browser -*- scheme -*-

;; Emacs の eww.el のうち, ページの表示, リンク, 戻る進む, 検索. 取得は curl (`url-retrieve-internal`),
;; 描画は `shr--render` (`scheme/src/html.rs`).
;; 画像, フォーム, クッキー, ブックマーク, ダウンロードは無い. 取得の間は, 操作を待たせる.

(define eww-search-prefix "https://duckduckgo.com/html/?q="
  "Prefix URL to search for the words given to `eww'.")

(define eww-curl-program "curl"
  "The curl program `eww' fetches pages with.")

(define shr-width 70
  "The width `eww' fills text to.")

(define eww--page #f
  "The page shown in *eww*: (URL TITLE TEXT LINKS).")

(define eww--back '()
  "The pages to go back to by `eww-back-url', each with the point left in it.")

(define eww--forward '()
  "The pages to go forward to by `eww-forward-url', each with the point left in it.")

(define (eww--url input)
  "Return the URL for INPUT: a URL, a file name, a host name or words to search for."
  (cond ((string-match "^[a-zA-Z]+://\\|^file:" input) input)
        ((string-match "^[/~]" input) (string-append "file://" (expand-file-name input)))
        ((string-match "^\\(localhost\\|[^ ./]+\\.[^ ]*[^ .]\\)\\(:[0-9]+\\)?\\(/[^ ]*\\)?$" input)
         (string-append "https://" input))
        (else (string-append eww-search-prefix (url-hexify-string input)))))

(define (eww--fetch url)
  "Return the page of URL: (URL TITLE TEXT LINKS)."
  (message "Loading %s..." url)
  (let* ((response (url-retrieve-internal url eww-curl-program))
         (final (car response))
         (type (cadr response))
         (body (caddr response)))
    (cond ((string-match "html" type) (cons final (shr--render body final shr-width)))
          ((string-match "^text/\\|json\\|xml\\|javascript" type) (list final "" body '()))
          (else (user-error "Unsupported content type %s; use & to open %s" type final)))))

(define (eww--show page position)
  "Show PAGE in *eww* with point at POSITION."
  (unless (equal? (buffer-name) "*eww*")
    (switch-to-buffer "*eww*"))
  (set! eww--page page)
  (set-major-mode-name 'eww-mode)
  (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) eww--keys)
  (set-buffer-read-only #f)
  (delete-region (point-min) (point-max))
  (insert (caddr page))
  (set-link-faces (map (lambda (link) (list (+ (car link) 1) (+ (cadr link) 1))) (list-ref page 3)))
  (set-buffer-modified-p #f)
  (set-buffer-read-only #t)
  (goto-char position)
  (message "%s" (if (equal? (cadr page) "") (car page) (cadr page))))

(define (eww--here)
  (list eww--page (if (equal? (buffer-name) "*eww*") (point) 1)))

(define (eww--visit url)
  "Fetch URL and show it, remembering the current page for `eww-back-url'."
  (let ((page (eww--fetch url)))
    (when eww--page
      (set! eww--back (cons (eww--here) eww--back)))
    (set! eww--forward '())
    (eww--show page 1)))

(define (eww--current)
  (or eww--page (user-error "No page is shown")))

(define-command (eww . args)
  "Fetch a URL and render the page; if the input is not a URL, search for it.
ARGS is optionally the URL."
  (let ((input (if (pair? args) (car args) (read-string "Enter URL or keywords: "))))
    (when (equal? input "") (user-error "No URL given"))
    (eww--visit (eww--url input))))

(define-command (eww-open-file)
  "Render a file with `eww'."
  (eww--visit (string-append "file://" (expand-file-name (read-file-name "Open file: ")))))

(define-command (eww-search-words)
  "Search the web for the text in the region, or for words read in the minibuffer."
  (let ((words (if (region-active-p)
                   (buffer-substring (region-beginning) (region-end))
                   (read-string "Search words: "))))
    (eww--visit (string-append eww-search-prefix (url-hexify-string words)))))

(define (eww--link-at-point)
  "Return the link at point, or #f."
  (let ((offset (- (point) 1)))
    (let loop ((links (list-ref (eww--current) 3)))
      (cond ((null? links) #f)
            ((and (>= offset (car (car links))) (< offset (cadr (car links)))) (car links))
            (else (loop (cdr links)))))))

(define-command (eww-follow-link)
  "Browse the URL of the link at point."
  (let* ((link (or (eww--link-at-point) (user-error "No link at point")))
         (url (caddr link)))
    (cond ((string-match "^mailto:" url)
           (compose-mail (car (split-string (substring url 7 (string-length url)) "?"))))
          ((or (string-match "^https?://" url)
               ;; 遠くのページから, 手元のファイルは開かない
               (and (string-match "^file:" url) (string-match "^file:" (car eww--page))))
           (eww--visit url))
          (else (user-error "Unsupported link: %s" url)))))

(define-command (shr-next-link)
  "Move to the next link."
  (let ((offset (- (point) 1)))
    (let loop ((links (list-ref (eww--current) 3)))
      (cond ((null? links) (user-error "No next link"))
            ((> (car (car links)) offset) (goto-char (+ (car (car links)) 1)))
            (else (loop (cdr links)))))))

(define-command (shr-previous-link)
  "Move to the previous link."
  (let ((offset (- (point) 1)))
    (let loop ((links (reverse (list-ref (eww--current) 3))))
      (cond ((null? links) (user-error "No previous link"))
            ((< (car (car links)) offset) (goto-char (+ (car (car links)) 1)))
            (else (loop (cdr links)))))))

(define-command (eww-back-url)
  "Go to the previously displayed page."
  (when (null? eww--back) (user-error "No previous page"))
  (let ((entry (car eww--back)))
    (set! eww--back (cdr eww--back))
    (set! eww--forward (cons (eww--here) eww--forward))
    (eww--show (car entry) (cadr entry))))

(define-command (eww-forward-url)
  "Go to the next displayed page."
  (when (null? eww--forward) (user-error "No next page"))
  (let ((entry (car eww--forward)))
    (set! eww--forward (cdr eww--forward))
    (set! eww--back (cons (eww--here) eww--back))
    (eww--show (car entry) (cadr entry))))

(define-command (eww-reload)
  "Fetch the current page again."
  (let ((position (point)))
    (eww--show (eww--fetch (car (eww--current))) position)))

(define-command (eww-browse-with-external-browser)
  "Browse the current URL with the external browser."
  (browse-url (car (eww--current))))

(define-command (eww-copy-page-url)
  "Copy the URL of the current page into the kill ring."
  (let ((url (car (eww--current))))
    (kill-new url)
    (message "Copied %s" url)))

(define eww--keys
  '(("RET" eww-follow-link) ("TAB" shr-next-link) ("M-TAB" shr-previous-link)
    ("C-M-i" shr-previous-link) ("S-TAB" shr-previous-link)
    ("l" eww-back-url) ("r" eww-forward-url) ("g" eww-reload) ("G" eww)
    ("&" eww-browse-with-external-browser) ("w" eww-copy-page-url) ("q" quit-window)
    ("SPC" scroll-up-command) ("DEL" scroll-down-command)))

(global-set-key "M-s M-w" 'eww-search-words)

(provide 'eww)

;;; eww.scm ends here
