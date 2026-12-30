;;; eww.scm --- the Emacs web browser -*- scheme -*-

;; Emacs の eww.el のうち, ページの表示, リンク, 戻る進む, 検索, 画像, フォーム. 取得は curl (`url-retrieve-internal`),
;; 描画は `shr--render` (`scheme/src/html.rs`).
;; 画像は, 画面のアプリだけが出す. クッキー, ブックマーク, ダウンロード, パスワードとファイルの欄の入力は無い.
;; 取得の間は, 操作を待たせる.

(define eww-search-prefix "https://duckduckgo.com/html/?q="
  "Prefix URL to search for the words given to `eww'.")

(define eww-curl-program "curl"
  "The curl program `eww' fetches pages with.")

(define shr-width 70
  "The width `eww' fills text to.")

(define shr-inhibit-images #f
  "Non-nil means `eww' shows the alternative text instead of images.")

(define shr-image-rows 10
  "The number of lines `eww' keeps for each image.")

(define shr-max-images 20
  "The largest number of images `eww' fetches for one page.")

(define eww--image-files '()
  "An alist of the URLs of fetched images and their files.")

(define eww--page #f
  "The page shown in *eww*, a list: URL TITLE TEXT LINKS IMAGES FIELDS FORMS SOURCE VALUES.")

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

(define (eww--images-p)
  (and (display-images-p) (not shr-inhibit-images)))

(define (eww--render url source values)
  "Return the page of URL from the HTML SOURCE, with VALUES in its fields."
  (let ((rendered (shr--render source url shr-width (if (eww--images-p) shr-image-rows 0) values)))
    (append (cons url rendered) (list source values))))

(define (eww--fetch url . data)
  "Return the page of URL.  DATA is optionally what to send by POST."
  (message "Loading %s..." url)
  (let* ((response (apply url-retrieve-internal url eww-curl-program data))
         (final (car response))
         (type (cadr response))
         (body (caddr response)))
    (cond ((string-match "html" type) (eww--render final body '()))
          ((string-match "^text/\\|json\\|xml\\|javascript" type)
           (list final "" body '() '() '() '() #f '()))
          (else (user-error "Unsupported content type %s; use & to open %s" type final)))))

(define (eww--image-extension type url)
  "Return the file extension for an image of content TYPE at URL, or #f."
  (cond ((string-match "^image/png" type) "png")
        ((string-match "^image/jpeg" type) "jpg")
        ((string-match "^image/gif" type) "gif")
        ((string-match "^image/webp" type) "webp")
        ((string-match "^image/svg" type) "svg")
        ((string-match "^image/bmp" type) "bmp")
        ((string-match "^image/\\(x-icon\\|vnd.microsoft.icon\\)" type) "ico")
        ((and (equal? type "")
              (string-match "\\.\\(png\\|jpg\\|jpeg\\|gif\\|webp\\|svg\\|bmp\\|ico\\)$" url))
         (match-string 1 url))
        (else #f)))

(define (eww--image-file url page-url)
  "Return the file holding the image at URL for the page at PAGE-URL, or #f."
  (cond ((assoc url eww--image-files) (cadr (assoc url eww--image-files)))
        ;; 遠くのページから, 手元のファイルは開かない
        ((and (string-match "^file:" url) (not (string-match "^file:" page-url))) #f)
        (else
         (condition-case nil
             (let* ((file (make-temp-file "eww-image"))
                    (extension (eww--image-extension (url-copy-file url file eww-curl-program) url))
                    (named (and extension (string-append file "." extension))))
               (if named
                   (rename-file file named)
                   (delete-file file))
               (set! eww--image-files (cons (list url named) eww--image-files))
               named)
           (error #f)))))

(define (eww--show-images page)
  "Put the images of PAGE over the lines kept for them."
  (let loop ((images (list-ref page 4)) (count 0) (shown '()))
    (if (or (null? images) (>= count shr-max-images))
        (set-buffer-images (reverse shown))
        (let ((file (eww--image-file (cadr (car images)) (car page))))
          (loop (cdr images)
                (+ count 1)
                (if file
                    (cons (list (+ (car (car images)) 1) shr-image-rows file) shown)
                    shown))))))

(define (eww--spots page)
  "Return the ranges of the links and the fields of PAGE, in the order of their positions."
  (sort (append (map (lambda (link) (list (car link) (cadr link))) (list-ref page 3))
                (map (lambda (field) (list (car field) (cadr field)))
                     (filter (lambda (field) (not (equal? (list-ref field 3) "hidden")))
                             (list-ref page 5))))
        (lambda (a b) (< (car a) (car b)))))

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
  (set-link-faces (map (lambda (spot) (list (+ (car spot) 1) (+ (cadr spot) 1))) (eww--spots page)))
  (when (eww--images-p)
    (eww--show-images page))
  (set-buffer-modified-p #f)
  (set-buffer-read-only #t)
  (goto-char position)
  (message "%s" (if (equal? (cadr page) "") (car page) (cadr page))))

(define (eww--here)
  (list eww--page (if (equal? (buffer-name) "*eww*") (point) 1)))

(define (eww--visit url)
  "Fetch URL and show it, remembering the current page for `eww-back-url'."
  (eww--go (eww--fetch url)))

(define (eww--go page)
  "Show PAGE, remembering the current page for `eww-back-url'."
  (when eww--page
    (set! eww--back (cons (eww--here) eww--back)))
  (set! eww--forward '())
  (eww--show page 1))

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
  "Move to the next link or field."
  (let ((offset (- (point) 1)))
    (let loop ((links (eww--spots (eww--current))))
      (cond ((null? links) (user-error "No next link"))
            ((> (car (car links)) offset) (goto-char (+ (car (car links)) 1)))
            (else (loop (cdr links)))))))

(define-command (shr-previous-link)
  "Move to the previous link or field."
  (let ((offset (- (point) 1)))
    (let loop ((links (reverse (eww--spots (eww--current)))))
      (cond ((null? links) (user-error "No previous link"))
            ((< (car (car links)) offset) (goto-char (+ (car (car links)) 1)))
            (else (loop (cdr links)))))))

(define (eww--field-at-point)
  "Return the index of the field at point, or #f."
  (let ((offset (- (point) 1)))
    (let loop ((fields (list-ref (eww--current) 5)) (index 0))
      (cond ((null? fields) #f)
            ((and (>= offset (car (car fields))) (< offset (cadr (car fields)))) index)
            (else (loop (cdr fields) (+ index 1)))))))

(define (eww--set-values changes)
  "Give fields the values of CHANGES, a list of (INDEX STRING), and show the page again."
  (let* ((page (eww--current))
         (kept (filter (lambda (value) (not (assoc (car value) changes))) (list-ref page 8))))
    (eww--show (eww--render (car page) (list-ref page 7) (append changes kept)) (point))))

(define (eww--toggle index)
  "Check or uncheck the box or the button numbered INDEX."
  (let* ((fields (list-ref (eww--current) 5))
         (field (list-ref fields index)))
    (if (equal? (list-ref field 3) "checkbox")
        (eww--set-values (list (list index (if (list-ref field 6) "" "on"))))
        ;; 同じ名前のラジオボタンは, 1 つだけを選ぶ
        (let loop ((rest fields) (i 0) (changes '()))
          (cond ((null? rest) (eww--set-values changes))
                ((and (equal? (list-ref (car rest) 3) "radio")
                      (= (list-ref (car rest) 2) (list-ref field 2))
                      (equal? (list-ref (car rest) 4) (list-ref field 4)))
                 (loop (cdr rest) (+ i 1) (cons (list i (if (= i index) "on" "")) changes)))
                (else (loop (cdr rest) (+ i 1) changes)))))))

(define (eww--choose index)
  "Read one of the choices of the menu numbered INDEX."
  (let* ((field (list-ref (list-ref (eww--current) 5) index))
         (options (list-ref field 7))
         (label (completing-read "Select: " (map cadr options)))
         (chosen (let loop ((rest options))
                   (cond ((null? rest) (user-error "No such choice: %s" label))
                         ((equal? (cadr (car rest)) label) (car rest))
                         (else (loop (cdr rest)))))))
    (eww--set-values (list (list index (car chosen))))))

(define (eww--form-data form button)
  "Return what to send for the fields of FORM when the button numbered BUTTON is pressed."
  (let loop ((fields (list-ref (eww--current) 5)) (index 0) (data '()))
    (if (null? fields)
        (string-join (reverse data) "&")
        (let* ((field (car fields))
               (kind (list-ref field 3))
               (name (list-ref field 4))
               (send (and (= (list-ref field 2) form)
                          (not (equal? name ""))
                          (cond ((or (equal? kind "checkbox") (equal? kind "radio")) (list-ref field 6))
                                ((equal? kind "submit") (equal? index button))
                                (else #t)))))
          (loop (cdr fields)
                (+ index 1)
                (if send
                    (cons (string-append (url-hexify-string name) "="
                                         (url-hexify-string (list-ref field 5)))
                          data)
                    data))))))

(define (eww--submit form button)
  "Send the form numbered FORM, pressing the button numbered BUTTON."
  (let* ((entry (list-ref (list-ref (eww--current) 6) form))
         (action (car entry))
         (data (eww--form-data form button)))
    (unless (or (string-match "^https?://" action)
                (and (string-match "^file:" action) (string-match "^file:" (car eww--page))))
      (user-error "Unsupported link: %s" action))
    (if (equal? (cadr entry) "post")
        (eww--go (eww--fetch action data))
        (let ((base (car (split-string (car (split-string action "#")) "?"))))
          (eww--visit (string-append base "?" data))))))

(define-command (eww-submit)
  "Submit the form of the field at point."
  (let* ((index (or (eww--field-at-point) (user-error "No form at point")))
         (field (list-ref (list-ref (eww--current) 5) index)))
    (eww--submit (list-ref field 2) (if (equal? (list-ref field 3) "submit") index #f))))

(define-command (eww-activate)
  "Follow the link at point, or change or press the form field at point."
  (let ((index (eww--field-at-point)))
    (if (not index)
        (eww-follow-link)
        (let* ((field (list-ref (list-ref (eww--current) 5) index))
               (kind (list-ref field 3)))
          (cond ((equal? kind "submit") (eww--submit (list-ref field 2) index))
                ((or (equal? kind "checkbox") (equal? kind "radio")) (eww--toggle index))
                ((equal? kind "select") (eww--choose index))
                ((equal? kind "password") (user-error "Password fields are not supported"))
                (else
                 (eww--set-values
                  (list (list index (read-string "Value: " (list-ref field 5)))))))))))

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
  '(("RET" eww-activate) ("C-c C-c" eww-submit) ("TAB" shr-next-link) ("M-TAB" shr-previous-link)
    ("C-M-i" shr-previous-link) ("S-TAB" shr-previous-link)
    ("l" eww-back-url) ("r" eww-forward-url) ("g" eww-reload) ("G" eww)
    ("&" eww-browse-with-external-browser) ("w" eww-copy-page-url) ("q" quit-window)
    ("SPC" scroll-up-command) ("DEL" scroll-down-command)))

(global-set-key "M-s M-w" 'eww-search-words)

(provide 'eww)

;;; eww.scm ends here
