;;; calendar.scm --- a calendar of three months -*- scheme -*-

;; Emacs の calendar.el のうち, 3 か月の表示, 日付の移動, 日数. 表示の配置は Emacs と同じ.
;; 祝日, 日記, ほかの暦は無い.
;; 日付は, 通し日数 (1 年 1 月 1 日が 1. Emacs の `calendar-absolute-from-gregorian`) で持つ.

(define calendar-month-name-array
  '("January" "February" "March" "April" "May" "June" "July" "August"
    "September" "October" "November" "December")
  "The names of the months.")

(define calendar--month 1
  "The month shown in the middle of the calendar.")

(define calendar--year 1
  "The year of `calendar--month'.")

(define calendar--mark #f
  "The date marked by `calendar-set-mark', as an absolute day number.")

(define (calendar-leap-year-p year)
  "Return true if YEAR is a leap year of the Gregorian calendar."
  (and (= (modulo year 4) 0)
       (or (not (= (modulo year 100) 0)) (= (modulo year 400) 0))))

(define (calendar-last-day-of-month month year)
  "Return the last day of MONTH of YEAR."
  (cond ((= month 2) (if (calendar-leap-year-p year) 29 28))
        ((member month '(4 6 9 11)) 30)
        (else 31)))

(define (calendar--days-before-year year)
  (let ((y (- year 1)))
    (+ (* 365 y) (quotient y 4) (- (quotient y 100)) (quotient y 400))))

(define (calendar-day-number month day year)
  "Return the day of the year of MONTH DAY YEAR, 1 for January 1."
  (let loop ((m 1) (days day))
    (if (< m month)
        (loop (+ m 1) (+ days (calendar-last-day-of-month m year)))
        days)))

(define (calendar-absolute-from-gregorian month day year)
  "Return the number of days from December 31, 1 BC to MONTH DAY YEAR."
  (+ (calendar--days-before-year year) (calendar-day-number month day year)))

(define (calendar-gregorian-from-absolute date)
  "Return (MONTH DAY YEAR) of the absolute day number DATE."
  (let year-loop ((year (+ 1 (quotient date 366))))
    (if (< (calendar--days-before-year (+ year 1)) date)
        (year-loop (+ year 1))
        (let month-loop ((month 1) (days (- date (calendar--days-before-year year))))
          (let ((last (calendar-last-day-of-month month year)))
            (if (> days last)
                (month-loop (+ month 1) (- days last))
                (list month days year)))))))

(define (calendar-day-of-week month day year)
  "Return the day of the week of MONTH DAY YEAR, 0 for Sunday."
  (modulo (calendar-absolute-from-gregorian month day year) 7))

(define (calendar--today)
  (let ((now (map string->number (split-string (format-time-string "%m %d %Y") " "))))
    (calendar-absolute-from-gregorian (car now) (cadr now) (caddr now))))

(define (calendar--shift month year n)
  "Return (MONTH YEAR) N months after MONTH of YEAR."
  (let ((months (+ (* year 12) (- month 1) n)))
    (when (< months 12) (user-error "Date is out of range"))
    (list (+ 1 (modulo months 12)) (quotient months 12))))

(define (calendar--month-name month)
  (list-ref calendar-month-name-array (- month 1)))

;;; 表示

(define (calendar--spaces n)
  (if (<= n 0) "" (string-append " " (calendar--spaces (- n 1)))))

(define (calendar--pad text width)
  (string-append text (calendar--spaces (- width (string-length text)))))

(define (calendar--month-lines month year)
  "Return the eight lines (title, day names and six weeks) of MONTH of YEAR, 20 columns wide."
  (let* ((title (format "%s %d" (calendar--month-name month) year))
         (first (calendar-day-of-week month 1 year))
         (last (calendar-last-day-of-month month year))
         (week (lambda (row)
                 (let loop ((column 0) (text ""))
                   (if (= column 7)
                       text
                       (let ((day (+ (* row 7) column (- first) 1)))
                         (loop (+ column 1)
                               (string-append
                                text
                                (if (= column 0) "" " ")
                                (cond ((or (< day 1) (> day last)) "  ")
                                      ((< day 10) (format " %d" day))
                                      (else (number->string day)))))))))))
    (cons (calendar--pad (string-append (calendar--spaces (quotient (- 20 (string-length title)) 2)) title) 20)
          (cons "Su Mo Tu We Th Fr Sa"
                (map week '(0 1 2 3 4 5))))))

(define (calendar--trim-right text)
  (let ((n (string-length text)))
    (if (and (> n 0) (equal? (substring text (- n 1) n) " "))
        (calendar--trim-right (substring text 0 (- n 1)))
        text)))

(define (calendar--text)
  "Return the text of the three months around the displayed one."
  (let* ((columns (map (lambda (n)
                         (apply calendar--month-lines (calendar--shift calendar--month calendar--year n)))
                       '(-1 0 1)))
         (rows (let loop ((columns columns) (row 0))
                 (if (= row 8)
                     '()
                     (cons (string-append "     " (list-ref (car columns) row)
                                          "     " (list-ref (cadr columns) row)
                                          "     " (list-ref (caddr columns) row) " ")
                           (loop columns (+ row 1)))))))
    (string-join (map calendar--trim-right rows) "\n")))

(define (calendar--offset date)
  "Return how many months DATE is after the displayed month."
  (let ((gregorian (calendar-gregorian-from-absolute date)))
    (- (+ (* 12 (caddr gregorian)) (car gregorian))
       (+ (* 12 calendar--year) calendar--month))))

(define (calendar--goto-date date)
  "Put point on DATE, which is in the displayed months."
  (let* ((gregorian (calendar-gregorian-from-absolute date))
         (month (car gregorian))
         (day (cadr gregorian))
         (year (caddr gregorian))
         (cell (+ day -1 (calendar-day-of-week month 1 year)))
         (column (+ 5 (* 25 (+ 1 (calendar--offset date))) (* 3 (modulo cell 7)) 1)))
    (goto-char (point-min))
    (forward-line (+ 2 (quotient cell 7)))
    (goto-char (+ (point) column))))

(define (calendar--redraw month year date)
  "Show the months around MONTH of YEAR with point on DATE."
  (set! calendar--month month)
  (set! calendar--year year)
  (set-buffer-read-only #f)
  (delete-region (point-min) (point-max))
  (insert (calendar--text))
  (set-buffer-modified-p #f)
  (set-buffer-read-only #t)
  (calendar--goto-date date))

(define (calendar--visit date)
  "Put point on DATE, centering its month if it is not shown."
  (when (< date 366) (user-error "Date is out of range"))
  (if (<= -1 (calendar--offset date) 1)
      (calendar--goto-date date)
      (let ((gregorian (calendar-gregorian-from-absolute date)))
        (calendar--redraw (car gregorian) (caddr gregorian) date))))

(define (calendar-cursor-to-date)
  "Return the date under point as an absolute day number, or #f if point is not on a date."
  (let* ((row (- (line-number-at-pos) 3))
         (column (- (current-column) 5))
         (block (quotient (max column 0) 25))
         (inside (- column (* 25 block))))
    (and (>= row 0) (>= column 0) (< block 3) (< inside 20)
         (let* ((shown (calendar--shift calendar--month calendar--year (- block 1)))
                (month (car shown))
                (year (cadr shown))
                (day (+ (* row 7) (quotient inside 3) (- (calendar-day-of-week month 1 year)) 1)))
           (and (>= day 1) (<= day (calendar-last-day-of-month month year))
                (calendar-absolute-from-gregorian month day year))))))

(define (calendar--date)
  (or (calendar-cursor-to-date) (user-error "Not on a date!")))

(define (calendar--count args)
  (if (null? args) (prefix-numeric-value (current-prefix-arg)) (car args)))

;;; 移動

(define-command (calendar-forward-day . args)
  "Move point forward ARG days.
ARGS is optionally ARG."
  (calendar--visit (+ (calendar--date) (calendar--count args))))

(define-command (calendar-backward-day . args)
  "Move point back ARG days.
ARGS is optionally ARG."
  (calendar--visit (- (calendar--date) (calendar--count args))))

(define-command (calendar-forward-week . args)
  "Move point forward ARG weeks.
ARGS is optionally ARG."
  (calendar--visit (+ (calendar--date) (* 7 (calendar--count args)))))

(define-command (calendar-backward-week . args)
  "Move point back ARG weeks.
ARGS is optionally ARG."
  (calendar--visit (- (calendar--date) (* 7 (calendar--count args)))))

(define (calendar--move-months n)
  (let* ((gregorian (calendar-gregorian-from-absolute (calendar--date)))
         (target (calendar--shift (car gregorian) (caddr gregorian) n))
         (day (min (cadr gregorian) (calendar-last-day-of-month (car target) (cadr target)))))
    (calendar--visit (calendar-absolute-from-gregorian (car target) day (cadr target)))))

(define-command (calendar-forward-month . args)
  "Move point forward ARG months.
ARGS is optionally ARG."
  (calendar--move-months (calendar--count args)))

(define-command (calendar-backward-month . args)
  "Move point back ARG months.
ARGS is optionally ARG."
  (calendar--move-months (- (calendar--count args))))

(define-command (calendar-forward-year . args)
  "Move point forward ARG years.
ARGS is optionally ARG."
  (calendar--move-months (* 12 (calendar--count args))))

(define-command (calendar-backward-year . args)
  "Move point back ARG years.
ARGS is optionally ARG."
  (calendar--move-months (* -12 (calendar--count args))))

(define-command (calendar-beginning-of-week)
  "Move point to the Sunday of the week."
  (let ((date (calendar--date)))
    (calendar--visit (- date (modulo date 7)))))

(define-command (calendar-end-of-week)
  "Move point to the Saturday of the week."
  (let ((date (calendar--date)))
    (calendar--visit (+ date (- 6 (modulo date 7))))))

(define (calendar--visit-in-month day-of)
  "Move to the day that DAY-OF returns for the month and year at point."
  (let ((gregorian (calendar-gregorian-from-absolute (calendar--date))))
    (day-of (car gregorian) (caddr gregorian))))

(define-command (calendar-beginning-of-month)
  "Move point to the first day of the month."
  (calendar--visit-in-month
   (lambda (month year) (calendar--visit (calendar-absolute-from-gregorian month 1 year)))))

(define-command (calendar-end-of-month)
  "Move point to the last day of the month."
  (calendar--visit-in-month
   (lambda (month year)
     (calendar--visit
      (calendar-absolute-from-gregorian month (calendar-last-day-of-month month year) year)))))

(define-command (calendar-beginning-of-year)
  "Move point to January 1 of the year."
  (calendar--visit-in-month
   (lambda (month year) (calendar--visit (calendar-absolute-from-gregorian 1 1 year)))))

(define-command (calendar-end-of-year)
  "Move point to December 31 of the year."
  (calendar--visit-in-month
   (lambda (month year) (calendar--visit (calendar-absolute-from-gregorian 12 31 year)))))

(define (calendar--scroll n)
  "Show the months N months later, keeping the date under point if it is still shown."
  (let* ((date (or (calendar-cursor-to-date) (calendar--today)))
         (shown (calendar--shift calendar--month calendar--year n))
         (month (car shown))
         (year (cadr shown))
         (kept (begin (set! calendar--month month)
                      (set! calendar--year year)
                      (<= -1 (calendar--offset date) 1))))
    (calendar--redraw month year
                      (if kept date (calendar-absolute-from-gregorian month 1 year)))))

(define-command (calendar-scroll-left . args)
  "Scroll the calendar forward by ARG months.
ARGS is optionally ARG."
  (calendar--scroll (calendar--count args)))

(define-command (calendar-scroll-right . args)
  "Scroll the calendar back by ARG months.
ARGS is optionally ARG."
  (calendar--scroll (- (calendar--count args))))

(define-command (calendar-scroll-left-three-months . args)
  "Scroll the calendar forward by ARG times three months.
ARGS is optionally ARG."
  (calendar--scroll (* 3 (calendar--count args))))

(define-command (calendar-scroll-right-three-months . args)
  "Scroll the calendar back by ARG times three months.
ARGS is optionally ARG."
  (calendar--scroll (* -3 (calendar--count args))))

(define-command (calendar-goto-today)
  "Move point to today."
  (calendar--visit (calendar--today)))

(define (calendar--read-number prompt low high)
  (let ((n (string->number (read-string prompt))))
    (unless (and n (integer? n) (>= n low) (<= n high)) (user-error "Out of range"))
    n))

(define (calendar--read-month-year)
  "Read a year and a month name, and return (MONTH YEAR)."
  (let* ((year (calendar--read-number "Year (>0): " 2 9999))
         (name (completing-read "Month name: " calendar-month-name-array #f #t)))
    (let loop ((names calendar-month-name-array) (month 1))
      (if (equal? (car names) name)
          (list month year)
          (loop (cdr names) (+ month 1))))))

(define-command (calendar-goto-date)
  "Read a date and move point to it."
  (let* ((month-year (calendar--read-month-year))
         (month (car month-year))
         (year (cadr month-year))
         (last (calendar-last-day-of-month month year))
         (day (calendar--read-number (format "Day (1-%d): " last) 1 last)))
    (calendar--visit (calendar-absolute-from-gregorian month day year))))

(define-command (calendar-other-month)
  "Read a month and a year, and show the calendar around it."
  (let* ((month-year (calendar--read-month-year))
         (month (car month-year))
         (year (cadr month-year)))
    (calendar--redraw month year (calendar-absolute-from-gregorian month 1 year))))

;;; 日付の情報

(define (calendar--plural n)
  (if (= n 1) "" "s"))

(define-command (calendar-print-day-of-year)
  "Show the day of the year of the date under point, and the days remaining."
  (let* ((gregorian (calendar-gregorian-from-absolute (calendar--date)))
         (month (car gregorian))
         (day (cadr gregorian))
         (year (caddr gregorian))
         (number (calendar-day-number month day year))
         (left (- (if (calendar-leap-year-p year) 366 365) number))
         (suffix (cond ((member (modulo number 100) '(11 12 13)) "th")
                       ((= (modulo number 10) 1) "st")
                       ((= (modulo number 10) 2) "nd")
                       ((= (modulo number 10) 3) "rd")
                       (else "th"))))
    (message "%s %d, %d is the %d%s day of the year; %d day%s remaining in the year"
             (calendar--month-name month) day year number suffix left (calendar--plural left))))

(define-command (calendar-set-mark)
  "Mark the date under point."
  (set! calendar--mark (calendar--date))
  (message "Mark set"))

(define-command (calendar-count-days-region)
  "Show the number of days from the marked date to the date under point, both included."
  (unless calendar--mark (user-error "No mark set in this buffer"))
  (let ((days (+ 1 (abs (- (calendar--date) calendar--mark)))))
    (message "Region has %d day%s (inclusive)" days (calendar--plural days))))

(define-command (calendar-exit)
  "Close the calendar window."
  (quit-window))

(define calendar--keys
  '(("C-f" calendar-forward-day) ("<right>" calendar-forward-day)
    ("C-b" calendar-backward-day) ("<left>" calendar-backward-day)
    ("C-n" calendar-forward-week) ("<down>" calendar-forward-week)
    ("C-p" calendar-backward-week) ("<up>" calendar-backward-week)
    ("M-}" calendar-forward-month) ("M-{" calendar-backward-month)
    ("C-x ]" calendar-forward-year) ("C-x [" calendar-backward-year)
    ("C-a" calendar-beginning-of-week) ("C-e" calendar-end-of-week)
    ("M-a" calendar-beginning-of-month) ("M-e" calendar-end-of-month)
    ("M-<" calendar-beginning-of-year) ("M->" calendar-end-of-year)
    (">" calendar-scroll-left) ("<" calendar-scroll-right)
    ("C-v" calendar-scroll-left-three-months) ("M-v" calendar-scroll-right-three-months)
    ("." calendar-goto-today) ("g d" calendar-goto-date) ("o" calendar-other-month)
    ("p d" calendar-print-day-of-year) ("C-SPC" calendar-set-mark) ("C-@" calendar-set-mark)
    ("M-=" calendar-count-days-region) ("q" calendar-exit)
    ("0" digit-argument) ("1" digit-argument) ("2" digit-argument) ("3" digit-argument)
    ("4" digit-argument) ("5" digit-argument) ("6" digit-argument) ("7" digit-argument)
    ("8" digit-argument) ("9" digit-argument) ("-" negative-argument)))

(define-command (calendar)
  "Show a calendar of the previous, current and next month below the current window."
  (let ((count (length (window-screen-list)))
        (today (calendar--today)))
    (switch-to-buffer-other-window "*Calendar*")
    (when (> (length (window-screen-list)) count)
      (window-resize (selected-window) (- 9 (window-total-height))))
    (set-major-mode-name 'calendar-mode)
    (for-each (lambda (binding) (local-set-key (car binding) (cadr binding))) calendar--keys)
    (let ((gregorian (calendar-gregorian-from-absolute today)))
      (calendar--redraw (car gregorian) (caddr gregorian) today))))

(provide 'calendar)

;;; calendar.scm ends here
